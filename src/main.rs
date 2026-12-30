// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_icon;
mod data;
mod dota_status;
mod gsi;
mod instance;
mod keys;
mod overlay;
mod settings;
mod setup;
mod shop;
mod steam;
mod style;
mod tray;
mod updates;
mod window;

use eframe::egui::{self, Vec2};

fn main() -> eframe::Result {
    // The uninstaller runs this once the app is closed.
    if std::env::args().nth(1).as_deref() == Some("--remove-gsi-config") {
        let _ = gsi::remove_config();
        return Ok(());
    }
    let Some(_instance) = instance::single_instance().map_err(|err| eframe::Error::AppCreation(Box::new(err)))? else {
        return Ok(());
    };
    let db = data::Db::load();
    let settings = settings::Settings::load();
    let shop_key = keys::dota_shop_key();
    // `--select item_dc_trident` opens with that item shown.
    let selected = std::env::args().skip_while(|a| a != "--select").nth(1);
    // `--hero hoodwink` is a fallback when there is no live game.
    let hero = std::env::args()
        .skip_while(|a| a != "--hero")
        .nth(1)
        .map(|h| if h.starts_with("npc_dota_hero_") { h } else { format!("npc_dota_hero_{h}") })
        .filter(|id| db.heroes.contains_key(id));

    let inner_size = if hero.is_none() {
        shop::SETUP_SIZE
    } else {
        Vec2::new(shop::window_width(settings.recipe_panel), shop::SHOP_HEIGHT)
    };
    // Window sizes are given before the app's zoom applies, so scale them by it here.
    // Windows has not made the app DPI-aware yet, so the height is in the same scaled
    // units as these sizes: one pixel per point.
    let zoom = shop::zoom_for(settings.scale, window::startup_reference_height(), 1.0);
    let inner_size = Vec2::new(inner_size.x, inner_size.y.min(shop::max_height(window::startup_reference_height(), zoom)));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Midway Helper")
            .with_inner_size(inner_size * zoom)
            .with_min_inner_size(shop::MIN_SIZE * zoom)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_decorations(!settings.hide_title_bar),
        ..Default::default()
    };
    eframe::run_native(
        "Midway Helper",
        options,
        Box::new(move |cc| Ok(Box::new(shop::ShopApp::new(cc, db, settings, shop_key, selected, hero, zoom)))),
    )
}
