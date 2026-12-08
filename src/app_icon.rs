//! Loads the same app icon that Windows Explorer reads from the executable.

use std::ptr;

use windows_sys::Win32::{
    Foundation::HWND,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        GetSystemMetrics, HICON, ICON_BIG, ICON_SMALL, IDI_APPLICATION, IMAGE_ICON, LR_SHARED,
        LoadIconW, LoadImageW, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON, SendMessageW,
        WM_SETICON,
    },
};

// winresource's set_icon writes the application icon as resource ID 1.
const APP_ICON: *const u16 = ptr::without_provenance(1);

pub fn load_small() -> HICON {
    load(SM_CXSMICON, SM_CYSMICON)
}

fn load(width: i32, height: i32) -> HICON {
    // SAFETY: load a shared icon from the current executable using a Win32 resource ID.
    unsafe {
        let module = GetModuleHandleW(ptr::null());
        let icon = LoadImageW(
            module,
            APP_ICON,
            IMAGE_ICON,
            GetSystemMetrics(width),
            GetSystemMetrics(height),
            LR_SHARED,
        );
        if icon == 0 {
            LoadIconW(0, IDI_APPLICATION)
        } else {
            icon
        }
    }
}

pub fn set_window(window: HWND) {
    let small = load_small();
    let big = load(SM_CXICON, SM_CYICON);
    // SAFETY: the caller supplies our live window, and the shared handles stay valid.
    unsafe {
        SendMessageW(window, WM_SETICON, ICON_SMALL as usize, small);
        SendMessageW(window, WM_SETICON, ICON_BIG as usize, big);
    }
}
