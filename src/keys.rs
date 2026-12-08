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
    use super::shop_key_from;

    #[test]
    fn reads_shop_key() {
        let text = r#""Keys" { "ShopToggle" { "Key" "`" "Mode" "0" } "ShopTabBasics" { "Key" "a" } }"#;
        assert_eq!(shop_key_from(text).as_deref(), Some("`"));
    }

    #[test]
    fn missing_binding() {
        assert_eq!(shop_key_from(r#""Keys" { "ShopTabBasics" { "Key" "a" } }"#), None);
    }
}
