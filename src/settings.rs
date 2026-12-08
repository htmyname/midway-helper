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
    /// Show the items that are in the game files but not out yet.
    pub show_unreleased: bool,
    /// Show only what the hero being played can get, once that hero is known.
    pub only_my_hero: bool,
    /// Hide Windows' title bar; the shop's top row then moves and closes the window.
    pub hide_title_bar: bool,
    /// Size of the whole interface: 1.0 is 100%.
    pub zoom: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: Lang::Es,
            shop_side: Side::Right,
            tab: "antiques".to_owned(),
            layout: Layout::Grid,
            recipe_panel: true,
            show_unreleased: false,
            only_my_hero: false,
            hide_title_bar: false,
            zoom: 1.0,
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
