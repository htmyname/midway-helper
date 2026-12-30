//! Tells the player about new versions: asks GitHub for the latest release, at startup and
//! every 12 hours while the app runs (when "Notify me of new versions" is on), or when the
//! player asks. The request only reads GitHub's public release information; the app sends
//! nothing about the player. It goes through Windows' own HTTP stack (WinHTTP), so it
//! follows the system's proxy settings and certificate checks.
//!
//! When the player chooses to update, it downloads that release's installer from GitHub,
//! checks it against the SHA-256 GitHub publishes for the file, and runs it. The installer
//! closes this copy, installs the new version and opens it.

use std::{
    ffi::c_void,
    fmt, fs, io,
    path::PathBuf,
    process::Command,
    ptr,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use serde::Deserialize;
use windows_sys::Win32::{
    Networking::WinHttp::*,
    Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash},
};

use crate::settings::Lang;

const HOST: &str = "api.github.com";
const LATEST: &str = "/repos/htmyname/midway-helper/releases/latest";
const DOWNLOAD_HOST: &str = "github.com";
const DOWNLOADS: &str = "/htmyname/midway-helper/releases/download";
pub const RELEASES: &str = "https://github.com/htmyname/midway-helper/releases";
/// Where the builds come from.
pub const BUILDS_SOURCE: &str = "https://midwaymadness.org/run-advisor";
/// While the app keeps running, in the tray for example, it asks again this often.
const INTERVAL: Duration = Duration::from_secs(12 * 60 * 60);
const TIMEOUT_MS: i32 = 10_000;
const MAX_BODY: usize = 1 << 20;
const MAX_INSTALLER: usize = 64 << 20;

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

    /// The name of this version's installer among the release's files.
    fn installer(self) -> String {
        format!("MidwayHelper-Setup-v{self}.exe")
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
    /// Getting the installer; the number is the percentage done.
    Downloading(Version, u8),
    /// The installer is running and is about to close this copy.
    Installing(Version),
    /// The installer could not be downloaded, checked or run.
    UpdateFailed(Version),
}

type Sha256 = [u8; 32];

/// The latest release: its version and, when it has an installer, the SHA-256 GitHub
/// publishes for it.
#[derive(Clone, Copy, Debug)]
struct Latest {
    version: Version,
    installer: Option<Sha256>,
}

pub struct Updates {
    state: Arc<Mutex<Check>>,
    latest: Arc<Mutex<Option<Latest>>>,
    last: Option<Instant>,
}

impl Updates {
    pub fn new() -> Self {
        Self { state: Arc::new(Mutex::new(Check::NotYet)), latest: Arc::new(Mutex::new(None)), last: None }
    }

    pub fn state(&self) -> Check {
        *self.state.lock().unwrap()
    }

    /// Asks GitHub now, unless a check or an update is already under way.
    pub fn check(&mut self, ctx: &egui::Context) {
        self.last = Some(Instant::now());
        {
            let mut state = self.state.lock().unwrap();
            if matches!(*state, Check::Checking | Check::Downloading(..) | Check::Installing(_)) {
                return;
            }
            *state = Check::Checking;
        }
        let (state, found) = (Arc::clone(&self.state), Arc::clone(&self.latest));
        let ctx = ctx.clone();
        let spawned = thread::Builder::new().name("update-check".into()).spawn(move || {
            let result = match latest() {
                Ok(latest) => {
                    *found.lock().unwrap() = Some(latest);
                    if latest.version > Version::current() { Check::Available(latest.version) } else { Check::UpToDate }
                }
                Err(_) => Check::Failed,
            };
            *state.lock().unwrap() = result;
            ctx.request_repaint();
        });
        if spawned.is_err() {
            *self.state.lock().unwrap() = Check::Failed;
        }
    }

    /// Downloads the new version's installer and runs it. When that has failed before, or
    /// the release has no installer to check, opens its page on GitHub instead.
    pub fn install(&self, ctx: &egui::Context, lang: Lang) {
        let version = match self.state() {
            Check::Available(version) => version,
            Check::UpdateFailed(version) => return open_in_browser(&version.url()),
            _ => return,
        };
        let latest = *self.latest.lock().unwrap();
        let Some(digest) = latest.filter(|latest| latest.version == version).and_then(|latest| latest.installer) else {
            return open_in_browser(&version.url());
        };
        *self.state.lock().unwrap() = Check::Downloading(version, 0);
        let state = Arc::clone(&self.state);
        let ctx = ctx.clone();
        let spawned = thread::Builder::new().name("update-download".into()).spawn(move || {
            let result = download(version, &digest, |percent| {
                *state.lock().unwrap() = Check::Downloading(version, percent);
                ctx.request_repaint();
            })
            .and_then(|installer| run_installer(&installer, lang));
            *state.lock().unwrap() = if result.is_ok() { Check::Installing(version) } else { Check::UpdateFailed(version) };
            ctx.request_repaint();
        });
        if spawned.is_err() {
            *self.state.lock().unwrap() = Check::UpdateFailed(version);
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
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    /// "sha256:" and the hash in hexadecimal.
    digest: Option<String>,
}

fn latest() -> io::Result<Latest> {
    read_release(&get(HOST, LATEST, MAX_BODY, |_, _| ())?)
}

fn read_release(body: &[u8]) -> io::Result<Latest> {
    let release: Release = serde_json::from_slice(body).map_err(io::Error::other)?;
    let version = Version::parse(&release.tag_name)
        .ok_or_else(|| io::Error::other("the latest release's tag is not a version"))?;
    let installer = release
        .assets
        .iter()
        .find(|asset| asset.name == version.installer())
        .and_then(|asset| parse_digest(asset.digest.as_deref()?));
    Ok(Latest { version, installer })
}

fn parse_digest(text: &str) -> Option<Sha256> {
    let hex = text.strip_prefix("sha256:")?;
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut digest = [0; 32];
    for (i, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(digest)
}

fn sha256(data: &[u8]) -> io::Result<Sha256> {
    let len = u32::try_from(data.len()).map_err(io::Error::other)?;
    let mut digest = [0; 32];
    // SAFETY: both buffers are passed with their own lengths; the algorithm is one of
    // Windows' built-in pseudo handles and takes no secret.
    let status = unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, ptr::null(), 0, data.as_ptr(), len, digest.as_mut_ptr(), 32)
    };
    if status == 0 { Ok(digest) } else { Err(io::Error::other(format!("BCryptHash failed: {status:#x}"))) }
}

/// Downloads a version's installer into the temporary folder, if it is the file GitHub
/// published. The address is built here, not taken from the server's answer.
fn download(version: Version, digest: &Sha256, mut progress: impl FnMut(u8)) -> io::Result<PathBuf> {
    let name = version.installer();
    let mut shown = 0;
    let body = get(DOWNLOAD_HOST, &format!("{DOWNLOADS}/v{version}/{name}"), MAX_INSTALLER, |done, total| {
        let percent = if total == 0 { 0 } else { (done * 100 / total).min(100) as u8 };
        if percent != shown {
            shown = percent;
            progress(percent);
        }
    })?;
    if sha256(&body)? != *digest {
        return Err(io::Error::other("the installer is not the published file"));
    }
    let folder = std::env::temp_dir().join("midway-helper-update");
    fs::create_dir_all(&folder)?;
    let path = folder.join(name);
    fs::write(&path, body)?;
    Ok(path)
}

/// Runs the installer showing only its progress. It closes this copy, keeps the folder of
/// an earlier installation, and opens the new version at the end.
fn run_installer(path: &std::path::Path, lang: Lang) -> io::Result<()> {
    let lang = match lang {
        Lang::Es => "/LANG=es",
        Lang::En => "/LANG=en",
    };
    Command::new(path).args(["/SILENT", "/NORESTART", lang]).spawn().map(|_| ())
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

/// A GET over HTTPS to `host` and `path`, returning the body of a 200 response of at most
/// `max` bytes. `progress` gets the bytes read and the total, 0 when it is not known.
/// WinHTTP follows GitHub's redirect to its file storage, and never to plain HTTP.
fn get(host: &str, path: &str, max: usize, mut progress: impl FnMut(usize, usize)) -> io::Result<Vec<u8>> {
    let agent = wide(concat!("midway-helper/", env!("CARGO_PKG_VERSION")));
    let (host, path, verb) = (wide(host), wide(path), wide("GET"));
    let headers = wide(if max == MAX_BODY {
        "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n"
    } else {
        "Accept: application/octet-stream\r\n"
    });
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

        let mut total: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        // Without a length the download still works; only its percentage is missing.
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&raw mut total).cast(),
            &mut size,
            ptr::null_mut(),
        );

        let mut body = Vec::new();
        loop {
            let mut available = 0;
            check(WinHttpQueryDataAvailable(request.0, &mut available))?;
            if available == 0 {
                break;
            }
            if body.len() + available as usize > max {
                return Err(io::Error::other("the answer is too large"));
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read = 0;
            check(WinHttpReadData(request.0, body[start..].as_mut_ptr().cast(), available, &mut read))?;
            body.truncate(start + read as usize);
            if read == 0 {
                return Err(io::Error::other("the answer was cut short"));
            }
            progress(body.len(), total as usize);
        }
        Ok(body)
    }
}

/// Opens one of this project's pages on GitHub, or the site the builds come from, in the player's browser.
pub fn open_in_browser(url: &str) {
    if !url.starts_with(RELEASES) && url != BUILDS_SOURCE {
        return;
    }
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let (verb, url) = (wide("open"), wide(url));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe { ShellExecuteW(0, verb.as_ptr(), url.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL) };
}

#[cfg(test)]
mod tests {
    use super::{RELEASES, Version, parse_digest, read_release, sha256};

    /// Talks to GitHub, so it only runs when asked: cargo test -- --ignored latest_release
    #[test]
    #[ignore = "needs the network"]
    fn latest_release_is_readable() {
        let latest = super::latest().unwrap();
        assert!(latest.version >= Version(0, 6, 2), "{latest:?}");
    }

    /// Downloads a published file through GitHub's redirect: cargo test -- --ignored downloads
    #[test]
    #[ignore = "needs the network"]
    fn downloads_a_release_file_with_its_progress() {
        let path = format!("{}/v0.7.1/midway-helper-v0.7.1.exe", super::DOWNLOADS);
        let mut last = (0, 0);
        let body = super::get(super::DOWNLOAD_HOST, &path, super::MAX_INSTALLER, |done, total| last = (done, total)).unwrap();
        assert_eq!(last, (body.len(), body.len()));
        let expected = "sha256:9b4c82b0d837288d61d1558a4853296dbcf07d7686280443c319b8830b18262a";
        assert_eq!(Some(sha256(&body).unwrap()), parse_digest(expected));
    }

    #[test]
    fn finds_the_installer_of_the_latest_release_and_its_hash() {
        let hash = "ab".repeat(32);
        let release = |name: &str, digest: &str| {
            let json = format!(r#"{{"tag_name":"v9.1.0","assets":[{{"name":"notes.txt","digest":null}},{{"name":"{name}","digest":"{digest}"}}]}}"#);
            read_release(json.as_bytes()).unwrap()
        };
        let latest = release("MidwayHelper-Setup-v9.1.0.exe", &format!("sha256:{hash}"));
        assert_eq!(latest.version, Version(9, 1, 0));
        assert_eq!(latest.installer, Some([0xab; 32]));
        // Another version's installer, another program or an unusable hash do not count.
        assert_eq!(release("MidwayHelper-Setup-v9.0.0.exe", &format!("sha256:{hash}")).installer, None);
        assert_eq!(release("midway-helper-v9.1.0.exe", &format!("sha256:{hash}")).installer, None);
        for bad in ["", "sha256:", "md5:abcd", "sha256:zz", &format!("sha256:{}", "g".repeat(64)), &hash] {
            assert_eq!(release("MidwayHelper-Setup-v9.1.0.exe", bad).installer, None, "{bad}");
        }
    }

    #[test]
    fn hashes_as_sha256() {
        let empty = "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(Some(sha256(b"").unwrap()), parse_digest(empty));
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
