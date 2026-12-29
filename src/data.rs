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
    #[serde(default)]
    pub tip_en: Tip,
    #[serde(default)]
    pub tip_es: Tip,
}

/// What Dota's tooltip says about an item, from the game's own texts, with the item's
/// numbers already in place.
#[derive(Deserialize, Default)]
pub struct Tip {
    pub stats: Vec<Stat>,
    pub abilities: Vec<Ability>,
    pub notes: Vec<Vec<Span>>,
    pub lore: String,
}

/// A bonus line such as "+6 Strength".
#[derive(Deserialize)]
pub struct Stat {
    pub value: String,
    pub label: String,
}

/// One of the item's abilities ("Active: Sacrifice"); the text before the first title
/// has none. Cooldown and mana cost are empty when the ability has none.
#[derive(Deserialize)]
pub struct Ability {
    pub title: String,
    pub text: Vec<Span>,
    pub cooldown: String,
    pub mana: String,
}

/// A piece of tooltip text and how it is drawn: "" plain, "v" one of the item's values,
/// or a "#rrggbb" colour.
#[derive(Deserialize)]
pub struct Span(pub String, pub String);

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

impl Hero {
    /// Whether the hero can get this item. Only the event's own items depend on the hero:
    /// the Dota items in a hero's pool are not a limit, as every hero buys and builds any
    /// Dota item in the shop.
    pub fn can_get(&self, id: &str, item: &Item) -> bool {
        !(item.antique || item.event_item) || self.items.contains(id)
    }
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
        // Bex & Bogg and Dawnbreaker joined the mode on December 9 2026.
        assert_eq!(db.heroes.len(), 31);
        assert!(db.heroes["npc_dota_hero_bex"].items.contains("item_dc_apex"));
        // Not in Axe's pool, but the limited time offers sell it the Force Staff and the
        // Aether Lens, which it can then upgrade.
        let axe = &db.heroes["npc_dota_hero_axe"];
        assert!(axe.items.contains("item_dc_force_boots") && axe.items.contains("item_dc_telescope"));
        assert!(!db.heroes["npc_dota_hero_sniper"].items.contains("item_dc_force_boots"));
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

    #[test]
    fn the_games_antiques_are_marked_and_every_one_is_some_heros() {
        let db = Db::load();
        assert_eq!(db.items.values().filter(|i| i.antique).count(), 36);
        // Dota's own items that the event turns into antiques.
        for id in ["item_vampire_fangs", "item_broom_handle", "item_necronomicon", "item_necronomicon_3"] {
            assert!(db.items[id].antique, "{id}");
        }
        for (id, _) in db.items.iter().filter(|(_, i)| i.antique) {
            assert!(db.heroes.values().any(|h| h.items.contains(id)), "no hero gets {id}");
        }
    }

    #[test]
    fn tooltips_carry_the_games_texts_with_the_numbers_in_place() {
        let db = Db::load();
        let ring = &db.items["item_soul_ring"];
        let stats: Vec<_> = ring.tip_en.stats.iter().map(|s| format!("{} {}", s.value, s.label)).collect();
        assert_eq!(stats, ["+6 Strength", "+2 Armor"]);
        let active = &ring.tip_en.abilities[0];
        assert_eq!(active.title, "Active: Sacrifice");
        assert_eq!(active.cooldown, "30");
        assert!(active.text.iter().any(|s| s.0 == "170" && s.1 == "v"));
        assert!(ring.tip_es.stats.iter().any(|s| s.label == "de fuerza"));
        for (id, item) in &db.items {
            for tip in [&item.tip_en, &item.tip_es] {
                let texts = tip.abilities.iter().flat_map(|a| &a.text).chain(tip.notes.iter().flatten());
                for span in texts {
                    assert!(!span.0.contains('<') && !span.0.contains("%%"), "{id}: markup left in {:?}", span.0);
                    assert!(!span.0.contains("_damage%"), "{id}: value missing in {:?}", span.0);
                    assert!(span.1.is_empty() || span.1 == "v" || span.1.starts_with('#'), "{id}: style {:?}", span.1);
                }
            }
        }
    }

    #[test]
    fn every_hero_gets_every_dota_item_but_only_its_own_antiques() {
        let db = Db::load();
        let hoodwink = &db.heroes["npc_dota_hero_hoodwink"];
        let soul_ring = "item_soul_ring";
        assert!(!hoodwink.items.contains(soul_ring), "not in Hoodwink's pool");
        assert!(hoodwink.can_get(soul_ring, &db.items[soul_ring]));
        for hero in db.heroes.values() {
            for (id, item) in &db.items {
                if !item.antique && !item.event_item {
                    assert!(hero.can_get(id, item), "{} cannot get {id}", hero.name.name_en);
                }
            }
        }
        let antiques: Vec<_> = db.items.iter().filter(|(_, i)| i.antique && !i.unconfirmed()).collect();
        assert!(antiques.iter().any(|(id, item)| !hoodwink.can_get(id, item)), "some antiques are not Hoodwink's");
        assert!(antiques.iter().any(|(id, item)| hoodwink.can_get(id, item)));
    }
}
