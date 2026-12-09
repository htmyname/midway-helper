//! The player's choices, kept between runs in `%APPDATA%\midway-helper\settings.json`.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Es,
    En,
}

/// Which edge of the window the shop sits on; the recipe panel takes the other side.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}

/// Dota's two shop layouts: categories in a grid of four icons a row, or one column each.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Grid,
    Columns,
}

/// Where the window was last left, in screen pixels. Both side edges are kept so the
/// window stays against the shop's side when its width changes with the recipe panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPosition {
    pub left: i32,
    pub top: i32,
    pub right: i32,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub lang: Lang,
    pub shop_side: Side,
    /// The shop tab that was open last.
    pub tab: String,
    pub layout: Layout,
    /// Whether the recipe panel is open beside the shop.
    pub recipe_panel: bool,
    /// Draw "How to build it" as a tree of icons, top-down, rather than as a list.
    pub recipe_tree: bool,
    /// Show the event's items that are in its files but have not been seen in matches.
    pub show_unreleased: bool,
    /// Show only what the hero being played can get, once that hero is known. Without a
    /// hero, everything shows.
    pub only_my_hero: bool,
    /// Hide Windows' title bar; the shop's top row then moves and closes the window.
    pub hide_title_bar: bool,
    /// Block user-initiated movement of the app window.
    pub lock_position: bool,
    /// Arm the shop hotkey once the connection screen is cleared.
    pub overlay_mode: bool,
    /// Size of the shop's icons, in percent of the size Dota draws its own shop icons at.
    pub scale: u32,
    /// Where the window was left, on any monitor. None until it has been placed once.
    pub window: Option<WindowPosition>,
    /// Ask GitHub for new versions at startup and every 12 hours.
    pub notify_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: Lang::Es,
            shop_side: Side::Right,
            tab: "antiques".to_owned(),
            layout: Layout::Grid,
            recipe_panel: false,
            recipe_tree: true,
            show_unreleased: false,
            only_my_hero: true,
            hide_title_bar: true,
            lock_position: true,
            overlay_mode: true,
            scale: 100,
            window: None,
            notify_updates: true,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        file()
            .and_then(|f| fs::read_to_string(f).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Best effort: a settings file that cannot be written only costs the choices.
    pub fn save(&self) {
        let Some(file) = file() else { return };
        if let Some(dir) = file.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = fs::write(file, text);
        }
    }
}

fn file() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join("midway-helper").join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::Settings;

    #[test]
    fn recipe_panel_defaults_to_closed_and_preserves_saved_choice() {
        assert!(!Settings::default().recipe_panel);
        assert!(!serde_json::from_str::<Settings>("{}").unwrap().recipe_panel);
        assert!(serde_json::from_str::<Settings>(r#"{"recipe_panel":true}"#).unwrap().recipe_panel);
    }

    #[test]
    fn the_shop_shows_only_the_heros_items_by_default() {
        assert!(Settings::default().only_my_hero);
        assert!(serde_json::from_str::<Settings>("{}").unwrap().only_my_hero);
        assert!(!serde_json::from_str::<Settings>(r#"{"only_my_hero":false}"#).unwrap().only_my_hero);
    }

    #[test]
    fn windows_title_bar_is_hidden_by_default() {
        assert!(Settings::default().hide_title_bar);
        assert!(serde_json::from_str::<Settings>("{}").unwrap().hide_title_bar);
        assert!(!serde_json::from_str::<Settings>(r#"{"hide_title_bar":false}"#).unwrap().hide_title_bar);
    }
}
