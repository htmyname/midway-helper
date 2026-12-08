//! Item and recipe data, built by tools/extract_data.py and embedded at compile time.

use std::collections::HashMap;

use serde::Deserialize;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

static ITEMS_JSON: &str = include_str!("../data/items.json");

#[derive(Deserialize)]
pub struct Recipe {
    pub components: Vec<String>,
    /// Gold for the recipe scroll; 0 means the parts combine on their own.
    pub scroll_cost: u32,
}

#[derive(Deserialize)]
pub struct Item {
    pub name_en: String,
    pub name_es: String,
    /// Full price, worked out from the parts.
    pub cost: u32,
    /// The price written in the game files, which is stale for a few antiques.
    pub listed_cost: u32,
    pub antique: bool,
    /// In the game files but not out yet (no image anywhere in the game).
    #[serde(default)]
    pub unreleased: bool,
    pub recipes: Vec<Recipe>,
    pub used_in: Vec<String>,
}

/// A piece of text in both languages, most of them taken from the game's own files.
#[derive(Deserialize)]
pub struct Text {
    pub name_en: String,
    pub name_es: String,
}

#[derive(Deserialize)]
pub struct Category {
    #[serde(flatten)]
    pub name: Text,
    pub items: Vec<String>,
}

/// A tab of the shop: Dota's Basics and Upgrades, and one for the event's items.
#[derive(Deserialize)]
pub struct Tab {
    pub id: String,
    #[serde(flatten)]
    pub name: Text,
    pub categories: Vec<Category>,
}

#[derive(Deserialize)]
pub struct Db {
    pub items: HashMap<String, Item>,
    pub shop: Vec<Tab>,
    /// Interface strings from the game: "search", "search_results", "no_results",
    /// "recipe", "antique".
    pub ui: HashMap<String, Text>,
}

impl Db {
    pub fn load() -> Self {
        serde_json::from_str(ITEMS_JSON).expect("embedded items.json is valid")
    }
}
