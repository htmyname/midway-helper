//! The helper's notification area icon and its native context menu.

use std::{cell::Cell, mem, ptr};

use eframe::egui::{Context, ViewportCommand};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
    UI::{
        Shell::{
            DefSubclassProc, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
            NIM_SETFOCUS, NIM_SETVERSION, NIN_SELECT, NINF_KEY, NOTIFYICON_VERSION_4,
            NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, RemoveWindowSubclass, SetWindowSubclass,
            Shell_NotifyIconGetRect, Shell_NotifyIconW,
        },
        WindowsAndMessaging::*,
    },
};

use crate::settings::Lang;

/// The tray icon's ID, which a newer copy uses to clear the icon of an old one it ended.
pub const ICON: u32 = 1;
const CALLBACK: u32 = WM_APP + 1;
const OPEN: i32 = 1;
const EXIT: i32 = 2;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;

pub struct Tray(Box<NativeTray>);

struct NativeTray {
    window: Cell<HWND>,
    taskbar_created: u32,
    reopen_message: u32,
    quit_message: u32,
    reopened: Cell<bool>,
    icon_added: Cell<bool>,
    hidden: Cell<bool>,
    menu_open: Cell<bool>,
    exiting: Cell<bool>,
    lang: Cell<Lang>,
    ctx: Context,
}

impl Tray {
    pub fn attach(frame: &eframe::Frame, ctx: &Context, lang: Lang) -> Option<Self> {
        let RawWindowHandle::Win32(handle) = frame.window_handle().ok()?.as_raw() else {
            return None;
        };
        Self::attach_window(handle.hwnd.get(), ctx, lang)
    }

    fn attach_window(window: HWND, ctx: &Context, lang: Lang) -> Option<Self> {
        let taskbar = wide("TaskbarCreated");
        let tray = Self(Box::new(NativeTray {
            window: Cell::new(window),
            // SAFETY: taskbar is a NUL-terminated UTF-16 string.
            taskbar_created: unsafe { RegisterWindowMessageW(taskbar.as_ptr()) },
            reopen_message: crate::instance::reopen_message(),
            quit_message: crate::instance::quit_message(),
            reopened: Cell::new(false),
            icon_added: Cell::new(false),
            hidden: Cell::new(false),
            menu_open: Cell::new(false),
            exiting: Cell::new(false),
            lang: Cell::new(lang),
            ctx: ctx.clone(),
        }));
        // SAFETY: the main window and the subclass run on this thread. The tray owns
        // the box until the subclass is removed.
        let attached = unsafe {
            SetWindowSubclass(
                window,
                Some(tray_proc),
                ICON as usize,
                (&raw const *tray.0) as usize,
            )
        };
        if attached == 0 {
            return None;
        }
        tray.0.add_icon();
        Some(tray)
    }

    pub fn set_language(&self, lang: Lang) {
        self.0.lang.set(lang);
    }

    pub fn prepare_to_hide(&self) -> bool {
        let registered = self.0.icon_added.get() || self.0.add_icon();
        self.0.hidden.set(registered);
        registered
    }

    pub fn exiting(&self) -> bool {
        self.0.exiting.get()
    }

    pub fn hidden(&self) -> bool {
        self.0.hidden.get()
    }

    pub fn take_reopened(&self) -> bool {
        self.0.reopened.replace(false)
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let window = self.0.window.get();
        if window != 0 {
            self.0.remove_icon();
            // SAFETY: remove our callback on the same thread before freeing its data.
            unsafe { RemoveWindowSubclass(window, Some(tray_proc), ICON as usize) };
        }
    }
}

unsafe extern "system" fn tray_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: the tray owns this data while the subclass is attached.
    let tray = unsafe { &*(data as *const NativeTray) };
    if message != 0 && message == tray.reopen_message {
        tray.restore();
        return 0;
    }
    if message != 0 && message == tray.quit_message {
        // A newer Midway Helper is starting and takes this one's place.
        tray.quit();
        return 0;
    }
    if message == CALLBACK && tray.icon_added.get() {
        match lparam as u16 as u32 {
            NIN_SELECT | KEY_SELECT | WM_LBUTTONUP => tray.restore(),
            WM_CONTEXTMENU => tray.menu(POINT {
                x: wparam as i16 as i32,
                y: (wparam >> 16) as i16 as i32,
            }),
            WM_RBUTTONUP => {
                // Legacy notifications don't include the cursor position.
                let mut cursor = POINT { x: 0, y: 0 };
                // SAFETY: the POINT is writable and is used only when the call succeeds.
                if unsafe { GetCursorPos(&mut cursor) } != 0 {
                    tray.menu(cursor);
                }
            }
            _ => {}
        }
        return 0;
    }
    if message == tray.taskbar_created && message != 0 && !tray.add_icon() && tray.hidden.get() {
        // Explorer dropped its icons when it restarted.
        tray.restore();
    }
    if message == WM_NCDESTROY {
        tray.remove_icon();
        tray.window.set(0);
        // SAFETY: the window is still valid during WM_NCDESTROY.
        unsafe { RemoveWindowSubclass(window, Some(tray_proc), id) };
    }
    // SAFETY: continue normal processing for this window's message.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

impl NativeTray {
    fn icon_data(&self) -> NOTIFYICONDATAW {
        // SAFETY: this Win32 structure consists of integers and buffers that allow zero.
        let mut data: NOTIFYICONDATAW = unsafe { mem::zeroed() };
        data.cbSize = mem::size_of_val(&data) as u32;
        data.hWnd = self.window.get();
        data.uID = ICON;
        data
    }

    fn add_icon(&self) -> bool {
        let mut data = self.icon_data();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = CALLBACK;
        for (slot, letter) in data.szTip.iter_mut().zip("Midway Helper".encode_utf16()) {
            *slot = letter;
        }
        // SAFETY: the icon is shared by Windows. The notification data is valid for each call.
        let added = unsafe {
            data.hIcon = crate::app_icon::load_small();
            let added = Shell_NotifyIconW(NIM_ADD, &data) != 0;
            if added {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
            added
        };
        self.icon_added.set(added);
        added
    }

    fn remove_icon(&self) {
        if self.icon_added.replace(false) {
            // SAFETY: use the same window and icon ID that registered the icon.
            unsafe { Shell_NotifyIconW(NIM_DELETE, &self.icon_data()) };
        }
    }

    fn restore(&self) {
        let window = self.window.get();
        self.reopened.set(true);
        self.hidden.set(false);
        // SAFETY: the user clicked our icon to restore this window and give it focus.
        unsafe {
            ShowWindow(
                window,
                if IsIconic(window) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(window);
        }
        self.ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        self.ctx.request_repaint();
    }

    fn menu(&self, point: POINT) {
        if self.menu_open.replace(true) {
            return;
        }
        let action = self.track_menu(point);
        self.menu_open.set(false);
        match action {
            OPEN => self.restore(),
            EXIT => self.quit(),
            // SAFETY: return focus to the notification area when the menu was dismissed.
            _ => unsafe {
                Shell_NotifyIconW(NIM_SETFOCUS, &self.icon_data());
            },
        }
    }

    fn track_menu(&self, point: POINT) -> i32 {
        let window = self.window.get();
        let (show, exit) = match self.lang.get() {
            Lang::Es => ("Abrir Midway Helper", "Salir"),
            Lang::En => ("Open Midway Helper", "Exit"),
        };
        let show = wide(show);
        let exit = wide(exit);
        let (point, alignment, exclusion) = self.menu_position(point);
        let class = wide("STATIC");
        let mut params = TPMPARAMS {
            cbSize: mem::size_of::<TPMPARAMS>() as u32,
            rcExclude: exclusion,
        };
        // SAFETY: the strings outlive the menu call, and the popup is destroyed here.
        unsafe {
            let menu = CreatePopupMenu();
            if menu == 0 {
                return 0;
            }
            AppendMenuW(menu, MF_STRING, OPEN as usize, show.as_ptr());
            AppendMenuW(menu, MF_STRING, EXIT as usize, exit.as_ptr());
            // Give the menu a topmost owner independent of the shop and its overlay.
            // This zero-sized window takes focus only for the user-opened tray menu.
            let popup_owner = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class.as_ptr(),
                ptr::null(),
                WS_POPUP,
                point.x,
                point.y,
                0,
                0,
                0,
                0,
                0,
                ptr::null(),
            );
            let owner = if popup_owner != 0 {
                ShowWindow(popup_owner, SW_SHOWNORMAL);
                popup_owner
            } else {
                window
            };
            SetForegroundWindow(owner);
            let action = TrackPopupMenuEx(
                menu,
                TPM_RETURNCMD
                    | TPM_NONOTIFY
                    | TPM_RIGHTBUTTON
                    | TPM_NOANIMATION
                    | TPM_VERTICAL
                    | alignment,
                point.x,
                point.y,
                owner,
                &mut params,
            );
            PostMessageW(window, WM_NULL, 0, 0);
            DestroyMenu(menu);
            if popup_owner != 0 {
                DestroyWindow(popup_owner);
            }
            action
        }
    }

    fn menu_position(&self, point: POINT) -> (POINT, u32, RECT) {
        // SAFETY: all query buffers are local Win32 structures. No other windows
        // are modified when identifying the taskbar or its overflow flyout.
        unsafe {
            let mut icon: NOTIFYICONIDENTIFIER = mem::zeroed();
            icon.cbSize = mem::size_of::<NOTIFYICONIDENTIFIER>() as u32;
            icon.hWnd = self.window.get();
            icon.uID = ICON;
            let mut anchor = RECT {
                left: point.x,
                right: point.x + 1,
                top: point.y,
                bottom: point.y + 1,
            };
            let mut icon_rect: RECT = mem::zeroed();
            if Shell_NotifyIconGetRect(&icon, &mut icon_rect) >= 0 {
                anchor = icon_rect;
            }
            let point = POINT {
                x: (anchor.left + anchor.right) / 2,
                y: (anchor.top + anchor.bottom) / 2,
            };
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = mem::zeroed();
            info.cbSize = mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return (point, TPM_BOTTOMALIGN | TPM_RIGHTALIGN, anchor);
            }
            let work = info.rcWork;
            let root = GetAncestor(WindowFromPoint(point), GA_ROOT);
            let mut root_pid = 0;
            let mut shell_pid = 0;
            GetWindowThreadProcessId(root, &mut root_pid);
            GetWindowThreadProcessId(GetShellWindow(), &mut shell_pid);
            if root_pid != 0
                && root_pid == shell_pid
                && let Some(bounds) = crate::window::rect(root)
                && bounds.bottom - bounds.top < work.bottom - work.top
            {
                anchor = bounds;
            }
            let alignment = if point.x >= (work.left + work.right) / 2 {
                TPM_RIGHTALIGN
            } else {
                TPM_LEFTALIGN
            };
            let x = point.x.clamp(work.left, work.right);
            let above = anchor.top.min(work.bottom) - work.top;
            let below = work.bottom - anchor.bottom.max(work.top);
            if above >= below {
                (
                    POINT {
                        x,
                        y: anchor.top.clamp(work.top, work.bottom),
                    },
                    alignment | TPM_BOTTOMALIGN,
                    anchor,
                )
            } else {
                (
                    POINT {
                        x,
                        y: anchor.bottom.clamp(work.top, work.bottom),
                    },
                    alignment | TPM_TOPALIGN,
                    anchor,
                )
            }
        }
    }

    fn quit(&self) {
        self.exiting.set(true);
        // SAFETY: this is the helper window's regular close request.
        if unsafe { PostMessageW(self.window.get(), WM_CLOSE, 0, 0) } == 0 {
            self.exiting.set(false);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a Windows Explorer notification area"]
    fn registers_a_tray_icon_for_a_hidden_window_and_requests_exit() {
        let class = wide("STATIC");
        // SAFETY: use a built-in Win32 class for a hidden, non-activating test window.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                class.as_ptr(),
                ptr::null(),
                WS_POPUP,
                -30000,
                -30000,
                20,
                20,
                0,
                0,
                0,
                ptr::null(),
            )
        };
        assert_ne!(window, 0);
        let tray = Tray::attach_window(window, &Context::default(), Lang::Es).unwrap();
        assert!(tray.0.icon_added.get());
        assert!(!tray.hidden());
        let registered = tray.prepare_to_hide();
        assert!(registered);
        assert!(tray.hidden());
        assert!(!tray.exiting());
        tray.0.quit();
        assert!(tray.exiting());
        // SAFETY: the queue writes one message into this buffer, for our own window.
        let mut message: MSG = unsafe { mem::zeroed() };
        assert_ne!(
            unsafe { PeekMessageW(&mut message, window, WM_CLOSE, WM_CLOSE, PM_REMOVE) },
            0
        );
        // This also exercises removal of the icon and callback in WM_NCDESTROY.
        unsafe { DestroyWindow(window) };
        assert!(!tray.0.icon_added.get());
        assert_eq!(tray.0.window.get(), 0);
    }
}
