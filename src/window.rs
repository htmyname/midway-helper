//! Win32 operations on the helper's own window.

use std::{io, mem, ptr};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT,
        WPARAM,
    },
    Graphics::Gdi::{
        GetMonitorInfoW, HMONITOR, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
        MONITORINFO, MonitorFromPoint, MonitorFromRect, MonitorFromWindow,
    },
    System::Threading::CreateMutexW,
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

use crate::settings::{Side, WindowPosition};

// In the Steam reference screenshots the shop starts 54 pixels from the top at 1600 px.
const SHOP_TOP_FRACTION: f32 = 54.0 / 1600.0;
const LOCK: usize = 1;
const KEEP_Z_ORDER: u32 = SWP_NOACTIVATE | SWP_NOZORDER;

pub struct Instance(HANDLE);

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: the guard owns this kernel handle.
        unsafe { CloseHandle(self.0) };
    }
}

pub fn single_instance() -> io::Result<Option<Instance>> {
    let name: Vec<u16> = "Local\\MidwayHelper.SingleInstance\0"
        .encode_utf16()
        .collect();
    let instance = claim_instance(&name)?;
    if instance.is_none() {
        let message = reopen_message();
        // SAFETY: the registered message has no pointer data. Only Midway Helper
        // handles it, including when its window is hidden in the tray.
        if message != 0 {
            unsafe { PostMessageW(HWND_BROADCAST, message, 0, 0) };
        }
    }
    Ok(instance)
}

fn claim_instance(name: &[u16]) -> io::Result<Option<Instance>> {
    // SAFETY: the name is NUL-terminated and the handle is closed even on a duplicate.
    unsafe {
        let handle = CreateMutexW(ptr::null(), 0, name.as_ptr());
        if handle == 0 {
            return Err(io::Error::last_os_error());
        }
        let duplicate = GetLastError() == ERROR_ALREADY_EXISTS;
        let instance = Instance(handle);
        Ok((!duplicate).then_some(instance))
    }
}

pub fn reopen_message() -> u32 {
    let name: Vec<u16> = "MidwayHelper.ShowExistingWindow\0".encode_utf16().collect();
    // SAFETY: the message name is NUL-terminated.
    unsafe { RegisterWindowMessageW(name.as_ptr()) }
}

fn hwnd(frame: &eframe::Frame) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = frame.window_handle().ok()?.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get())
}

/// How tall the game is, in pixels: Dota's window when it is open, otherwise the screen
/// `window` is on (the primary screen for none). Dota sizes its shop by this height.
fn reference_height_of(window: HWND) -> Option<f32> {
    // SAFETY: these calls only read window and display state into local structures.
    unsafe {
        let title: Vec<u16> = "Dota 2\0".encode_utf16().collect();
        let game = FindWindowW(ptr::null(), title.as_ptr());
        if game != 0 && IsIconic(game) == 0 {
            let mut client: RECT = mem::zeroed();
            if GetClientRect(game, &mut client) != 0 && client.bottom > 0 {
                return Some(client.bottom as f32);
            }
        }
        let monitor = if window == 0 {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        } else {
            MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
        };
        let mut info: MONITORINFO = mem::zeroed();
        info.cbSize = mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(monitor, &mut info) != 0).then(|| (info.rcMonitor.bottom - info.rcMonitor.top) as f32)
    }
}

/// The game's height before the window exists: Dota's, or the primary screen's.
pub fn startup_reference_height() -> Option<f32> {
    reference_height_of(0)
}

/// The game's height for the open window: Dota's, or the screen the window is on.
pub fn reference_height(frame: &eframe::Frame) -> Option<f32> {
    reference_height_of(hwnd(frame)?)
}

pub fn shop_top(area: RECT) -> i32 {
    area.top + ((area.bottom - area.top) as f32 * SHOP_TOP_FRACTION).round() as i32
}

/// Puts the window against the shop's side, just below the top of the screen. With
/// `game_monitor`, on the monitor Dota is on (if Dota is open); otherwise on the
/// monitor the window is already on.
pub fn dock(frame: &eframe::Frame, side: Side, game_monitor: bool) {
    let Some(window) = hwnd(frame) else { return };
    let Some(bounds) = rect(window) else { return };
    // SAFETY: FindWindowW and MonitorFromWindow only read window state.
    let monitor = unsafe {
        let title: Vec<u16> = "Dota 2\0".encode_utf16().collect();
        let game = if game_monitor { FindWindowW(ptr::null(), title.as_ptr()) } else { 0 };
        MonitorFromWindow(if game == 0 { window } else { game }, MONITOR_DEFAULTTOPRIMARY)
    };
    let Some(area) = work_area(monitor) else { return };
    let width = (bounds.right - bounds.left).min(area.right - area.left);
    let top = shop_top(area);
    let height = (bounds.bottom - bounds.top).min(area.bottom - top);
    let x = if side == Side::Right { area.right - width } else { area.left };
    // SAFETY: only the helper's own window moves.
    unsafe { SetWindowPos(window, 0, x, top, width, height, KEEP_Z_ORDER) };
}

/// Puts the window back where it was left, on whichever monitor that was, keeping the
/// shop's side edge in place. Docks it instead when there is no saved position or its
/// monitor is gone.
pub fn place(frame: &eframe::Frame, side: Side, saved: Option<WindowPosition>) {
    let (Some(window), Some(saved)) = (hwnd(frame), saved) else {
        return dock(frame, side, true);
    };
    let Some(bounds) = rect(window) else { return };
    let (width, height) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    let left = if side == Side::Right { saved.right - width } else { saved.left };
    let wanted = RECT { left, top: saved.top, right: left + width, bottom: saved.top + height };
    // SAFETY: MonitorFromRect only reads the display layout.
    let monitor = unsafe { MonitorFromRect(&wanted, MONITOR_DEFAULTTONULL) };
    let Some(area) = (monitor != 0).then(|| work_area(monitor)).flatten() else {
        return dock(frame, side, true);
    };
    let fitted = fit(wanted, area);
    // SAFETY: only the helper's own window moves.
    unsafe {
        SetWindowPos(
            window,
            0,
            fitted.left,
            fitted.top,
            fitted.right - fitted.left,
            fitted.bottom - fitted.top,
            KEEP_Z_ORDER,
        )
    };
}

/// The window's place on screen, when it is shown as a normal window: not hidden in
/// the tray, minimized or maximized.
pub fn position(frame: &eframe::Frame) -> Option<WindowPosition> {
    let window = hwnd(frame)?;
    // SAFETY: these calls only read the state of the helper's own window.
    let normal = unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 && IsZoomed(window) == 0 };
    let bounds = rect(window).filter(|_| normal)?;
    Some(WindowPosition { left: bounds.left, top: bounds.top, right: bounds.right })
}

fn work_area(monitor: HMONITOR) -> Option<RECT> {
    // SAFETY: GetMonitorInfoW writes to a caller-owned, correctly sized MONITORINFO.
    unsafe {
        let mut info: MONITORINFO = mem::zeroed();
        info.cbSize = mem::size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(monitor, &mut info) != 0).then_some(info.rcWork)
    }
}

/// Moves `bounds` inside `area`, shrinking it only where it is larger than the area.
fn fit(bounds: RECT, area: RECT) -> RECT {
    let width = (bounds.right - bounds.left).min(area.right - area.left);
    let height = (bounds.bottom - bounds.top).min(area.bottom - area.top);
    let left = bounds.left.clamp(area.left, area.right - width);
    let top = bounds.top.clamp(area.top, area.bottom - height);
    RECT { left, top, right: left + width, bottom: top + height }
}

pub fn set_position_lock(frame: &eframe::Frame, locked: bool) {
    let Some(window) = hwnd(frame) else { return };
    // SAFETY: install or update this callback on the helper's UI thread. The data is
    // just the boolean lock state, so there's no pointer to keep alive.
    unsafe { SetWindowSubclass(window, Some(lock_proc), LOCK, usize::from(locked)) };
}

unsafe extern "system" fn lock_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    locked: usize,
) -> LRESULT {
    if (message == WM_SYSCOMMAND && matches!(wparam as u32 & 0xfff0, SC_SIZE | SC_MAXIMIZE))
        || (locked != 0
            && ((message == WM_SYSCOMMAND && wparam as u32 & 0xfff0 == SC_MOVE)
                || (message == WM_NCLBUTTONDOWN && wparam as u32 == HTCAPTION)))
    {
        return 0;
    }
    // SAFETY: only this subclass is detached, while its window is still valid.
    unsafe {
        if message == WM_EXITSIZEMOVE {
            // Moving a window does not repaint it; a new frame lets the app see and save
            // where it was left.
            InvalidateRect(window, ptr::null(), 0);
        }
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(window, Some(lock_proc), id);
        }
        DefSubclassProc(window, message, wparam, lparam)
    }
}

/// The client area's size in pixels. Unlike egui's viewport info, it is never stale.
pub fn client_size(frame: &eframe::Frame) -> Option<(i32, i32)> {
    let window = hwnd(frame)?;
    // SAFETY: GetClientRect writes to a caller-owned RECT.
    let mut client: RECT = unsafe { mem::zeroed() };
    (unsafe { GetClientRect(window, &mut client) } != 0).then_some((client.right, client.bottom))
}

/// Gives the client area `width` and `height` pixels, keeping the current value of either
/// one that is None, and keeping the shop's side edge in place.
pub fn resize_client(frame: &eframe::Frame, width: Option<i32>, height: Option<i32>, side: Side) {
    let Some(window) = hwnd(frame) else { return };
    let Some(bounds) = rect(window) else { return };
    // SAFETY: fetch the current client size, then resize and reposition our window
    // together so the anchored edge never moves between two window messages.
    unsafe {
        let mut client: RECT = mem::zeroed();
        if GetClientRect(window, &mut client) == 0 {
            return;
        }
        let delta = width.map_or(0, |width| width - (client.right - client.left));
        let height_delta = height.map_or(0, |height| height - (client.bottom - client.top));
        let x = if side == Side::Right {
            bounds.left - delta
        } else {
            bounds.left
        };
        let wanted = RECT {
            left: x,
            top: bounds.top,
            right: x + bounds.right - bounds.left + delta,
            bottom: bounds.bottom + height_delta,
        };
        // A taller window must not run off the bottom of its screen, as it cannot be
        // resized by hand.
        let fitted = work_area(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST))
            .map_or(wanted, |area| fit(wanted, area));
        SetWindowPos(
            window,
            0,
            fitted.left,
            fitted.top,
            fitted.right - fitted.left,
            fitted.bottom - fitted.top,
            KEEP_Z_ORDER,
        );
    }
}

pub fn rect(window: HWND) -> Option<RECT> {
    // SAFETY: GetWindowRect writes to a caller-owned RECT.
    let mut bounds: RECT = unsafe { mem::zeroed() };
    (unsafe { GetWindowRect(window, &mut bounds) } != 0).then_some(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect_tuple(r: RECT) -> (i32, i32, i32, i32) {
        (r.left, r.top, r.right, r.bottom)
    }

    #[test]
    fn fit_keeps_a_window_on_its_screen() {
        let area = RECT { left: 1920, top: 0, right: 3840, bottom: 1040 };
        let inside = RECT { left: 3000, top: 40, right: 3500, bottom: 900 };
        assert_eq!(rect_tuple(fit(inside, area)), rect_tuple(inside));
        // Too low: moved up, same size.
        let low = RECT { left: 3000, top: 600, right: 3500, bottom: 1400 };
        assert_eq!(rect_tuple(fit(low, area)), (3000, 240, 3500, 1040));
        // Off the right edge and taller than the screen.
        let big = RECT { left: 3600, top: 0, right: 4100, bottom: 1200 };
        assert_eq!(rect_tuple(fit(big, area)), (3340, 0, 3840, 1040));
    }

    #[test]
    fn one_instance_can_hold_the_name() {
        let name: Vec<u16> = format!("Local\\MidwayHelper.Test.{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let first = claim_instance(&name).unwrap().unwrap();
        assert!(claim_instance(&name).unwrap().is_none());
        drop(first);
        assert!(claim_instance(&name).unwrap().is_some());
    }
}
