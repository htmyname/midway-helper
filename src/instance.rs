//! One Midway Helper at a time. Opening it again shows the copy already running, unless
//! the new copy is a newer version: then the old one is closed and the new one opens in
//! its place.

use std::{ffi::c_void, io, mem, path::Path, ptr, thread, time::Duration};

use windows_sys::Win32::{
    Foundation::{BOOL, CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WAIT_OBJECT_0},
    Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW},
    System::Threading::{
        CreateMutexW, GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
    },
    UI::{
        Shell::{NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW},
        WindowsAndMessaging::{
            EnumWindows, GetWindowTextW, GetWindowThreadProcessId, HWND_BROADCAST, PostMessageW,
            RegisterWindowMessageW,
        },
    },
};

use crate::updates::Version;

/// The installer looks for this name too. Development builds have their own, to run beside
/// the installed app without closing it.
const MUTEX: &str =
    if cfg!(debug_assertions) { "Local\\MidwayHelper.SingleInstance.Debug" } else { "Local\\MidwayHelper.SingleInstance" };
/// The main window's title, the same in every version.
const TITLE: &str = "Midway Helper";
/// The first version that quits when a newer one asks it to. Older ones are ended.
const QUITS_ON_REQUEST: Version = Version::new(0, 6, 6);
/// How long a closing copy gets to exit.
const EXIT_WAIT_MS: u32 = 5000;

pub struct Instance(HANDLE);

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: the guard owns this kernel handle.
        unsafe { CloseHandle(self.0) };
    }
}

/// None when another copy keeps running; this one should then exit.
pub fn single_instance() -> io::Result<Option<Instance>> {
    let name = wide(MUTEX);
    if let Some(instance) = claim(&name)? {
        return Ok(Some(instance));
    }
    let running = running_copies();
    let all_older = !running.is_empty() && running.iter().all(|copy| copy.version < Version::current());
    if all_older && running.iter().all(Running::close) {
        // The last handle to the mutex goes with the old process.
        for _ in 0..50 {
            if let Some(instance) = claim(&name)? {
                return Ok(Some(instance));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    let message = reopen_message();
    // SAFETY: the registered message has no pointer data. Only Midway Helper handles
    // it, including when its window is hidden in the tray.
    if message != 0 {
        unsafe { PostMessageW(HWND_BROADCAST, message, 0, 0) };
    }
    Ok(None)
}

fn claim(name: &[u16]) -> io::Result<Option<Instance>> {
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

/// Sent by a second copy that is not newer: the running copy shows its window.
pub fn reopen_message() -> u32 {
    register("MidwayHelper.ShowExistingWindow")
}

/// Sent by a newer copy or by the installer: the running copy exits, as with Exit in its tray menu.
pub fn quit_message() -> u32 {
    register(if cfg!(debug_assertions) { "MidwayHelper.Quit.Debug" } else { "MidwayHelper.Quit" })
}

fn register(name: &str) -> u32 {
    let name = wide(name);
    // SAFETY: the message name is NUL-terminated.
    unsafe { RegisterWindowMessageW(name.as_ptr()) }
}

/// Another Midway Helper process, found by its main window.
struct Running {
    window: HWND,
    process: HANDLE,
    version: Version,
}

impl Drop for Running {
    fn drop(&mut self) {
        // SAFETY: this handle was opened for this value.
        unsafe { CloseHandle(self.process) };
    }
}

impl Running {
    /// Asks the copy to exit, or ends it when it is too old to be asked or does not
    /// answer. True once it is gone.
    fn close(&self) -> bool {
        if self.version >= QUITS_ON_REQUEST {
            let message = quit_message();
            // SAFETY: a registered message without pointer data, to that copy's window.
            if message != 0 && unsafe { PostMessageW(self.window, message, 0, 0) } != 0 && self.wait() {
                return true;
            }
        }
        // SAFETY: the handle was opened with PROCESS_TERMINATE for this process, which
        // was checked to be Midway Helper.
        let ended = unsafe { TerminateProcess(self.process, 0) } != 0 && self.wait();
        if ended {
            // Windows keeps an ended process's tray icon until the mouse passes over it.
            // SAFETY: zeroed notification data is valid; it names the old window's icon.
            unsafe {
                let mut icon: NOTIFYICONDATAW = mem::zeroed();
                icon.cbSize = mem::size_of::<NOTIFYICONDATAW>() as u32;
                icon.hWnd = self.window;
                icon.uID = crate::tray::ICON;
                Shell_NotifyIconW(NIM_DELETE, &icon);
            }
        }
        ended
    }

    fn wait(&self) -> bool {
        // SAFETY: the handle was opened with PROCESS_SYNCHRONIZE.
        unsafe { WaitForSingleObject(self.process, EXIT_WAIT_MS) == WAIT_OBJECT_0 }
    }
}

/// The other Midway Helper processes: windows with its title whose program is
/// Midway Helper.
fn running_copies() -> Vec<Running> {
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call, while `windows` is alive.
    unsafe { EnumWindows(Some(titled), (&raw mut windows) as LPARAM) };
    // SAFETY: no arguments.
    let own = unsafe { GetCurrentProcessId() };
    let mut seen = Vec::new();
    let mut copies = Vec::new();
    for window in windows {
        let mut pid = 0;
        // SAFETY: the window came from EnumWindows; a closed one just yields 0.
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        if pid == 0 || pid == own || seen.contains(&pid) {
            continue;
        }
        seen.push(pid);
        // SAFETY: a plain open; the handle is closed by Running or right below.
        let process = unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid)
        };
        if process == 0 {
            continue;
        }
        match image_path(process).and_then(|path| identify(&path)) {
            Some(version) => copies.push(Running { window, process, version }),
            // SAFETY: opened above and not kept.
            None => unsafe {
                CloseHandle(process);
            },
        }
    }
    copies
}

unsafe extern "system" fn titled(window: HWND, list: LPARAM) -> BOOL {
    // SAFETY: running_copies passes its Vec, alive for the whole enumeration.
    let list = unsafe { &mut *(list as *mut Vec<HWND>) };
    let mut text = [0u16; 32];
    // SAFETY: the buffer's length is passed along with it.
    let len = unsafe { GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32) };
    if String::from_utf16_lossy(&text[..len.max(0) as usize]) == TITLE {
        list.push(window);
    }
    1
}

fn image_path(process: HANDLE) -> Option<Vec<u16>> {
    let mut path = vec![0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: the buffer holds `len` characters; the call writes at most that many.
    if unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    path.truncate(len as usize);
    Some(path)
}

/// The version of the Midway Helper at `path`, or None when it is another program.
fn identify(path: &[u16]) -> Option<Version> {
    let file_name = Path::new(&String::from_utf16_lossy(path))
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let info = file_version(path);
    ours(info.as_ref().map(|(product, version)| (product.as_str(), *version)), &file_name)
}

/// Whether a program is Midway Helper, from its version resource when it has one (0.5.0
/// and later), else from its file name, as the first releases had no version resource.
fn ours(info: Option<(&str, Version)>, file_name: &str) -> Option<Version> {
    match info {
        Some((product, version)) => (product == TITLE).then_some(version),
        None => file_name.to_lowercase().starts_with("midway-helper").then_some(Version::new(0, 0, 0)),
    }
}

/// A program's product name and version, from its version resource.
fn file_version(path: &[u16]) -> Option<(String, Version)> {
    let path: Vec<u16> = path.iter().copied().chain([0]).collect();
    // SAFETY: the path is NUL-terminated; every pointer VerQueryValueW returns points
    // into `data`, which outlives its use, and is read within the length it reports.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let block = data.as_ptr().cast::<c_void>();
        let query = |sub: &str| -> Option<(*const c_void, u32)> {
            let sub = wide(sub);
            let mut value = ptr::null_mut();
            let mut len = 0;
            (VerQueryValueW(block, sub.as_ptr(), &mut value, &mut len) != 0 && !value.is_null() && len > 0)
                .then_some((value.cast_const(), len))
        };
        let (fixed, len) = query("\\")?;
        if (len as usize) < mem::size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let fixed = &*fixed.cast::<VS_FIXEDFILEINFO>();
        let version = Version::new(
            fixed.dwProductVersionMS >> 16,
            fixed.dwProductVersionMS & 0xffff,
            fixed.dwProductVersionLS >> 16,
        );
        let (translation, len) = query("\\VarFileInfo\\Translation")?;
        if len < 4 {
            return None;
        }
        let pair = translation.cast::<u16>();
        let (lang, codepage) = (*pair, *pair.add(1));
        let (name, len) = query(&format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\ProductName"))?;
        let name = std::slice::from_raw_parts(name.cast::<u16>(), len as usize);
        let name = String::from_utf16_lossy(name).trim_end_matches('\0').to_owned();
        Some((name, version))
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::{Version, claim, file_version, identify, ours};

    #[test]
    fn one_instance_can_hold_the_name() {
        let name: Vec<u16> = format!("Local\\MidwayHelper.Test.{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let first = claim(&name).unwrap().unwrap();
        assert!(claim(&name).unwrap().is_none());
        drop(first);
        assert!(claim(&name).unwrap().is_some());
    }

    #[test]
    fn knows_midway_helper_by_its_product_name_or_first_file_names() {
        let v = Version::new(0, 6, 5);
        assert_eq!(ours(Some(("Midway Helper", v)), "anything.exe"), Some(v));
        assert_eq!(ours(Some(("Microsoft® Windows® Operating System", v)), "midway-helper.exe"), None);
        assert_eq!(ours(None, "midway-helper-v0.4.0.exe"), Some(Version::new(0, 0, 0)));
        assert_eq!(ours(None, "Midway-Helper.exe"), Some(Version::new(0, 0, 0)));
        assert_eq!(ours(None, "explorer.exe"), None);
    }

    #[test]
    fn reads_a_programs_version_resource() {
        let notepad: Vec<u16> = "C:\\Windows\\System32\\notepad.exe".encode_utf16().collect();
        let (product, version) = file_version(&notepad).expect("notepad has a version resource");
        assert!(product.contains("Windows"), "{product}");
        assert!(version > Version::new(5, 0, 0), "{version}");
        assert_eq!(identify(&notepad), None);
    }
}
