//! Finds the key the player uses to open the shop in Dota 2.
//!
//! Dota keeps each account's bindings in
//! `<Steam>/userdata/<account>/570/remote/cfg/dotakeys_personal.lst`, a KeyValues file
//! where the shop is the `ShopToggle` action.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy)]
pub enum ShopKey {
    Virtual(u16),
    ScanCode(u32),
}

impl ShopKey {
    pub fn parse(name: &str) -> Option<Self> {
        let name = name.to_ascii_uppercase();
        let key = match name.as_str() {
            // Dota names these keys by their positions on a US keyboard.
            "`" => return Some(Self::ScanCode(0x29)),
            "-" => return Some(Self::ScanCode(0x0C)),
            "=" => return Some(Self::ScanCode(0x0D)),
            "[" => return Some(Self::ScanCode(0x1A)),
            "]" => return Some(Self::ScanCode(0x1B)),
            ";" => return Some(Self::ScanCode(0x27)),
            "'" => return Some(Self::ScanCode(0x28)),
            "\\" => return Some(Self::ScanCode(0x2B)),
            "," => return Some(Self::ScanCode(0x33)),
            "." => return Some(Self::ScanCode(0x34)),
            "/" => return Some(Self::ScanCode(0x35)),
            "BACKSPACE" => VK_BACK,
            "TAB" => VK_TAB,
            "ENTER" => VK_RETURN,
            "SPACE" => VK_SPACE,
            "ESCAPE" => VK_ESCAPE,
            "CAPSLOCK" => VK_CAPITAL,
            "UPARROW" => VK_UP,
            "DOWNARROW" => VK_DOWN,
            "LEFTARROW" => VK_LEFT,
            "RIGHTARROW" => VK_RIGHT,
            "INS" | "INSERT" => VK_INSERT,
            "DEL" | "DELETE" => VK_DELETE,
            "HOME" => VK_HOME,
            "END" => VK_END,
            "PGUP" => VK_PRIOR,
            "PGDN" => VK_NEXT,
            "PAUSE" => VK_PAUSE,
            "NUMLOCK" => VK_NUMLOCK,
            "SCROLLLOCK" => VK_SCROLL,
            "SHIFT" => VK_LSHIFT,
            "RSHIFT" => VK_RSHIFT,
            "CTRL" => VK_LCONTROL,
            "RCTRL" => VK_RCONTROL,
            "ALT" => VK_LMENU,
            "RALT" => VK_RMENU,
            "KP_PLUS" => VK_ADD,
            "KP_MINUS" => VK_SUBTRACT,
            "KP_MULTIPLY" => VK_MULTIPLY,
            "KP_DIVIDE" | "KP_SLASH" => VK_DIVIDE,
            "KP_DECIMAL" | "KP_DEL" => VK_DECIMAL,
            "KP_INS" => VK_NUMPAD0,
            "KP_END" => VK_NUMPAD1,
            "KP_DOWNARROW" => VK_NUMPAD2,
            "KP_PGDN" => VK_NUMPAD3,
            "KP_LEFTARROW" => VK_NUMPAD4,
            "KP_RIGHTARROW" => VK_NUMPAD6,
            "KP_HOME" => VK_NUMPAD7,
            "KP_UPARROW" => VK_NUMPAD8,
            "KP_PGUP" => VK_NUMPAD9,
            "MOUSE1" => VK_LBUTTON,
            "MOUSE2" => VK_RBUTTON,
            "MOUSE3" => VK_MBUTTON,
            "MOUSE4" => VK_XBUTTON1,
            "MOUSE5" => VK_XBUTTON2,
            _ => match name.as_bytes() {
                [key @ (b'A'..=b'Z' | b'0'..=b'9')] => u16::from(*key),
                [b'K', b'P', b'_', digit @ b'0'..=b'9'] => VK_NUMPAD0 + u16::from(digit - b'0'),
                _ => {
                    let function = name.strip_prefix('F')?.parse::<u16>().ok()?;
                    VK_F1 + (1..=24).contains(&function).then_some(function)? - 1
                }
            },
        };
        Some(Self::Virtual(key))
    }

    pub fn virtual_key(self, thread: u32) -> i32 {
        match self {
            Self::Virtual(key) => i32::from(key),
            // SAFETY: this only translates a scan code using the foreground thread's layout.
            Self::ScanCode(code) => unsafe {
                MapVirtualKeyExW(code, MAPVK_VSC_TO_VK_EX, GetKeyboardLayout(thread)) as i32
            },
        }
    }
}

/// The shop key as Dota writes it (for example "`" or "F4"), or `None` if no binding
/// file was found.
pub fn dota_shop_key() -> Option<String> {
    let steam = crate::steam::steam_dir()?;
    let file = newest_bindings_file(&steam)?;
    let text = fs::read_to_string(file).ok()?;
    shop_key_from(&text)
}

/// The account that played most recently has the newest bindings file.
fn newest_bindings_file(steam: &Path) -> Option<PathBuf> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for account in fs::read_dir(steam.join("userdata")).ok()?.flatten() {
        let file = account.path().join("570/remote/cfg/dotakeys_personal.lst");
        let Ok(modified) = fs::metadata(&file).and_then(|m| m.modified()) else {
            continue;
        };
        if best.as_ref().is_none_or(|(t, _)| modified > *t) {
            best = Some((modified, file));
        }
    }
    best.map(|(_, f)| f)
}

/// Reads `"ShopToggle" { "Key" "<key>" }` from the bindings file.
fn shop_key_from(text: &str) -> Option<String> {
    let block_start = text.find("\"ShopToggle\"")?;
    let block = &text[block_start..];
    let block = &block[..block.find('}')?];
    let mut quoted = block.split('"').skip(1).step_by(2);
    while let Some(token) = quoted.next() {
        if token.eq_ignore_ascii_case("Key") {
            return quoted.next().filter(|k| !k.is_empty()).map(str::to_owned);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{ShopKey, shop_key_from};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_F4, VK_XBUTTON1};

    #[test]
    fn reads_shop_key() {
        let text = r#""Keys" { "ShopToggle" { "Key" "`" "Mode" "0" } "ShopTabBasics" { "Key" "a" } }"#;
        assert_eq!(shop_key_from(text).as_deref(), Some("`"));
    }

    #[test]
    fn missing_binding() {
        assert_eq!(shop_key_from(r#""Keys" { "ShopTabBasics" { "Key" "a" } }"#), None);
    }

    #[test]
    fn maps_dota_shop_bindings() {
        assert!(matches!(ShopKey::parse("`"), Some(ShopKey::ScanCode(0x29))));
        assert!(matches!(ShopKey::parse("f4"), Some(ShopKey::Virtual(VK_F4))));
        assert!(matches!(ShopKey::parse("MOUSE4"), Some(ShopKey::Virtual(VK_XBUTTON1))));
        assert!(ShopKey::parse("unbound").is_none());
    }
}
