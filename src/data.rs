//! Item and recipe data, built by tools/extract_data.py and embedded at compile time.

use std::collections::{HashMap, HashSet};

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
    /// Defined in the event's own item scripts rather than Dota's.
    #[serde(default)]
    pub event_item: bool,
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

/// A hero of the event and the items it can get: its pool from the game files, its own
/// hero items, and every part needed to build them.
#[derive(Deserialize)]
pub struct Hero {
    #[serde(flatten)]
    pub name: Text,
    pub items: HashSet<String>,
}

#[derive(Deserialize)]
pub struct Db {
    pub items: HashMap<String, Item>,
    pub shop: Vec<Tab>,
    /// Interface strings from the game: "search", "search_results", "no_results",
    /// "recipe", "antique".
    pub ui: HashMap<String, Text>,
    /// Keyed by the game's hero name, such as `npc_dota_hero_hoodwink`.
    #[serde(default)]
    pub heroes: HashMap<String, Hero>,
}

impl Db {
    pub fn load() -> Self {
        serde_json::from_str(ITEMS_JSON).expect("embedded items.json is valid")
    }
}

impl Item {
    /// The event's own items other than antiques: hero items, event versions of Dota
    /// items, and a few more. They are in the event's files, but players have not been
    /// seen getting them, so they stay hidden until asked for.
    pub fn unconfirmed(&self) -> bool {
        self.unreleased || (self.event_item && !self.antique)
    }
}

#[cfg(test)]
mod tests {
    use super::Db;

    #[test]
    fn unconfirmed_event_items_are_hidden_apart_and_needed_by_nothing_shown() {
        let db = Db::load();
        let hidden: Vec<_> = db.items.iter().filter(|(_, i)| i.unconfirmed()).map(|(id, _)| id).collect();
        assert_eq!(hidden.len(), 16);
        assert!(db.items.values().filter(|i| i.antique).all(|i| !i.unconfirmed()));
        for (id, item) in db.items.iter().filter(|(_, i)| !i.unconfirmed()) {
            for part in item.recipes.iter().flat_map(|r| &r.components) {
                assert!(!db.items[part].unconfirmed(), "{id} needs the hidden {part}");
            }
        }
    }

    #[test]
    fn heroes_get_their_own_items_and_every_part() {
        let db = Db::load();
        assert_eq!(db.heroes.len(), 29);
        let hoodwink = &db.heroes["npc_dota_hero_hoodwink"];
        assert!(hoodwink.items.contains("item_dc_bandits_arbalest"));
        assert!(!hoodwink.items.contains("item_dc_cluster_bomb"), "a Techies item");
        for hero in db.heroes.values() {
            for id in &hero.items {
                for part in db.items[id].recipes.iter().flat_map(|r| &r.components) {
                    assert!(hero.items.contains(part), "{} gets {id} but not its part {part}", hero.name.name_en);
                }
            }
        }
    }
}
