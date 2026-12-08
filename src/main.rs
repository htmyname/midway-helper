// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod keys;
mod settings;
mod shop;
mod steam;
mod style;

use eframe::egui;

fn main() -> eframe::Result {
    let db = data::Db::load();
    let settings = settings::Settings::load();
    let shop_key = keys::dota_shop_key();
    // `--select item_dc_trident` opens with that item shown.
    let selected = std::env::args().skip_while(|a| a != "--select").nth(1);
    // `--hero hoodwink` sets the hero being played, until the app reads it from the game.
    let hero = std::env::args()
        .skip_while(|a| a != "--hero")
        .nth(1)
        .map(|h| if h.starts_with("npc_dota_hero_") { h } else { format!("npc_dota_hero_{h}") });

    let recipe = if settings.recipe_panel { shop::RECIPE_WIDTH } else { 0.0 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Midway Helper")
            .with_inner_size([shop::SHOP_WIDTH + recipe, 800.0])
            .with_min_inner_size([400.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Midway Helper",
        options,
        Box::new(move |cc| Ok(Box::new(shop::ShopApp::new(cc, db, settings, shop_key, selected, hero)))),
    )
}
