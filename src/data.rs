//! Item and recipe data, built by tools/extract_data.py and embedded at compile time.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

static ITEMS_JSON: &str = include_str!("../data/items.json");
static BUILDS_JSON: &str = include_str!("../data/builds.json");

/// The id of the shop's Builds tab, which has no items of its own.
pub const BUILDS_TAB: &str = "builds";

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

/// The three builds of each hero, written by tools/build_builds.py: the best one and two
/// alternatives, each made around a different souvenir.
#[derive(Deserialize, Default)]
pub struct Builds {
    /// The day they were taken from midwaymadness.org, as YYYY-MM-DD.
    pub date: String,
    pub souvenirs: HashMap<String, Souvenir>,
    pub augments: HashMap<String, Augment>,
    /// Keyed by the game's hero name.
    pub heroes: HashMap<String, Vec<Build>>,
}

#[derive(Deserialize)]
pub struct Souvenir {
    #[serde(flatten)]
    pub name: Text,
    pub tip_en: Tip,
    pub tip_es: Tip,
}

/// An augment: what it improves of one ability or one souvenir.
#[derive(Deserialize)]
pub struct Augment {
    /// The ability's or the souvenir's name.
    #[serde(flatten)]
    pub name: Text,
    pub souvenir: bool,
    pub icon: String,
    pub values: Vec<AugmentValue>,
}

#[derive(Deserialize)]
pub struct AugmentValue {
    #[serde(flatten)]
    pub name: Text,
    /// "%" or nothing.
    pub unit: String,
    /// What it adds as a common, uncommon, rare and legendary augment; "0" when there is
    /// none of that rarity.
    pub tiers: Vec<String>,
}

#[derive(Deserialize)]
pub struct Build {
    pub souvenir: String,
    /// Of the winning runs with this hero, how many in a hundred had the souvenir; 0 is
    /// under five. Not known for every hero.
    pub percent: Option<u32>,
    /// The items to have in each of the three acts.
    pub acts: Vec<Vec<String>>,
    /// The six items to end with.
    pub items: Vec<String>,
    /// The most useful first.
    pub augments: Vec<AugmentPick>,
    /// Other items that suit the build.
    pub swaps: Vec<String>,
}

#[derive(Deserialize)]
pub struct AugmentPick {
    pub id: String,
    pub percent: u32,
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
    #[serde(skip)]
    pub builds: Builds,
}

impl Db {
    pub fn load() -> Self {
        let mut db: Self = serde_json::from_str(ITEMS_JSON).expect("embedded items.json is valid");
        db.builds = serde_json::from_str(BUILDS_JSON).expect("embedded builds.json is valid");
        // Without builds there is no tab.
        if !db.builds.heroes.is_empty() {
            db.shop.push(Tab {
                id: BUILDS_TAB.to_owned(),
                name: Text { name_en: "Builds".to_owned(), name_es: "Builds".to_owned() },
                categories: Vec::new(),
            });
        }
        db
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
    use super::{Db, ICONS};

    #[test]
    fn every_hero_has_three_complete_builds_around_different_souvenirs() {
        let db = Db::load();
        if db.builds.heroes.is_empty() {
            assert!(!db.shop.iter().any(|tab| tab.id == super::BUILDS_TAB));
            return;
        }
        let icon = |name: &str| ICONS.iter().any(|(icon, _)| *icon == name);
        for hero in db.heroes.keys() {
            let builds = db.builds.heroes.get(hero).unwrap_or_else(|| panic!("{hero} has no builds"));
            assert_eq!(builds.len(), 3, "{hero}");
            let souvenirs: std::collections::HashSet<_> = builds.iter().map(|b| &b.souvenir).collect();
            assert_eq!(souvenirs.len(), 3, "{hero}");
            for build in builds {
                assert!(db.builds.souvenirs.contains_key(&build.souvenir) && icon(&build.souvenir), "{}", build.souvenir);
                assert_eq!((build.acts.len(), build.items.len()), (3, 6), "{hero}");
                for id in build.acts.iter().flatten().chain(&build.items).chain(&build.swaps) {
                    let item = db.items.get(id).unwrap_or_else(|| panic!("{id} is not an item"));
                    assert!(!item.unreleased, "{id}");
                }
                assert!(!build.augments.is_empty(), "{hero}");
                for pick in &build.augments {
                    let augment = &db.builds.augments[&pick.id];
                    assert!(!augment.values.is_empty(), "{}", pick.id);
                    assert!(augment.values.iter().all(|v| v.tiers.len() == 4), "{}", pick.id);
                    assert!(icon(&augment.icon), "{}", augment.icon);
                }
            }
        }
    }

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
