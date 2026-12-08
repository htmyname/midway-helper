//! Finds Steam and the Dota 2 install on this PC.

use std::{fs, path::PathBuf};

pub fn steam_dir() -> Option<PathBuf> {
    registry_steam_path()
        .into_iter()
        .chain([
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"C:\Program Files\Steam"),
        ])
        .find(|p| p.join("userdata").is_dir())
}

/// The `dota 2 beta` folder, in whichever Steam library holds it.
pub fn dota_dir() -> Option<PathBuf> {
    let steam = steam_dir()?;
    let vdf = fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    std::iter::once(steam)
        .chain(library_paths(&vdf))
        .map(|library| library.join("steamapps/common/dota 2 beta"))
        .find(|dota| dota.join("game/dota").is_dir())
}

/// Every `"path" "<folder>"` in libraryfolders.vdf, with its backslashes unescaped.
fn library_paths(vdf: &str) -> Vec<PathBuf> {
    let quoted: Vec<&str> = vdf.split('"').skip(1).step_by(2).collect();
    quoted
        .windows(2)
        .filter(|pair| pair[0].eq_ignore_ascii_case("path"))
        .map(|pair| PathBuf::from(pair[1].replace(r"\\", r"\")))
        .collect()
}

/// `HKCU\Software\Valve\Steam\SteamPath`, written by the Steam client.
fn registry_steam_path() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};

    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value) = (wide(r"Software\Valve\Steam"), wide("SteamPath"));
    let mut buf = [0u16; 512];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the strings are NUL-terminated and `size` is the buffer's length in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

#[cfg(test)]
mod tests {
    use super::library_paths;
    use std::path::PathBuf;

    #[test]
    fn reads_library_folders() {
        let vdf = r#""libraryfolders" { "0" { "path" "C:\\Program Files (x86)\\Steam" "apps" { "570" "1" } }
            "1" { "path" "D:\\SteamLibrary" } }"#;
        assert_eq!(
            library_paths(vdf),
            [PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"D:\SteamLibrary")]
        );
    }
}
