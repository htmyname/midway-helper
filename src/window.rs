//! Win32 operations on the helper's own window.

use std::{io, mem, ptr};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, LRESULT, RECT,
        WPARAM,
    },
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow},
    System::Threading::CreateMutexW,
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

use crate::settings::Side;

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

pub fn shop_top(area: RECT) -> i32 {
    area.top + ((area.bottom - area.top) as f32 * SHOP_TOP_FRACTION).round() as i32
}

pub fn dock(frame: &eframe::Frame, side: Side) {
    let Some(window) = hwnd(frame) else { return };
    let Some(bounds) = rect(window) else { return };
    // SAFETY: use the work area of Dota's monitor if Dota is open, or the helper's.
    unsafe {
        let title: Vec<u16> = "Dota 2\0".encode_utf16().collect();
        let game = FindWindowW(std::ptr::null(), title.as_ptr());
        let monitor = MonitorFromWindow(
            if game == 0 { window } else { game },
            MONITOR_DEFAULTTOPRIMARY,
        );
        let mut info: MONITORINFO = mem::zeroed();
        info.cbSize = mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return;
        }
        let area = info.rcWork;
        let width = (bounds.right - bounds.left).min(area.right - area.left);
        let top = shop_top(area);
        let height = (bounds.bottom - bounds.top).min(area.bottom - top);
        let x = if side == Side::Right {
            area.right - width
        } else {
            area.left
        };
        SetWindowPos(window, 0, x, top, width, height, KEEP_Z_ORDER);
    }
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
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(window, Some(lock_proc), id);
        }
        DefSubclassProc(window, message, wparam, lparam)
    }
}

pub fn resize_client(frame: &eframe::Frame, width: i32, height: Option<i32>, side: Side) {
    let Some(window) = hwnd(frame) else { return };
    let Some(bounds) = rect(window) else { return };
    // SAFETY: fetch the current client size, then resize and reposition our window
    // together so the anchored edge never moves between two window messages.
    unsafe {
        let mut client: RECT = mem::zeroed();
        if GetClientRect(window, &mut client) == 0 {
            return;
        }
        let delta = width - (client.right - client.left);
        let height_delta = height.map_or(0, |height| height - (client.bottom - client.top));
        let x = if side == Side::Right {
            bounds.left - delta
        } else {
            bounds.left
        };
        SetWindowPos(
            window,
            0,
            x,
            bounds.top,
            bounds.right - bounds.left + delta,
            bounds.bottom - bounds.top + height_delta,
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
