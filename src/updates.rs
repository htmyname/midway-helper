//! Tells the player about new versions: asks GitHub for the latest release, at startup and
//! every 12 hours while the app runs (when "Notify me of new versions" is on), or when the
//! player asks. The request only reads GitHub's public release information; the app sends
//! nothing about the player. It goes through Windows' own HTTP stack (WinHTTP), so it
//! follows the system's proxy settings and certificate checks.

use std::{
    ffi::c_void,
    fmt, io, ptr,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use serde::Deserialize;
use windows_sys::Win32::Networking::WinHttp::*;

const HOST: &str = "api.github.com";
const LATEST: &str = "/repos/htmyname/midway-helper/releases/latest";
pub const RELEASES: &str = "https://github.com/htmyname/midway-helper/releases";
/// While the app keeps running, in the tray for example, it asks again this often.
const INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
const TIMEOUT_MS: i32 = 10_000;
const MAX_BODY: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(u32, u32, u32);

impl Version {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self(major, minor, patch)
    }

    /// "0.6.3" or "v0.6.3"; nothing else, so a tag from the server cannot smuggle in
    /// anything that ends up in a URL.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|p| {
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).then(|| p.parse::<u32>().ok()).flatten()
        });
        let version = Version(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("the package version is MAJOR.MINOR.PATCH")
    }

    /// This version's page on GitHub, built here rather than taken from the server's answer.
    pub fn url(self) -> String {
        format!("{RELEASES}/tag/v{self}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Check {
    NotYet,
    Checking,
    UpToDate,
    Available(Version),
    Failed,
}

pub struct Updates {
    state: Arc<Mutex<Check>>,
    last: Option<Instant>,
}

impl Updates {
    pub fn new() -> Self {
        Self { state: Arc::new(Mutex::new(Check::NotYet)), last: None }
    }

    pub fn state(&self) -> Check {
        *self.state.lock().unwrap()
    }

    /// Asks GitHub now, unless a check is already under way.
    pub fn check(&mut self, ctx: &egui::Context) {
        {
            let mut state = self.state.lock().unwrap();
            if *state == Check::Checking {
                return;
            }
            *state = Check::Checking;
        }
        self.last = Some(Instant::now());
        let state = Arc::clone(&self.state);
        let ctx = ctx.clone();
        let spawned = thread::Builder::new().name("update-check".into()).spawn(move || {
            let result = match latest() {
                Ok(latest) if latest > Version::current() => Check::Available(latest),
                Ok(_) => Check::UpToDate,
                Err(_) => Check::Failed,
            };
            *state.lock().unwrap() = result;
            ctx.request_repaint();
        });
        if spawned.is_err() {
            *self.state.lock().unwrap() = Check::Failed;
        }
    }

    /// Checks at startup and every 12 hours after that. Call it every frame while
    /// notifications are on.
    pub fn check_when_due(&mut self, ctx: &egui::Context) {
        match self.last.map(|last| INTERVAL.saturating_sub(last.elapsed())) {
            None => self.check(ctx),
            Some(wait) if wait.is_zero() => self.check(ctx),
            Some(wait) => ctx.request_repaint_after(wait),
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

fn latest() -> io::Result<Version> {
    let body = get(HOST, LATEST)?;
    let release: Release = serde_json::from_slice(&body).map_err(io::Error::other)?;
    Version::parse(&release.tag_name).ok_or_else(|| io::Error::other("the latest release's tag is not a version"))
}

/// A WinHTTP handle, closed when dropped.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> io::Result<Self> {
        if handle.is_null() { Err(io::Error::last_os_error()) } else { Ok(Self(handle)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from WinHTTP and is closed once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn check(ok: i32) -> io::Result<()> {
    if ok != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A GET over HTTPS to `host` and `path`, returning the body of a 200 response.
fn get(host: &str, path: &str) -> io::Result<Vec<u8>> {
    let agent = wide(concat!("midway-helper/", env!("CARGO_PKG_VERSION")));
    let (host, path, verb) = (wide(host), wide(path), wide("GET"));
    let headers = wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
    // SAFETY: every string is NUL-terminated and outlives the calls, each handle is
    // checked before use and closed by Handle, and the buffers are sized as passed.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        ))?;
        check(WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS))?;
        let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        check(WinHttpSendRequest(request.0, headers.as_ptr(), u32::MAX, ptr::null(), 0, 0, 0))?;
        check(WinHttpReceiveResponse(request.0, ptr::null_mut()))?;

        let mut status: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut status).cast(),
            &mut size,
            ptr::null_mut(),
        ))?;
        if status != 200 {
            return Err(io::Error::other(format!("GitHub answered {status}")));
        }

        let mut body = Vec::new();
        loop {
            let mut available = 0;
            check(WinHttpQueryDataAvailable(request.0, &mut available))?;
            if available == 0 {
                break;
            }
            if body.len() + available as usize > MAX_BODY {
                return Err(io::Error::other("the answer is too large"));
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read = 0;
            check(WinHttpReadData(request.0, body[start..].as_mut_ptr().cast(), available, &mut read))?;
            body.truncate(start + read as usize);
        }
        Ok(body)
    }
}

/// Opens one of this project's pages on GitHub in the player's browser.
pub fn open_in_browser(url: &str) {
    if !url.starts_with(RELEASES) {
        return;
    }
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (verb, url) = (wide("open"), wide(url));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe { ShellExecuteW(0, verb.as_ptr(), url.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL) };
}

#[cfg(test)]
mod tests {
    use super::{RELEASES, Version};

    /// Talks to GitHub, so it only runs when asked: cargo test -- --ignored latest_release
    #[test]
    #[ignore = "needs the network"]
    fn latest_release_is_readable() {
        let latest = super::latest().unwrap();
        assert!(latest >= Version(0, 6, 2), "{latest}");
    }

    #[test]
    fn reads_and_compares_versions() {
        assert_eq!(Version::parse("v0.6.3"), Some(Version(0, 6, 3)));
        assert_eq!(Version::parse("1.10.0"), Some(Version(1, 10, 0)));
        assert!(Version(0, 10, 0) > Version(0, 9, 9));
        assert!(Version(1, 0, 0) > Version(0, 99, 99));
        for bad in ["", "v1.2", "1.2.3.4", "v1.2.x", "1.2.3-beta", "1.2.3/../../evil", "v1.+2.3"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert_eq!(Version(0, 6, 4).url(), format!("{RELEASES}/tag/v0.6.4"));
        assert!(Version::current() >= Version(0, 6, 3));
    }
}
