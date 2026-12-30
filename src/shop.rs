//! The shop window, drawn like Dota's in-game shop: the search box, the tabs, the item
//! icons by category and the recipe tree of the selected item. Beside it, a panel in the
//! style of Dota's item tooltip unfolds the whole recipe, down to the basic items; like
//! Dota's guide panel, a « button opens and closes it.

use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Id, Painter, PointerButton, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, TextureHandle, UiBuilder, Vec2, ViewportCommand,
    text::{LayoutJob, TextFormat},
};

use crate::{
    data::{Ability, Category, Db, Hero, ICONS, Item, Span, Tab, Text, Tip},
    gsi,
    keys::DisplayMode,
    settings::{Lang, Layout, Settings, Side},
    setup,
    updates::{Check, Updates, Version},
    window,
    style::{self, bold, regular, semibold, spaced},
};

/// The smallest window the shop fits in, in unscaled interface points.
pub const MIN_SIZE: Vec2 = Vec2::new(400.0, 520.0);
/// The scales offered in the settings, in percent of Dota's own shop icons; Ctrl + and
/// Ctrl - step through them.
const SCALES: [u32; 5] = [90, 100, 110, 125, 150];
/// Dota draws its shop icons 60 px wide on a 1600 px tall game, and scales them with the
/// game's height (measured on a 2560x1600 screenshot).
const DOTA_ICON_FRACTION: f32 = 60.0 / 1600.0;
/// Dota's shop runs from 54 px to 1293 px down a 1600 px tall game. The window is never
/// taller, so it does not cover the minimap, the hero's portrait or the stash.
const DOTA_SHOP_HEIGHT_FRACTION: f32 = (1293.0 - 54.0) / 1600.0;
/// The shop grid: margins, the gap between the two category columns, the gap between icons.
const GRID_MARGIN: f32 = 16.0;
const GRID_COLUMN_GAP: f32 = 22.0;
const GRID_GAP: f32 = 5.0;
const GSI_RETRY_DELAY: Duration = Duration::from_secs(2);
/// How often Dota's display mode is read again, while the overlay is on.
const DISPLAY_MODE_INTERVAL: Duration = Duration::from_secs(5);
/// A moved window is saved once it has stayed put this long.
const POSITION_SAVE_DELAY: Duration = Duration::from_secs(1);

fn clamp_scale(scale: u32) -> u32 {
    scale.clamp(SCALES[0], SCALES[SCALES.len() - 1])
}

/// The interface zoom at which the shop's icons are `scale` percent of the size Dota
/// draws its shop icons at, in a game `reference_px` tall, with `pixels_per_point` pixels
/// to the point before zooming. Without a height, `scale` percent of the plain size.
pub fn zoom_for(scale: u32, reference_px: Option<f32>, pixels_per_point: f32) -> f32 {
    let scale = clamp_scale(scale) as f32 / 100.0;
    let zoom = match reference_px.filter(|height| *height > 0.0) {
        Some(height) => {
            let icon_px = DOTA_ICON_FRACTION * height;
            scale * icon_px / (grid_cell(SHOP_WIDTH).1.x * pixels_per_point.max(0.5))
        }
        None => scale,
    };
    if zoom.is_finite() { zoom.clamp(0.4, 3.0) } else { 1.0 }
}

/// The tallest the window may be, in interface points at `zoom`: the height of Dota's
/// shop in a game `reference_px` tall.
pub fn max_height(reference_px: Option<f32>, pixels_per_point_at_zoom: f32) -> f32 {
    reference_px.map_or(f32::INFINITY, |height| {
        DOTA_SHOP_HEIGHT_FRACTION * height / pixels_per_point_at_zoom.max(0.1)
    })
}

/// The width of a category column and the size of an icon, in a shop `width` wide: two
/// columns of categories, four icons to a row, as in Dota.
fn grid_cell(width: f32) -> (f32, Vec2) {
    let col_w = ((width - 2.0 * GRID_MARGIN - GRID_COLUMN_GAP) / 2.0).floor();
    let cell_w = ((col_w - 3.0 * GRID_GAP) / 4.0).floor();
    (col_w, Vec2::new(cell_w, (cell_w * ICON_RATIO).round()))
}

/// The window's width in points: the shop, and the recipe panel beside it when open.
pub fn window_width(recipe_panel: bool) -> f32 {
    SHOP_WIDTH + if recipe_panel { RECIPE_WIDTH } else { 0.0 }
}

/// Widths of the shop and of the recipe panel beside it.
pub const SHOP_WIDTH: f32 = 440.0;
pub const SHOP_HEIGHT: f32 = 800.0;
pub const RECIPE_WIDTH: f32 = 340.0;
pub const SETUP_SIZE: Vec2 = Vec2::new(SHOP_WIDTH, MIN_SIZE.y);

/// Dota's item icons are 88 by 64.
const ICON_RATIO: f32 = 64.0 / 88.0;
const UV: Rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
/// Rows of the unfolded recipe in the recipe panel.
const ROW_H: f32 = 32.0;
const ROW_ICON: Vec2 = Vec2::new(40.0, 29.0);
const INDENT: f32 = 24.0;
/// Recipes never nest deeper than this; it only guards against a cycle in the data.
const MAX_DEPTH: usize = 8;
/// Width of an item's hover tooltip, near that of Dota's.
const TIP_WIDTH: f32 = 320.0;
/// The recipe panel's tree: widest slot per icon, largest icon width, space between
/// icons side by side, and the room for the lines between one level and the next.
const TREE_SLOT: f32 = 60.0;
const TREE_ICON: f32 = 50.0;
const TREE_GAP: f32 = 4.0;
const TREE_LEVEL_GAP: f32 = 22.0;

/// One icon of the recipe panel's tree, `center` measured in slots from the left.
struct TreeNode<'a> {
    kind: TreeKind<'a>,
    depth: usize,
    center: f32,
    parent: Option<usize>,
}

enum TreeKind<'a> {
    Item(&'a str),
    /// A recipe scroll and its price.
    Scroll(u32),
}
const SEARCH_ID: &str = "search";
/// Minimize and close, when Windows' title bar is hidden.
mod builds;

const WINDOW_BUTTON: Vec2 = Vec2::new(28.0, 34.0);

enum Action {
    Select(String),
    Back,
    Option(usize),
    /// One of the hero's three builds.
    Build(usize),
    /// The hero whose builds to show, instead of the one being played.
    BuildHero(String),
    BuildSource,
    Tab(String),
    Lang(Lang),
    Side(Side),
    Layout(Layout),
    ToggleRecipe,
    RecipeTree(bool),
    ShowUnreleased(bool),
    OnlyMyHero(bool),
    HideTitleBar(bool),
    LockPosition(bool),
    ToggleOverlay,
    Scale(u32),
    /// Back from browsing to the connection screen.
    ShowConnection,
    NotifyUpdates(bool),
    CheckUpdates,
    Update,
}

pub struct ShopApp {
    db: Db,
    icons: HashMap<&'static str, TextureHandle>,
    settings: Settings,
    search: String,
    selected: Option<String>,
    history: Vec<String>,
    /// Which way to build the selected item is shown, when it has several.
    option: usize,
    /// Which of the hero's builds is shown.
    build: usize,
    /// The hero picked in the Builds tab, and the hero being played when it was picked:
    /// playing another one goes back to showing that hero's.
    build_hero: Option<(String, Option<String>)>,
    shop_key: Option<String>,
    overlay_key: Option<crate::keys::ShopKey>,
    overlay: Option<crate::overlay::Overlay>,
    overlay_failed: bool,
    tray: Option<crate::tray::Tray>,
    manual_hero: Option<String>,
    gsi: io::Result<gsi::Listener>,
    gsi_port: u16,
    gsi_retry_at: Instant,
    gsi_config: io::Result<bool>,
    dota: crate::dota_status::Monitor,
    live: gsi::Snapshot,
    /// Whether Dota is in a match that is not the event, shared with the GSI listener and
    /// the overlay.
    outside_event: Arc<AtomicBool>,
    /// The shop is open without a hero: chosen on the connection screen, or kept after a
    /// match ends so the shop does not turn back into the connection screen.
    browsing: bool,
    /// Whether the connection screen was showing last frame, to resize on a change.
    setup_shown: bool,
    /// When the window last moved, until that position is saved.
    position_changed: Option<Instant>,
    /// Put the cursor in the search box on the next frame.
    focus_search: bool,
    first_frame: bool,
    /// After a zoom change, the window's size to keep in points, so it grows or shrinks
    /// with the interface. Sent on the next frame, once the new zoom is in effect.
    resize_to: Option<Vec2>,
    /// The game's height in pixels and the screen's pixels per point, from the last
    /// frame; they set the zoom and the tallest the window may be.
    reference_px: Option<f32>,
    native_ppp: f32,
    /// The height the shop needs to show every tab without scrolling, in points.
    content_height: f32,
    /// The last height asked of Windows, so a height it cannot give is not asked again.
    requested_height: Option<f32>,
    updates: Updates,
    /// Dota's display mode and when it was last read.
    display_mode: Option<DisplayMode>,
    display_read: Option<Instant>,
    /// Whether the window had the keyboard focus last frame.
    focused: bool,
}

impl ShopApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        db: Db,
        mut settings: Settings,
        shop_key: Option<String>,
        selected: Option<String>,
        hero: Option<String>,
        zoom: f32,
    ) -> Self {
        style::install(&cc.egui_ctx);
        settings.scale = clamp_scale(settings.scale);
        // main works the zoom out before the window exists; the first frame refines it.
        cc.egui_ctx.set_zoom_factor(zoom);
        // The app handles Ctrl + and Ctrl - itself, to keep the window in step and save it.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        if !db.shop.iter().any(|t| t.id == settings.tab) {
            settings.tab = Settings::default().tab;
        }
        let selected = selected.filter(|id| db.items.contains_key(id));
        let gsi_configured = gsi::configured_port();
        let gsi_port = gsi_configured.unwrap_or(gsi::PORT);
        let outside_event = Arc::new(AtomicBool::new(false));
        Self {
            icons: load_icons(&cc.egui_ctx),
            db,
            settings,
            search: String::new(),
            selected,
            history: Vec::new(),
            option: 0,
            build: 0,
            build_hero: None,
            overlay_key: shop_key.as_deref().and_then(crate::keys::ShopKey::parse),
            shop_key,
            overlay: None,
            overlay_failed: false,
            tray: None,
            manual_hero: hero.clone(),
            gsi: gsi::Listener::start(&cc.egui_ctx, gsi_port, Arc::clone(&outside_event)),
            gsi_port,
            gsi_retry_at: Instant::now() + GSI_RETRY_DELAY,
            gsi_config: Ok(gsi_configured.is_some()),
            dota: crate::dota_status::Monitor::start(&cc.egui_ctx),
            live: gsi::Snapshot::default(),
            outside_event,
            browsing: false,
            // main sizes the first window for the connection screen unless --hero is given.
            setup_shown: hero.is_none(),
            position_changed: None,
            focus_search: true,
            first_frame: true,
            resize_to: None,
            reference_px: None,
            native_ppp: 1.0,
            content_height: SHOP_HEIGHT,
            requested_height: None,
            updates: Updates::new(),
            display_mode: None,
            display_read: None,
            focused: false,
        }
    }

    fn t<'a>(&self, es: &'a str, en: &'a str) -> &'a str {
        match self.settings.lang {
            Lang::Es => es,
            Lang::En => en,
        }
    }

    fn tr<'a>(&self, text: &'a Text) -> &'a str {
        self.t(&text.name_es, &text.name_en)
    }

    /// An interface string taken from the game, such as "search" or "recipe".
    fn ui_text<'a>(&'a self, key: &'a str) -> &'a str {
        self.db.ui.get(key).map_or(key, |t| self.tr(t))
    }

    fn name<'a>(&'a self, id: &'a str) -> &'a str {
        self.db.items.get(id).map_or(id, |item| self.t(&item.name_es, &item.name_en))
    }

    fn matches(&self, id: &str, query: &str) -> bool {
        let item = &self.db.items[id];
        fold(&item.name_es).contains(query) || fold(&item.name_en).contains(query)
    }

    /// The event's unconfirmed items are left out unless the player asked to see them,
    /// and so are the event's items the hero being played cannot get, when the player
    /// asked for that. Dota's own items always show: every hero can buy and build them,
    /// whatever the hero's pool in the game files lists.
    fn visible(&self, id: &str) -> bool {
        let Some(item) = self.db.items.get(id) else { return false };
        (self.settings.show_unreleased || !item.unconfirmed())
            && (!self.settings.only_my_hero || self.my_hero().is_none_or(|h| h.can_get(id, item)))
    }

    fn my_hero(&self) -> Option<&Hero> {
        self.db.heroes.get(self.my_hero_id()?)
    }

    fn my_hero_id(&self) -> Option<&str> {
        self.event_game().map(|game| game.hero.as_str()).or(self.manual_hero.as_deref())
    }

    /// The match Dota reports, if it is the event's: the helper does nothing in turbo,
    /// normal, ranked or custom games.
    fn event_game(&self) -> Option<&gsi::LiveGame> {
        self.live.game.as_deref().filter(|game| game.event)
    }

    /// Dota reports a match that is not the event's.
    fn outside_event(&self) -> bool {
        self.live.game.as_ref().is_some_and(|game| !game.event)
    }

    fn start_gsi(&self, ctx: &egui::Context, port: u16) -> io::Result<gsi::Listener> {
        gsi::Listener::start(ctx, port, Arc::clone(&self.outside_event))
    }

    fn visible_items<'a>(&self, ids: &'a [String]) -> Vec<&'a String> {
        ids.iter().filter(|id| self.visible(id)).collect()
    }

    fn shop_visible(&self, id: &str) -> bool {
        shop_lists(id) && self.visible(id)
    }

    /// The categories of a tab with the items to show, leaving out the ones left empty.
    fn categories<'a>(&self, tab: &'a Tab) -> Vec<(&'a Category, Vec<&'a String>)> {
        tab.categories
            .iter()
            .map(|c| (c, c.items.iter().filter(|id| self.shop_visible(id)).collect::<Vec<_>>()))
            .filter(|(_, ids)| !ids.is_empty())
            .collect()
    }

    fn sorted_by_cost<'a>(&self, ids: &'a [String]) -> Vec<&'a String> {
        let mut sorted = self.visible_items(ids);
        sorted.sort_by_key(|u| self.db.items[*u].cost);
        sorted
    }

    fn apply(&mut self, ctx: &egui::Context, frame: &eframe::Frame, action: Action) {
        match action {
            Action::Select(id) => {
                if self.selected.as_deref() == Some(id.as_str()) {
                    return;
                }
                if let Some(current) = self.selected.take() {
                    self.history.push(current);
                }
                self.selected = Some(id);
                self.option = 0;
                return;
            }
            Action::Back => {
                if let Some(previous) = self.history.pop() {
                    self.selected = Some(previous);
                    self.option = 0;
                }
                return;
            }
            Action::Option(i) => {
                self.option = i;
                return;
            }
            Action::Tab(id) => {
                self.search.clear();
                self.settings.tab = id;
            }
            Action::Lang(lang) => {
                self.settings.lang = lang;
                if let Some(tray) = &self.tray {
                    tray.set_language(lang);
                }
            }
            Action::Side(side) => {
                self.settings.shop_side = side;
                let overlay_positioned = self.overlay.as_ref().is_some_and(|overlay| overlay.set_side(side));
                if self.settings.lock_position && !overlay_positioned {
                    // Stay on the monitor the window is on, which may not be Dota's.
                    window::dock(frame, side, false);
                }
            }
            Action::Layout(layout) => self.settings.layout = layout,
            Action::RecipeTree(tree) => self.settings.recipe_tree = tree,
            Action::ShowUnreleased(show) => self.settings.show_unreleased = show,
            Action::OnlyMyHero(only) => self.settings.only_my_hero = only,
            Action::Scale(scale) => {
                self.settings.scale = clamp_scale(scale);
                self.set_zoom(ctx, frame, zoom_for(self.settings.scale, self.reference_px, self.native_ppp));
            }
            Action::HideTitleBar(hide) => {
                self.settings.hide_title_bar = hide;
                ctx.send_viewport_cmd(ViewportCommand::Decorations(!hide));
            }
            Action::LockPosition(locked) => {
                self.settings.lock_position = locked;
                window::set_position_lock(frame, locked);
            }
            Action::ToggleOverlay => {
                self.settings.overlay_mode = !self.settings.overlay_mode;
                self.overlay_failed = false;
                if self.settings.overlay_mode {
                    self.start_overlay(ctx, frame);
                } else if let Some(overlay) = self.overlay.take() {
                    overlay.stop();
                    ctx.send_viewport_cmd(ViewportCommand::Decorations(!self.settings.hide_title_bar));
                }
            }
            Action::ToggleRecipe => {
                self.settings.recipe_panel = !self.settings.recipe_panel;
                self.resize_for_recipe(ctx, frame);
            }
            Action::Build(i) => {
                self.build = i;
                return;
            }
            Action::BuildHero(id) => {
                self.build = 0;
                self.build_hero = Some((id, self.my_hero_id().map(str::to_owned)));
                return;
            }
            Action::BuildSource => {
                crate::updates::open_in_browser(crate::updates::BUILDS_SOURCE);
                return;
            }
            Action::ShowConnection => {
                self.browsing = false;
                return;
            }
            Action::NotifyUpdates(on) => {
                self.settings.notify_updates = on;
                if on {
                    self.updates.check(ctx);
                }
            }
            Action::CheckUpdates => {
                self.updates.check(ctx);
                return;
            }
            Action::Update => {
                self.updates.install(ctx, self.settings.lang);
                return;
            }
        }
        self.settings.save();
    }

    /// Grows or shrinks the window by the recipe panel's width, keeping the shop where it
    /// is on screen, as Dota's shop stays put when its guide panel opens.
    fn resize_for_recipe(&self, ctx: &egui::Context, frame: &eframe::Frame) {
        let full = ctx.input(|i| {
            let v = i.viewport();
            v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false)
        });
        if full {
            return;
        }
        let width = window_width(self.settings.recipe_panel);
        let width_px = (width * ctx.pixels_per_point()).round() as i32;
        window::resize_client(frame, Some(width_px), None, self.settings.shop_side);
    }

    /// Changes the zoom and keeps the window's size in points, so it grows or shrinks
    /// with the interface.
    fn set_zoom(&mut self, ctx: &egui::Context, frame: &eframe::Frame, zoom: f32) {
        let full = ctx.input(|i| {
            let v = i.viewport();
            v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false)
        });
        // The size in points at the current zoom, from the window itself: egui's viewport
        // info can still be in the units of an earlier zoom.
        let size = window::client_size(frame)
            .map(|(width, height)| Vec2::new(width as f32, height as f32) / ctx.pixels_per_point());
        ctx.set_zoom_factor(zoom);
        self.requested_height = None;
        if !full {
            self.resize_to = size;
        }
    }

    /// The tallest the window may be, in points at the current zoom.
    fn height_limit(&self, ctx: &egui::Context) -> f32 {
        max_height(self.reference_px, ctx.pixels_per_point())
    }

    /// The shop's height: enough to show every tab without scrolling, but no taller than
    /// Dota's own shop.
    fn shop_height(&self, ctx: &egui::Context) -> f32 {
        self.content_height.min(self.height_limit(ctx)).max(MIN_SIZE.y)
    }

    fn needs_setup(&self) -> bool {
        self.event_game().is_none() && self.manual_hero.is_none() && !self.browsing
    }

    fn connection(&self) -> setup::Connection<'_> {
        setup::Connection {
            listener_error: self.gsi.as_ref().err(),
            port: self.gsi_port,
            configuration: &self.gsi_config,
            connected: self.live.connected,
            outside_event: self.outside_event(),
            dota: self.dota.status(),
            fullscreen: self.overlay_blocked(),
            update: self.update_notice(),
            checks_updates: self.settings.notify_updates,
        }
    }

    /// The overlay is on, but Dota's exclusive fullscreen keeps it from showing.
    fn overlay_blocked(&self) -> bool {
        self.settings.overlay_mode && self.overlay_key.is_some() && self.display_mode == Some(DisplayMode::Fullscreen)
    }

    /// What to say about a newer version, and the link to go with it ("" for none).
    fn update_notice(&self) -> Option<(String, &'static str)> {
        let es = self.settings.lang == Lang::Es;
        Some(match self.updates.state() {
            Check::Available(version) if es => (format!("Hay una versión nueva: {version}"), "Actualizar"),
            Check::Available(version) => (format!("A new version is out: {version}"), "Update"),
            Check::Downloading(version, percent) if es => (format!("Descargando la {version}… {percent} %"), ""),
            Check::Downloading(version, percent) => (format!("Downloading {version}… {percent}%"), ""),
            Check::Installing(version) if es => (format!("Instalando la {version}…"), ""),
            Check::Installing(version) => (format!("Installing {version}…"), ""),
            Check::UpdateFailed(version) if es => (format!("No se pudo instalar la {version}"), "Ver en GitHub"),
            Check::UpdateFailed(version) => (format!("Could not install {version}"), "See it on GitHub"),
            Check::NotYet | Check::Checking | Check::UpToDate | Check::Failed => return None,
        })
    }

    /// A line under the items: a warning or notice on the left, and a link on the right.
    fn notice_line(&self, ui: &egui::Ui, rect: Rect, margin: f32, text: &str, color: Color32, link: &str, id: &str) -> bool {
        let painter = ui.painter();
        let c = Pos2::new(rect.min.x + margin + 5.0, rect.center().y);
        painter.circle_filled(c, 4.5, color);
        let link_galley = painter.layout_no_wrap(link.to_owned(), semibold(15.0), style::GOLD);
        let link_rect = Align2::RIGHT_CENTER.anchor_size(Pos2::new(rect.max.x - margin, c.y), link_galley.size());
        let room = if link.is_empty() { rect.max.x - margin } else { link_rect.min.x - 8.0 } - (c.x + 14.0);
        let text_galley = painter.layout(text.to_owned(), regular(14.0), style::TEXT_DIM, room);
        painter.galley(Pos2::new(c.x + 14.0, c.y - text_galley.size().y / 2.0), text_galley, style::TEXT_DIM);
        if link.is_empty() {
            return false;
        }
        let response = ui
            .interact(link_rect.expand(4.0), Id::unique(("notice-link", id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let link_color = if response.hovered() { style::BORDER_SELECTED } else { style::GOLD };
        painter.galley(link_rect.min, link_galley, link_color);
        if response.hovered() {
            painter.hline(link_rect.x_range(), link_rect.max.y, Stroke::new(1.0, link_color));
        }
        response.clicked()
    }

    /// The gear button and its menu. Returns the chosen setting, if any.
    fn gear_button(&self, ui: &egui::Ui, rect: Rect) -> Option<Action> {
        let response = self.square_button(ui, rect, "settings", false);
        let tint = if response.hovered() { style::TAB_TEXT_ACTIVE } else { style::TAB_TEXT };
        self.paint_texture(ui.painter(), Rect::from_center_size(rect.center(), Vec2::splat(22.0)), "_gear", tint);
        let response = response.on_hover_text(self.t("Ajustes", "Settings"));
        self.settings_menu(&response)
    }

    fn resize_window(&self, ctx: &egui::Context, frame: &eframe::Frame, size: Vec2) {
        let pixels = size * ctx.pixels_per_point();
        window::resize_client(frame, Some(pixels.x.round() as i32), Some(pixels.y.round() as i32),
            self.settings.shop_side);
    }

    fn start_overlay(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let Some(key) = self.overlay_key else { return };
        match crate::overlay::Overlay::start(frame, key, self.settings.shop_side, Arc::clone(&self.outside_event)) {
            Ok(overlay) => {
                self.overlay = Some(overlay);
                ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
            }
            Err(_) => self.overlay_failed = true,
        }
    }

    fn can_drag_window(&self) -> bool {
        !self.settings.lock_position && (self.settings.hide_title_bar || self.overlay.is_some())
    }

    /// Keeps the window's place in the settings whenever it shows as a normal window,
    /// wherever the player moved it, and saves it once it stays put.
    fn track_position(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        // Before the first frame places the window, it is still at Windows' default spot;
        // over Dota, the overlay decides where it is.
        let engaged = self.overlay.as_ref().is_some_and(crate::overlay::Overlay::engaged);
        if !self.first_frame
            && !engaged
            && let Some(position) = window::position(frame)
            && self.settings.window != Some(position)
        {
            self.settings.window = Some(position);
            self.position_changed = Some(Instant::now());
        }
        if let Some(changed) = self.position_changed {
            let wait = POSITION_SAVE_DELAY.saturating_sub(changed.elapsed());
            if wait.is_zero() {
                self.settings.save();
                self.position_changed = None;
            } else {
                ctx.request_repaint_after(wait);
            }
        }
    }

    /// Gives the window the shop's height: every tab without scrolling, up to the height of
    /// Dota's shop. Asked once per height, as Windows may keep a window inside its screen.
    fn fit_height(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let full = ctx.input(|i| {
            let v = i.viewport();
            v.maximized.unwrap_or(false) || v.fullscreen.unwrap_or(false)
        });
        // Measured on the window itself, and only the height changes: on the first frames
        // egui's viewport info is still in the units of the zoom before the app set its own.
        let Some((_, height_px)) = window::client_size(frame) else { return };
        let wanted = self.shop_height(ctx);
        let wanted_px = (wanted * ctx.pixels_per_point()).round() as i32;
        if full
            || self.resize_to.is_some()
            || (height_px - wanted_px).abs() <= 1
            || self.requested_height.is_some_and(|asked| (asked - wanted).abs() <= 1.0)
        {
            return;
        }
        self.requested_height = Some(wanted);
        window::resize_client(frame, None, Some(wanted_px), self.settings.shop_side);
    }

    fn drag_window(&self, ui: &egui::Ui, response: &Response) {
        if let Some(overlay) = &self.overlay {
            let movement = response.drag_motion() * ui.ctx().pixels_per_point();
            let (dx, dy) = (movement.x.round() as i32, movement.y.round() as i32);
            if dx != 0 || dy != 0 {
                overlay.move_by(dx, dy);
            }
        } else if response.drag_started_by(PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }

    // ---- drawing pieces ----------------------------------------------------------------

    fn paint_texture(&self, painter: &Painter, rect: Rect, name: &str, tint: Color32) {
        if let Some(texture) = self.icons.get(name) {
            painter.image(texture.id(), rect, UV, tint);
        }
    }

    fn paint_icon(&self, painter: &Painter, rect: Rect, id: &str) {
        if self.icons.contains_key(id) {
            self.paint_texture(painter, rect, id, Color32::WHITE);
            return;
        }
        // Items not out yet have no icon in the game files: an empty slot with the
        // item's name written in it.
        self.paint_texture(painter, rect, "_empty", Color32::WHITE);
        // The largest size at which the name fits the slot without splitting a word.
        let name = if let Some(item) = self.db.items.get(id) {
            self.t(&item.name_es, &item.name_en).to_owned()
        } else {
            id.strip_prefix("item_").unwrap_or(id).replace('_', " ")
        };
        let width = rect.width() - 2.0;
        let fits = |size: f32| {
            let words_fit = name
                .split_whitespace()
                .all(|word| painter.layout_no_wrap(word.to_owned(), regular(size), style::TEXT).size().x < width);
            words_fit && painter.layout(name.to_owned(), regular(size), style::TEXT, width).size().y <= rect.height()
        };
        let size = [13.0, 12.0, 11.0, 10.0, 9.0, 8.0, 7.0].into_iter().find(|&s| fits(s)).unwrap_or(7.0);
        let galley = painter.layout(name.to_owned(), regular(size), style::TEXT, width);
        painter.galley(rect.center() - galley.size() / 2.0, galley, style::TEXT);
    }

    fn border(&self, id: &str) -> Color32 {
        let upgrade = self.db.items.get(id).is_some_and(|i| !i.recipes.is_empty());
        if upgrade { style::BORDER_UPGRADE } else { style::BORDER_BASIC }
    }

    /// The gold coins and a price, anchored at `pos`. Returns the rect it took.
    fn price_tag(&self, painter: &Painter, pos: Pos2, align: Align2, cost: u32, font: FontId) -> Rect {
        let height = font.size;
        let galley = painter.layout_no_wrap(price(cost), font, style::GOLD);
        let coin = self.icons.get("_gold").map(|t| {
            let size = t.resolution_vec2();
            (t.id(), Vec2::new(height * size.x / size.y, height))
        });
        let coin_w = coin.map_or(0.0, |(_, size)| size.x + 4.0);
        let rect = align.anchor_size(pos, Vec2::new(coin_w + galley.size().x, galley.size().y.max(height)));
        if let Some((texture, size)) = coin {
            let coin_rect = Rect::from_min_size(Pos2::new(rect.min.x, rect.center().y - height / 2.0), size);
            painter.image(texture, coin_rect, UV, Color32::WHITE);
        }
        let text_pos = Pos2::new(rect.min.x + coin_w, rect.center().y - galley.size().y / 2.0);
        painter.galley(text_pos, galley, style::GOLD);
        rect
    }

    /// An item icon in a slot, like those of Dota's shop. Returns true when clicked.
    fn tile(&self, ui: &egui::Ui, rect: Rect, id: &str, salt: impl egui::AsIdSalt) -> bool {
        let response = ui.interact(rect, Id::unique(("tile", salt)), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, self.name(id)));
        let painter = ui.painter();
        self.paint_icon(painter, rect, id);
        let (width, color) = if self.selected.as_deref() == Some(id) {
            (2.0, style::BORDER_SELECTED)
        } else if response.hovered() {
            (1.5, style::BORDER_HOVER)
        } else {
            (1.0, self.border(id))
        };
        painter.rect_stroke(rect, 2.0, Stroke::new(width, color), StrokeKind::Inside);
        response.on_hover_ui(|ui| self.hover_card(ui, id)).clicked()
    }

    /// Like Dota's item tooltip: name and price, the stat bonuses, each ability with its
    /// cooldown and mana cost, the notes and the lore.
    fn hover_card(&self, ui: &mut egui::Ui, id: &str) {
        ui.set_width(TIP_WIDTH);
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(RichText::new(self.name(id)).font(bold(17.0)).color(Color32::WHITE));
        let Some(item) = self.db.items.get(id) else { return };
        ui.horizontal(|ui| {
            if let Some(coin) = self.icons.get("_gold") {
                let size = coin.resolution_vec2();
                let sized = egui::load::SizedTexture::new(coin.id(), Vec2::new(15.0 * size.x / size.y, 15.0));
                ui.add(egui::Image::new(sized));
            }
            ui.label(RichText::new(price(item.cost)).font(semibold(15.0)).color(style::GOLD));
            if item.antique {
                ui.add_space(8.0);
                let antique = self.ui_text("antique").to_uppercase();
                ui.label(RichText::new(antique).font(semibold(13.0)).color(style::ANTIQUE));
            }
        });
        if item.recipes.len() > 1 {
            let ways = format!("{} {}", item.recipes.len(), self.t("formas de armarlo", "ways to build it"));
            ui.label(RichText::new(ways).color(style::TEXT_DIM));
        }
        if item.unreleased {
            ui.label(RichText::new(self.unreleased_text()).font(semibold(13.0)).color(style::TEXT_DIM));
        }

        let tip = self.tip(item);
        if !tip_is_empty(tip) {
            ui.add_space(6.0);
            tip_body(ui, tip);
        }
        if !tip.lore.is_empty() {
            ui.add_space(8.0);
            tip_lore(ui, &tip.lore);
        }
    }

    fn tip<'a>(&self, item: &'a Item) -> &'a Tip {
        if self.settings.lang == Lang::Es { &item.tip_es } else { &item.tip_en }
    }

    fn unreleased_text(&self) -> String {
        self.t("Aún no disponible", "Not out yet").to_uppercase()
    }

    fn square_button(&self, ui: &egui::Ui, rect: Rect, salt: &str, active: bool) -> Response {
        let response = ui.interact(rect, Id::unique(("button", salt)), Sense::click());
        let fill = if active {
            Color32::from_rgb(64, 69, 76)
        } else if response.hovered() {
            style::BUTTON_HOVER
        } else {
            style::BUTTON
        };
        ui.painter().rect(rect, 3.0, fill, Stroke::new(1.0, Color32::from_rgb(58, 61, 65)), StrokeKind::Inside);
        response
    }

    // ---- the shop ----------------------------------------------------------------------

    fn shop(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let full = ui.max_rect();
        // Claim the whole panel, or egui shrinks it to what the widgets use.
        ui.expand_to_include_rect(full);
        let painter = ui.painter().clone();
        painter.rect_filled(full, 0.0, style::SHOP_BG);
        let mut action = None;

        // In the grid layout, two columns of categories with four icons to a row, as in
        // Dota. The icons grow with the panel.
        let (margin, col_gap, gap) = (GRID_MARGIN, GRID_COLUMN_GAP, GRID_GAP);
        let (col_w, cell) = grid_cell(full.width());

        let (top_h, tabs_h, grid_pad, hint_h, tree_h) = (56.0, 36.0, 12.0, 34.0, 3.0 * cell.y + 70.0);
        let top = Rect::from_min_size(full.min, Vec2::new(full.width(), top_h));
        let tabs = Rect::from_min_size(Pos2::new(full.min.x, top.max.y), Vec2::new(full.width(), tabs_h));
        let tree = Rect::from_min_max(Pos2::new(full.min.x, full.max.y - tree_h), full.max);
        let hint = Rect::from_min_max(Pos2::new(full.min.x, tree.min.y - hint_h), Pos2::new(full.max.x, tree.min.y));
        // Tall enough for the fullest tab, so no tab needs to scroll.
        let items_h = self
            .db
            .shop
            .iter()
            .map(|tab| self.tab_height(&painter, tab, cell, full.width() - 2.0 * margin))
            .fold(0.0, f32::max);
        self.content_height = top_h + tabs_h + grid_pad + items_h + hint_h + tree_h;
        let body = Rect::from_min_max(Pos2::new(full.min.x, tabs.max.y), hint.max);
        style::gradient(&painter, body, style::BODY_TOP, style::BODY_BOTTOM);

        if self.can_drag_window() {
            // Without Windows' title bar, the empty parts of the top row and the tab strip
            // move the window. The buttons on them are added later and take their clicks.
            let response = ui.interact(top.union(tabs), Id::unique("window_drag"), Sense::click_and_drag());
            self.drag_window(ui, &response);
        }
        action = self.top_row(ui, top).or(action);
        action = self.tabs(ui, tabs).or(action);

        let grid = Rect::from_min_max(
            Pos2::new(body.min.x + margin, body.min.y + 12.0),
            Pos2::new(body.max.x - margin, hint.min.y),
        );
        let searching = !self.search.trim().is_empty();
        ui.scope_builder(UiBuilder::new().max_rect(grid), |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("grid", searching, &self.settings.tab))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    action = self.items(ui, cell, col_w, col_gap, gap).or(action.take());
                });
        });
        action = self.status_line(ui, hint, margin).or(action);
        action = self.tree(ui, tree, cell).or(action);

        if self.settings.recipe_panel {
            // A thin edge between the shop and the recipe panel.
            let edge_x = match self.settings.shop_side {
                Side::Right => full.min.x + 0.5,
                Side::Left => full.max.x - 0.5,
            };
            painter.vline(edge_x, full.y_range(), Stroke::new(1.0, Color32::from_rgb(42, 45, 49)));
        }
        action
    }

    /// The « button, the search box, the layout buttons and the settings.
    fn top_row(&mut self, ui: &mut egui::Ui, rect: Rect) -> Option<Action> {
        let painter = ui.painter().clone();
        let mut action = None;
        let y = rect.center().y;
        let size = 34.0;

        // Like Dota's, the « button sits on the edge that faces the recipe panel.
        let shop_right = self.settings.shop_side == Side::Right;
        let toggle_size = Vec2::new(24.0, size);
        // Without Windows' title bar, minimize and close sit on the shop's outer edge.
        let controls_w = if self.overlay.is_some() {
            WINDOW_BUTTON.x
        } else if self.settings.hide_title_bar {
            2.0 * WINDOW_BUTTON.x + 2.0
        } else {
            0.0
        };
        let (toggle, left, right, controls_x) = if shop_right {
            let r = Rect::from_min_size(Pos2::new(rect.min.x + 8.0, y - size / 2.0), toggle_size);
            let controls_x = rect.max.x - 4.0 - controls_w;
            let right = if controls_w > 0.0 { controls_x - 10.0 } else { rect.max.x - 16.0 };
            (r, r.max.x + 8.0, right, controls_x)
        } else {
            let r = Rect::from_min_size(Pos2::new(rect.max.x - 8.0 - toggle_size.x, y - size / 2.0), toggle_size);
            let controls_x = rect.min.x + 4.0;
            let left = if controls_w > 0.0 { controls_x + controls_w + 10.0 } else { rect.min.x + 16.0 };
            (r, left, r.min.x - 10.0, controls_x)
        };
        if controls_w > 0.0 {
            self.window_buttons(ui, &painter, Pos2::new(controls_x, y - WINDOW_BUTTON.y / 2.0));
        }
        let gear = Rect::from_center_size(Pos2::new(right - size / 2.0, y), Vec2::splat(size));
        let layout_button = gear.translate(Vec2::new(-(size + 10.0), 0.0));
        let field = Rect::from_min_max(Pos2::new(left, y - 18.0), Pos2::new(layout_button.min.x - 10.0, y + 18.0));

        self.search_field(ui, &painter, field);

        let open = self.settings.recipe_panel;
        let response = self.square_button(ui, toggle, "recipe_toggle", false);
        // The arrows point where the panel goes: out when it is closed, back when open.
        let points_left = shop_right != open;
        let color = if response.hovered() { style::TAB_TEXT_ACTIVE } else { style::TAB_TEXT };
        double_chevron(&painter, toggle.center(), points_left, color);
        let tip = if open {
            self.t("Esconder el panel de receta", "Hide the recipe panel")
        } else {
            self.t("Mostrar el panel de receta", "Show the recipe panel")
        };
        if response.on_hover_text(tip).clicked() {
            action = Some(Action::ToggleRecipe);
        }

        let (next, tip) = match self.settings.layout {
            Layout::Grid => (Layout::Columns, self.t("Cambiar a columnas", "Switch to columns")),
            Layout::Columns => (Layout::Grid, self.t("Cambiar a cuadrícula", "Switch to grid")),
        };
        let response = self.square_button(ui, layout_button, "toggle-layout", false);
        let tint = if response.hovered() { style::TAB_TEXT_ACTIVE } else { style::TEXT_DIM };
        layout_icon(&painter, layout_button.center(), next, tint);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        if response.on_hover_text(tip).clicked() {
            action = Some(Action::Layout(next));
        }

        self.gear_button(ui, gear).or(action)
    }

    /// Minimize and close, for when Windows' title bar is hidden.
    fn window_buttons(&self, ui: &egui::Ui, painter: &Painter, at: Pos2) {
        let mut button = Rect::from_min_size(at, WINDOW_BUTTON);
        for closing in [false, true] {
            if !closing && self.overlay.is_some() {
                continue;
            }
            let r = button;
            button = button.translate(Vec2::new(WINDOW_BUTTON.x + 2.0, 0.0));
            let response = ui.interact(r, Id::unique(("window", closing)), Sense::click());
            if response.hovered() {
                let fill = if closing { Color32::from_rgb(196, 43, 28) } else { style::BUTTON_HOVER };
                painter.rect_filled(r, 3.0, fill);
            }
            let color = if response.hovered() { Color32::WHITE } else { style::TAB_TEXT };
            let (c, stroke) = (r.center(), Stroke::new(1.5, color));
            if closing {
                painter.line_segment([c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)], stroke);
                painter.line_segment([c + Vec2::new(5.0, -5.0), c + Vec2::new(-5.0, 5.0)], stroke);
            } else {
                painter.hline(c.x - 5.0..=c.x + 5.0, c.y, stroke);
            }
            let tip = if closing {
                self.t("Cerrar a la bandeja", "Close to tray")
            } else {
                self.t("Minimizar", "Minimize")
            };
            if response.on_hover_text(tip).clicked() {
                let command = if closing { ViewportCommand::Close } else { ViewportCommand::Minimized(true) };
                ui.ctx().send_viewport_cmd(command);
            }
        }
    }

    fn search_field(&mut self, ui: &mut egui::Ui, painter: &Painter, field: Rect) {
        let y = field.center().y;
        painter.rect(field, 3.0, style::SEARCH_BG, Stroke::new(1.0, Color32::from_rgb(46, 48, 51)), StrokeKind::Inside);
        let glass = Rect::from_center_size(Pos2::new(field.min.x + 19.0, y), Vec2::splat(20.0));
        self.paint_texture(painter, glass, "_search", style::TEXT_DIM);
        let clear = Rect::from_center_size(Pos2::new(field.max.x - 16.0, y), Vec2::splat(20.0));
        let edit_rect = Rect::from_min_max(Pos2::new(glass.max.x + 8.0, field.min.y), Pos2::new(clear.min.x - 4.0, field.max.y));
        let hint = RichText::new(self.ui_text("search")).font(regular(18.0)).color(style::HINT);
        let id = Id::unique(SEARCH_ID);
        let edit = egui::TextEdit::singleline(&mut self.search)
            .id(id)
            .frame(Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .font(regular(18.0))
            .text_color(style::TEXT)
            .hint_text(hint);
        ui.put(edit_rect, edit);
        if self.focus_search {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus_search = false;
        }
        if !self.search.is_empty() {
            let response = ui.interact(clear, id.with("clear"), Sense::click());
            let color = if response.hovered() { style::TEXT } else { style::TEXT_DIM };
            let (c, k) = (clear.center(), 5.0);
            painter.line_segment([c + Vec2::new(-k, -k), c + Vec2::new(k, k)], Stroke::new(1.6, color));
            painter.line_segment([c + Vec2::new(-k, k), c + Vec2::new(k, -k)], Stroke::new(1.6, color));
            if response.clicked() {
                self.search.clear();
            }
        }
    }

    /// The menu under the gear: which items to show, language and the shop's side.
    fn settings_menu(&self, gear: &Response) -> Option<Action> {
        let mut action = None;
        egui::Popup::from_toggle_button_response(gear)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .align(egui::RectAlign::BOTTOM_END)
            .gap(4.0)
            .show(|ui| {
                ui.set_max_width(300.0);
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                let heading = |ui: &mut egui::Ui, text: &str| {
                    ui.label(RichText::new(text.to_uppercase()).font(semibold(13.0)).color(style::HEADER));
                };

                heading(ui, self.t("Antigüedades", "Antiques"));
                let filter_tip = self.t(
                    "Filtra las antigüedades del evento según tu héroe. Los objetos de Dota se muestran siempre.",
                    "Filters the event's antiques by your hero. Dota's own items always show.",
                );
                ui.horizontal(|ui| {
                    let mine = match self.my_hero() {
                        Some(hero) => format!("{} ({})", self.t("Solo de mi héroe", "My hero's only"), self.tr(&hero.name)),
                        None => self.t("Solo de mi héroe", "My hero's only").to_owned(),
                    };
                    for (only, name) in [(false, self.t("Todas", "All").to_owned()), (true, mine)] {
                        let text = RichText::new(name).font(regular(15.0));
                        if ui.selectable_label(self.settings.only_my_hero == only, text).on_hover_text(filter_tip).clicked() {
                            action = Some(Action::OnlyMyHero(only));
                        }
                    }
                });
                let mut show = self.settings.show_unreleased;
                let label = self.t("Mostrar objetos del evento sin confirmar", "Show unconfirmed event items");
                let tip = self.t(
                    "Objetos que están en los archivos del evento pero que no se han visto en las partidas: objetos de héroe, versiones del evento de objetos de Dota y otros.",
                    "Items in the event's files that have not been seen in matches: hero items, event versions of Dota items and others.",
                );
                if ui.checkbox(&mut show, RichText::new(label).font(regular(15.0))).on_hover_text(tip).changed() {
                    action = Some(Action::ShowUnreleased(show));
                }
                ui.separator();

                heading(ui, self.t("Idioma", "Language"));
                ui.horizontal(|ui| {
                    for (lang, name) in [(Lang::Es, "Español"), (Lang::En, "English")] {
                        let text = RichText::new(name).font(regular(15.0));
                        if ui.selectable_label(self.settings.lang == lang, text).clicked() {
                            action = Some(Action::Lang(lang));
                        }
                    }
                });
                ui.separator();

                heading(ui, self.t("Tienda", "Shop"));
                ui.horizontal(|ui| {
                    let sides = [(Side::Left, self.t("Izquierda", "Left")), (Side::Right, self.t("Derecha", "Right"))];
                    for (side, name) in sides {
                        let text = RichText::new(name).font(regular(15.0));
                        if ui.selectable_label(self.settings.shop_side == side, text).clicked() {
                            action = Some(Action::Side(side));
                        }
                    }
                });
                ui.separator();

                heading(ui, self.t("Escala", "Scale"));
                ui.horizontal(|ui| {
                    for scale in SCALES {
                        let text = RichText::new(format!("{scale}%")).font(regular(15.0));
                        let tip = self.t("100% es el tamaño de los iconos de la tienda de Dota",
                            "100% is the size of the icons in Dota's shop");
                        if ui.selectable_label(self.settings.scale == scale, text).on_hover_text(tip).clicked() {
                            action = Some(Action::Scale(scale));
                        }
                    }
                });
                ui.separator();

                heading(ui, self.t("Ventana", "Window"));
                let mut hide = self.settings.hide_title_bar;
                let label = self.t("Ocultar la barra de título", "Hide the title bar");
                let checkbox = egui::Checkbox::new(&mut hide, RichText::new(label).font(regular(15.0)));
                if ui.add_enabled(self.overlay.is_none(), checkbox).changed() {
                    action = Some(Action::HideTitleBar(hide));
                }
                let mut locked = self.settings.lock_position;
                let label = self.t("Bloquear posición de la ventana", "Lock window position");
                if ui.checkbox(&mut locked, RichText::new(label).font(regular(15.0))).changed() {
                    action = Some(Action::LockPosition(locked));
                }
                let mut overlay = self.settings.overlay_mode && self.overlay_key.is_some();
                let label = self.t("Modo overlay", "Overlay mode");
                let checkbox = egui::Checkbox::new(&mut overlay, RichText::new(label).font(regular(15.0)));
                let tip = if self.overlay_key.is_some() {
                    self.t("En Dota sin bordes, pulsa la tecla de tienda para mostrar u ocultar el panel. Un clic fuera del panel lo oculta, como la tienda de Dota.",
                        "In borderless Dota, press your shop key to show or hide the panel. A click outside the panel hides it, as with Dota's shop.")
                } else {
                    self.t("Asigna en Dota una tecla de tienda compatible y vuelve a abrir Midway Helper.",
                        "Set a supported shop key in Dota and reopen Midway Helper.")
                };
                if ui.add_enabled(self.overlay_key.is_some(), checkbox).on_disabled_hover_text(tip)
                    .on_hover_text(tip).changed()
                {
                    action = Some(Action::ToggleOverlay);
                }
                if self.overlay_failed {
                    ui.label(self.t("No se pudo activar el overlay.", "Could not start the overlay."));
                }
                if self.overlay_blocked() {
                    ui.label(RichText::new(setup::fullscreen_warning(self.settings.lang)).font(regular(13.0)).color(style::GOLD));
                }
                ui.separator();

                heading(ui, self.t("Actualizaciones", "Updates"));
                let mut notify = self.settings.notify_updates;
                let label = self.t("Avisarme de nuevas versiones", "Notify me of new versions");
                let tip = self.t(
                    "Consulta GitHub al abrir la app y cada 12 horas. Solo lee la versión publicada; no envía datos tuyos.",
                    "Asks GitHub when the app opens and every 12 hours. It only reads the published version and sends nothing about you.",
                );
                if ui.checkbox(&mut notify, RichText::new(label).font(regular(15.0))).on_hover_text(tip).changed() {
                    action = Some(Action::NotifyUpdates(notify));
                }
                let state = self.updates.state();
                if let Some((text, link)) = self.update_notice() {
                    ui.label(RichText::new(text).font(regular(14.0)).color(style::TEXT_DIM));
                    if !link.is_empty() {
                        let text = RichText::new(link).font(semibold(15.0)).color(Color32::from_rgb(33, 25, 16));
                        if ui.add(egui::Button::new(text).fill(style::GOLD)).clicked() {
                            action = Some(Action::Update);
                        }
                    }
                } else {
                    ui.horizontal(|ui| {
                        let text = RichText::new(self.t("Buscar ahora", "Check now")).font(regular(15.0));
                        if ui.add_enabled(state != Check::Checking, egui::Button::new(text)).clicked() {
                            action = Some(Action::CheckUpdates);
                        }
                        let current = Version::current();
                        let status = match (state, self.settings.lang) {
                            (Check::Checking, Lang::Es) => "Buscando…".to_owned(),
                            (Check::Checking, Lang::En) => "Checking…".to_owned(),
                            (Check::UpToDate, Lang::Es) => format!("Tienes la última ({current})"),
                            (Check::UpToDate, Lang::En) => format!("Up to date ({current})"),
                            (Check::Failed, Lang::Es) => "No se pudo consultar GitHub".to_owned(),
                            (Check::Failed, Lang::En) => "Could not reach GitHub".to_owned(),
                            _ => String::new(),
                        };
                        ui.label(RichText::new(status).font(regular(14.0)).color(style::TEXT_DIM));
                    });
                }
            });
        action
    }

    fn tabs(&self, ui: &egui::Ui, rect: Rect) -> Option<Action> {
        let painter = ui.painter();
        let n = self.db.shop.len() as f32;
        let (margin, gap) = ((rect.width() * 0.06).round(), 8.0);
        let width = (rect.width() - 2.0 * margin - gap * (n - 1.0)) / n;
        let searching = !self.search.trim().is_empty();
        let mut action = None;
        for (i, tab) in self.db.shop.iter().enumerate() {
            let min = Pos2::new(rect.min.x + margin + i as f32 * (width + gap), rect.min.y + 2.0);
            let r = Rect::from_min_size(min, Vec2::new(width, rect.height() - 2.0));
            let response = ui.interact(r, Id::unique(("tab", i)), Sense::click());
            let active = !searching && tab.id == self.settings.tab;
            let fill = if active {
                style::BODY_TOP
            } else if response.hovered() {
                style::TAB_HOVER
            } else {
                style::TAB
            };
            painter.rect_filled(r, CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, fill);
            let color = if active || response.hovered() { style::TAB_TEXT_ACTIVE } else { style::TAB_TEXT };
            spaced(painter, r.center(), Align2::CENTER_CENTER, self.tr(&tab.name), semibold(15.0), color);
            if response.clicked() {
                action = Some(Action::Tab(tab.id.clone()));
            }
        }
        action
    }

    fn items(&self, ui: &mut egui::Ui, cell: Vec2, col_w: f32, col_gap: f32, gap: f32) -> Option<Action> {
        let query = fold(self.search.trim());
        if !query.is_empty() {
            return self.search_results(ui, &query, gap);
        }
        let tab = self.db.shop.iter().find(|t| t.id == self.settings.tab)?;
        if tab.id == crate::data::BUILDS_TAB {
            return self.builds(ui);
        }
        match self.settings.layout {
            Layout::Grid => self.grid(ui, tab, cell, col_w, col_gap, gap),
            Layout::Columns => self.columns(ui, tab, cell, gap),
        }
    }

    /// The height a tab's items take in the current layout, as grid() and columns() lay
    /// them out.
    fn tab_height(&self, painter: &Painter, tab: &Tab, cell: Vec2, width: f32) -> f32 {
        if tab.id == crate::data::BUILDS_TAB {
            return builds::HEIGHT;
        }
        let categories = self.categories(tab);
        let row_h = cell.y + GRID_GAP;
        match self.settings.layout {
            Layout::Grid => categories
                .chunks(2)
                .map(|pair| {
                    let rows = pair.iter().map(|(_, ids)| ids.len().div_ceil(4)).max().unwrap_or(0) as f32;
                    28.0 + rows * row_h + 16.0
                })
                .sum(),
            Layout::Columns => {
                if categories.is_empty() {
                    return 0.0;
                }
                let n = categories.len() as f32;
                let col_w = ((width - 8.0 * (n - 1.0)) / n).floor();
                let cell = if cell.x > col_w { Vec2::new(col_w, (col_w * ICON_RATIO).round()) } else { cell };
                let per_row = (((col_w + GRID_GAP) / (cell.x + GRID_GAP)).floor() as usize).max(1);
                let header_h = categories
                    .iter()
                    .map(|(c, _)| style::fitted_header(painter, self.tr(&c.name), 14.0, col_w, style::HEADER).size().y)
                    .fold(0.0, f32::max)
                    + 8.0;
                let rows = categories.iter().map(|(_, ids)| ids.len().div_ceil(per_row)).max().unwrap_or(0) as f32;
                header_h + rows * (cell.y + GRID_GAP) + 12.0
            }
        }
    }

    /// Dota's grid layout: categories two by two, four icons to a row.
    fn grid(&self, ui: &mut egui::Ui, tab: &Tab, cell: Vec2, col_w: f32, col_gap: f32, gap: f32) -> Option<Action> {
        let header_h = 28.0;
        let mut action = None;
        for (row, pair) in self.categories(tab).chunks(2).enumerate() {
            let rows = pair.iter().map(|(_, ids)| ids.len().div_ceil(4)).max().unwrap_or(0) as f32;
            let height = header_h + rows * (cell.y + gap) + 16.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(2.0 * col_w + col_gap, height), Sense::hover());
            for (col, (category, ids)) in pair.iter().enumerate() {
                let x0 = rect.min.x + col as f32 * (col_w + col_gap);
                let title = self.tr(&category.name);
                spaced(ui.painter(), Pos2::new(x0, rect.min.y + 2.0), Align2::LEFT_TOP, title, semibold(16.0), style::HEADER);
                for (k, id) in ids.iter().enumerate() {
                    let min = Pos2::new(
                        x0 + (k % 4) as f32 * (cell.x + gap),
                        rect.min.y + header_h + (k / 4) as f32 * (cell.y + gap),
                    );
                    if self.tile(ui, Rect::from_min_size(min, cell), id, ("grid", row, col, k)) {
                        action = Some(Action::Select(id.to_string()));
                    }
                }
            }
        }
        action
    }

    /// Dota's column layout: every category side by side, its icons stacked under it.
    /// When a tab has few categories, each column fits more than one icon to a row.
    fn columns(&self, ui: &mut egui::Ui, tab: &Tab, cell: Vec2, gap: f32) -> Option<Action> {
        let categories = self.categories(tab);
        if categories.is_empty() {
            return None;
        }
        let n = categories.len() as f32;
        let col_gap = 8.0;
        let width = ui.available_width();
        let col_w = ((width - col_gap * (n - 1.0)) / n).floor();
        let cell = if cell.x > col_w { Vec2::new(col_w, (col_w * ICON_RATIO).round()) } else { cell };
        let per_row = (((col_w + gap) / (cell.x + gap)).floor() as usize).max(1);

        let headers: Vec<_> = categories
            .iter()
            .map(|(c, _)| style::fitted_header(ui.painter(), self.tr(&c.name), 14.0, col_w, style::HEADER))
            .collect();
        let header_h = headers.iter().map(|g| g.size().y).fold(0.0, f32::max) + 8.0;
        let rows = categories.iter().map(|(_, ids)| ids.len().div_ceil(per_row)).max().unwrap_or(0) as f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, header_h + rows * (cell.y + gap) + 12.0), Sense::hover());

        let mut action = None;
        for (col, ((_, ids), header)) in categories.iter().zip(headers).enumerate() {
            let x0 = rect.min.x + col as f32 * (col_w + col_gap);
            ui.painter().galley(Pos2::new(x0, rect.min.y), header, style::HEADER);
            for (k, id) in ids.iter().enumerate() {
                let min = Pos2::new(
                    x0 + (k % per_row) as f32 * (cell.x + gap),
                    rect.min.y + header_h + (k / per_row) as f32 * (cell.y + gap),
                );
                if self.tile(ui, Rect::from_min_size(min, cell), id, ("column", col, k)) {
                    action = Some(Action::Select(id.to_string()));
                }
            }
        }
        action
    }

    /// Dota's search: the matching items of every tab, in shop order, eight to a row.
    fn search_results(&self, ui: &mut egui::Ui, query: &str, gap: f32) -> Option<Action> {
        let mut seen = HashSet::new();
        let hits: Vec<&String> = self
            .db
            .shop
            .iter()
            .flat_map(|t| &t.categories)
            .flat_map(|c| &c.items)
            .filter(|id| self.shop_visible(id) && seen.insert(id.as_str()) && self.matches(id, query))
            .collect();

        let width = ui.available_width();
        let (header, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
        let title = self.ui_text("search_results");
        spaced(ui.painter(), header.left_top(), Align2::LEFT_TOP, title, semibold(16.0), style::HEADER);
        if hits.is_empty() {
            let (r, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
            let text = self.ui_text("no_results");
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, regular(16.0), style::TEXT_DIM);
            return None;
        }
        let cell_w = ((width - 7.0 * gap) / 8.0).floor();
        let cell = Vec2::new(cell_w, (cell_w * ICON_RATIO).round());
        let rows = hits.len().div_ceil(8) as f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, rows * (cell.y + gap)), Sense::hover());
        let mut action = None;
        for (k, id) in hits.into_iter().enumerate() {
            let min = rect.min + Vec2::new((k % 8) as f32 * (cell.x + gap), (k / 8) as f32 * (cell.y + gap));
            if self.tile(ui, Rect::from_min_size(min, cell), id, ("found", k)) {
                action = Some(Action::Select(id.clone()));
            }
        }
        action
    }

    /// Where Dota's shop has its "CTRL + Right-click" hint. Without a hero, it says what
    /// is missing to connect to Dota, with a link back to the connection screen.
    fn status_line(&self, ui: &egui::Ui, rect: Rect, margin: f32) -> Option<Action> {
        let painter = ui.painter();
        if self.event_game().is_some() || self.manual_hero.is_some() {
            // With a hero, the most useful thing this line can say, in order.
            if self.overlay_blocked() {
                let text = setup::fullscreen_warning(self.settings.lang);
                self.notice_line(ui, rect, margin, text, style::GOLD, "", "fullscreen");
            } else if let Some((text, link)) = self.update_notice() {
                if self.notice_line(ui, rect, margin, &text, Color32::from_rgb(110, 190, 95), link, "update") {
                    return Some(Action::Update);
                }
            } else {
                self.key_hint(painter, rect, margin);
            }
            return None;
        }
        let connection = self.connection();
        let ready = connection.connected && connection.listener_error.is_none();
        let c = Pos2::new(rect.min.x + margin + 5.0, rect.center().y);
        painter.circle_filled(c, 4.5, if ready { Color32::from_rgb(110, 190, 95) } else { style::GOLD });
        let link = self.t("Conectar", "Connect");
        let link_galley = painter.layout_no_wrap(link.to_owned(), semibold(15.0), style::GOLD);
        let link_rect = Align2::RIGHT_CENTER
            .anchor_size(Pos2::new(rect.max.x - margin, c.y), link_galley.size());
        let status = setup::title(self.settings.lang, &connection);
        let room = link_rect.min.x - (c.x + 14.0) - 8.0;
        let status_galley = painter.layout(status.to_owned(), regular(15.0), style::TEXT_DIM, room);
        painter.galley(Pos2::new(c.x + 14.0, c.y - status_galley.size().y / 2.0), status_galley, style::TEXT_DIM);
        let response = ui
            .interact(link_rect.expand(4.0), Id::unique("show-connection"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(self.t("Ver cómo conectar con Dota", "See how to connect to Dota"));
        let color = if response.hovered() { style::BORDER_SELECTED } else { style::GOLD };
        painter.galley(link_rect.min, link_galley, color);
        if response.hovered() {
            painter.hline(link_rect.x_range(), link_rect.max.y, Stroke::new(1.0, color));
        }
        response.clicked().then_some(Action::ShowConnection)
    }

    fn key_hint(&self, painter: &Painter, rect: Rect, margin: f32) {
        let c = Pos2::new(rect.min.x + margin + 9.0, rect.center().y);
        painter.circle_stroke(c, 8.0, Stroke::new(1.2, style::TEXT_DIM));
        painter.text(c, Align2::CENTER_CENTER, "?", semibold(12.0), style::TEXT_DIM);
        let text = match &self.shop_key {
            // Dota names keys by the US layout; "`" is the key under Esc.
            Some(k) if k == "`" => self.t("Tecla de la tienda en Dota: ` (bajo Esc)", "Dota shop key: ` (under Esc)").to_owned(),
            Some(k) => format!("{} {k}", self.t("Tecla de la tienda en Dota:", "Dota shop key:")),
            None => self.t("No se encontró la tecla de la tienda de Dota", "Dota shop key not found").to_owned(),
        };
        painter.text(Pos2::new(c.x + 16.0, c.y), Align2::LEFT_CENTER, text, regular(15.0), style::TEXT_DIM);
    }

    /// Dota's recipe tree under the grid: what the item builds into on top, the item,
    /// and its parts below, joined by lines.
    fn tree(&self, ui: &egui::Ui, rect: Rect, cell: Vec2) -> Option<Action> {
        let painter = ui.painter();
        style::gradient(painter, rect, style::TREE_BG, Color32::from_rgb(20, 19, 18));
        painter.hline(rect.x_range(), rect.min.y, Stroke::new(1.0, Color32::from_rgb(44, 42, 39)));
        let Some(id) = self.selected.as_deref() else {
            let text = self.t("Elige un objeto para ver cómo se arma", "Pick an item to see how it is built");
            painter.text(rect.center(), Align2::CENTER_CENTER, text, regular(16.0), style::HINT);
            return None;
        };
        let item = self.db.items.get(id)?;
        let mut action = None;
        let line = Stroke::new(2.0, style::TREE_LINE);
        let gap = 8.0;
        let cx = rect.center().x;
        let top_y = rect.min.y + 14.0;
        let center = Rect::from_min_size(Pos2::new(cx - cell.x / 2.0, top_y + cell.y + 14.0), cell);
        let several = item.recipes.len() > 1;

        // What it builds into. The corners are left free for the ways to build it.
        let room = rect.width() - if several { 2.0 * 110.0 } else { 24.0 };
        let fit = ((room + gap) / (cell.x + gap)).floor().max(1.0) as usize;
        let parents = self.sorted_by_cost(&item.used_in);
        let parents = &parents[..parents.len().min(fit)];
        let total = parents.len() as f32 * (cell.x + gap) - gap;
        let parent_rects: Vec<Rect> = (0..parents.len())
            .map(|k| Rect::from_min_size(Pos2::new(cx - total / 2.0 + k as f32 * (cell.x + gap), top_y), cell))
            .collect();
        for r in &parent_rects {
            painter.line_segment([r.center_bottom(), center.center_top()], line);
        }

        // Its parts, spread across the width like in Dota.
        let option = self.option.min(item.recipes.len().saturating_sub(1));
        let recipe = item.recipes.get(option);
        let mut parts: Vec<&str> = recipe.map_or(Vec::new(), |r| r.components.iter().map(String::as_str).collect());
        if recipe.is_some_and(|r| r.scroll_cost > 0) {
            parts.push("_recipe");
        }
        let step = rect.width() / parts.len().max(1) as f32;
        let part_y = center.max.y + 24.0;
        let part_rects: Vec<Rect> = (0..parts.len())
            .map(|k| Rect::from_min_size(Pos2::new(rect.min.x + step * (k as f32 + 0.5) - cell.x / 2.0, part_y), cell))
            .collect();
        for r in &part_rects {
            painter.line_segment([center.center_bottom(), r.center_top()], line);
        }

        for (k, (p, r)) in parents.iter().zip(&parent_rects).enumerate() {
            if self.tile(ui, *r, p, ("into", k)) {
                action = Some(Action::Select(p.to_string()));
            }
        }
        self.tile(ui, center, id, "selected");
        for (k, (p, r)) in parts.iter().zip(&part_rects).enumerate() {
            if *p == "_recipe" {
                let cost = recipe.map_or(0, |r| r.scroll_cost);
                self.scroll_tile(ui, *r, cost, "tree_recipe");
            } else if self.tile(ui, *r, p, ("part", k)) {
                action = Some(Action::Select(p.to_string()));
            }
        }

        if several {
            // Small numbered buttons in the corner pick which way is drawn.
            let size = 22.0;
            let label = self.t("Forma", "Way");
            spaced(painter, Pos2::new(rect.min.x + 14.0, top_y), Align2::LEFT_TOP, label, semibold(12.0), style::TEXT_DIM);
            for i in 0..item.recipes.len() {
                let min = Pos2::new(rect.min.x + 14.0 + (i % 4) as f32 * (size + 4.0), top_y + 18.0 + (i / 4) as f32 * (size + 4.0));
                let r = Rect::from_min_size(min, Vec2::splat(size));
                let response = ui.interact(r, Id::unique(("tree_way", i)), Sense::click());
                let active = i == option;
                let fill = if active || response.hovered() { style::BUTTON_HOVER } else { style::BUTTON };
                let stroke = if active { style::BORDER_SELECTED } else { Color32::from_rgb(58, 61, 65) };
                painter.rect(r, 2.0, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
                painter.text(r.center(), Align2::CENTER_CENTER, (i + 1).to_string(), semibold(13.0), style::TEXT);
                if response.clicked() {
                    action = Some(Action::Option(i));
                }
            }
        }
        action
    }

    fn scroll_tile(&self, ui: &egui::Ui, rect: Rect, cost: u32, salt: impl egui::AsIdSalt) {
        let response = ui.interact(rect, Id::unique(("scroll", salt)), Sense::hover());
        self.paint_texture(ui.painter(), rect, "_recipe", Color32::WHITE);
        ui.painter().rect_stroke(rect, 2.0, Stroke::new(1.0, style::BORDER_UPGRADE), StrokeKind::Inside);
        response.on_hover_ui(|ui| {
            ui.label(RichText::new(self.ui_text("recipe")).font(bold(17.0)).color(Color32::WHITE));
            ui.label(RichText::new(price(cost)).font(semibold(15.0)).color(style::GOLD));
        });
    }

    // ---- the recipe panel --------------------------------------------------------------

    fn detail(&self, ui: &mut egui::Ui) -> Option<Action> {
        let Some(id) = self.selected.as_deref() else {
            let rect = ui.max_rect();
            let text = self.t(
                "Haz clic en un objeto de la tienda para ver cómo se arma.",
                "Click an item in the shop to see how it is built.",
            );
            let galley = ui.painter().layout(text.to_owned(), regular(16.0), style::TEXT_DIM, rect.width() - 40.0);
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, style::TEXT_DIM);
            return None;
        };
        let item = self.db.items.get(id)?;
        let mut action = None;
        egui::ScrollArea::vertical().id_salt("detail").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
            self.detail_header(ui, id, item);
            ui.add_space(10.0);
            Frame::NONE.inner_margin(egui::Margin::symmetric(14, 0)).show(ui, |ui| {
                action = self.detail_body(ui, id, item).or(action.take());
            });
            ui.add_space(14.0);
        });
        action
    }

    /// Like the top of Dota's item tooltip: icon, name and price.
    fn detail_header(&self, ui: &mut egui::Ui, id: &str, item: &Item) {
        let width = ui.available_width();
        let icon_size = Vec2::new(66.0, 48.0);
        let text_x = 14.0 + icon_size.x + 12.0;
        let name = ui.painter().layout(self.name(id).to_owned(), bold(20.0), Color32::WHITE, width - text_x - 12.0);
        let note = item.listed_cost > 0 && item.listed_cost != item.cost;
        let extra_line = note || item.unreleased;
        let text_h = name.size().y + 24.0 + if extra_line { 16.0 } else { 0.0 };
        let can_drag = self.can_drag_window();
        let sense = if can_drag { Sense::click_and_drag() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, text_h.max(icon_size.y) + 28.0), sense);
        if can_drag {
            self.drag_window(ui, &response);
        }
        let painter = ui.painter();
        style::gradient(painter, rect, style::TIP_HEADER_TOP, style::TIP_HEADER_BOTTOM);
        painter.hline(rect.x_range(), rect.max.y - 0.5, Stroke::new(1.0, Color32::from_rgb(52, 57, 62)));

        // The mouse's back button still returns to the previous item.
        let icon = Rect::from_min_size(Pos2::new(rect.min.x + 14.0, rect.min.y + 14.0), icon_size);
        self.paint_icon(painter, icon, id);
        painter.rect_stroke(icon, 2.0, Stroke::new(1.0, self.border(id)), StrokeKind::Inside);

        let text_x = rect.min.x + text_x;
        let name_h = name.size().y;
        painter.galley(Pos2::new(text_x, icon.min.y - 2.0), name, Color32::WHITE);
        let price_pos = Pos2::new(text_x, icon.min.y + name_h + 3.0);
        let tag = self.price_tag(painter, price_pos, Align2::LEFT_TOP, item.cost, semibold(17.0));
        if item.antique {
            let pos = Pos2::new(tag.max.x + 12.0, tag.center().y);
            spaced(painter, pos, Align2::LEFT_CENTER, self.ui_text("antique"), semibold(13.0), style::ANTIQUE);
        }
        let below = Pos2::new(text_x, tag.max.y + 3.0);
        if item.unreleased {
            spaced(painter, below, Align2::LEFT_TOP, &self.unreleased_text(), semibold(12.0), style::TEXT_DIM);
        } else if note {
            let text = format!("{} {}", self.t("El archivo del juego dice", "The game file says"), item.listed_cost);
            painter.text(below, Align2::LEFT_TOP, text, regular(12.0), style::HINT);
        }
    }

    fn detail_body(&self, ui: &mut egui::Ui, id: &str, item: &Item) -> Option<Action> {
        let mut action = None;
        // What the item does comes first, as in Dota's tooltip; the lore closes the panel.
        let tip = self.tip(item);
        if !tip_is_empty(tip) {
            tip_body(ui, tip);
            ui.add_space(14.0);
        }
        if item.recipes.is_empty() {
            self.section(ui, self.t("Cómo se arma", "How to build it"));
            let text = self.t("Objeto básico: no se arma.", "Basic item: it is not built.");
            ui.label(RichText::new(text).font(regular(15.0)).color(style::TEXT_DIM));
        } else {
            action = self.build_section(ui);
            let option = self.option.min(item.recipes.len() - 1);
            if item.recipes.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    for i in 0..item.recipes.len() {
                        if self.way_button(ui, i, option == i) {
                            action = Some(Action::Option(i));
                        }
                    }
                });
                ui.add_space(6.0);
            }
            action = if self.settings.recipe_tree {
                ui.add_space(4.0);
                self.build_tree(ui, id, option)
            } else {
                self.recipe_rows(ui, id, option, 0, None)
            }
            .or(action);
        }

        let used_in = self.sorted_by_cost(&item.used_in);
        if !used_in.is_empty() {
            ui.add_space(14.0);
            self.section(ui, self.t("Se usa en", "Used in"));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                for (k, u) in used_in.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(55.0, 40.0), Sense::hover());
                    if self.tile(ui, r, u, ("used_in", k)) {
                        action = Some(Action::Select(u.to_string()));
                    }
                }
            });
        }
        if !tip.lore.is_empty() {
            ui.add_space(14.0);
            tip_lore(ui, &tip.lore);
        }
        action
    }

    fn section(&self, ui: &mut egui::Ui, title: &str) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        let painter = ui.painter();
        spaced(painter, Pos2::new(rect.min.x, rect.center().y - 3.0), Align2::LEFT_CENTER, title, semibold(13.0), style::HEADER);
        painter.hline(rect.x_range(), rect.max.y - 3.0, Stroke::new(1.0, Color32::from_rgb(44, 49, 54)));
        ui.add_space(4.0);
    }

    /// The "How to build it" title, with a link on the right that switches between the
    /// tree and the list.
    fn build_section(&self, ui: &mut egui::Ui) -> Option<Action> {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        let painter = ui.painter();
        let y = rect.center().y - 3.0;
        spaced(painter, Pos2::new(rect.min.x, y), Align2::LEFT_CENTER, self.t("Cómo se arma", "How to build it"), semibold(13.0), style::HEADER);
        painter.hline(rect.x_range(), rect.max.y - 3.0, Stroke::new(1.0, Color32::from_rgb(44, 49, 54)));
        let tree = self.settings.recipe_tree;
        let label = if tree { self.t("Ver como lista", "Show as a list") } else { self.t("Ver como árbol", "Show as a tree") };
        let galley = painter.layout_no_wrap(label.to_owned(), regular(13.0), style::TEXT_DIM);
        let link = Align2::RIGHT_CENTER.anchor_size(Pos2::new(rect.max.x, y), galley.size());
        let response = ui
            .interact(link.expand(3.0), Id::unique("build_view"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let color = if response.hovered() { style::BORDER_SELECTED } else { style::TEXT_DIM };
        ui.painter().galley(link.min, galley, color);
        ui.add_space(4.0);
        response.clicked().then_some(Action::RecipeTree(!tree))
    }

    /// Every part of `id`, built the `option`-th way, down to the basic items: a tree of
    /// icons drawn top-down, each item centred over its parts, as in Dota's shop.
    fn build_tree(&self, ui: &mut egui::Ui, id: &str, option: usize) -> Option<Action> {
        let mut nodes = Vec::new();
        let slots = place_tree(&self.db, id, option, 0, 0.0, None, &mut nodes);
        let depth = nodes.iter().map(|n| n.depth).max().unwrap_or(0);
        let width = ui.available_width();
        let slot = (width / slots).min(TREE_SLOT);
        let icon = {
            let w = (slot - TREE_GAP).min(TREE_ICON);
            Vec2::new(w, w * ICON_RATIO)
        };
        let level = icon.y + TREE_LEVEL_GAP;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, (depth + 1) as f32 * level - TREE_LEVEL_GAP + 2.0), Sense::hover());
        let left = rect.min.x + (width - slots * slot) / 2.0;
        let rect_of = |n: &TreeNode| {
            let center = Pos2::new(left + n.center * slot, rect.min.y + 1.0 + n.depth as f32 * level + icon.y / 2.0);
            Rect::from_center_size(center, icon)
        };

        // The olive lines: down from each item, across over its parts, down into each part.
        let painter = ui.painter();
        let line = Stroke::new(if icon.x < 36.0 { 1.5 } else { 2.0 }, style::TREE_LINE);
        for (index, node) in nodes.iter().enumerate() {
            let parts: Vec<Rect> = nodes.iter().filter(|n| n.parent == Some(index)).map(rect_of).collect();
            let (Some(first), Some(last)) = (parts.first(), parts.last()) else { continue };
            let r = rect_of(node);
            let mid = r.max.y + TREE_LEVEL_GAP / 2.0;
            painter.vline(r.center().x, r.max.y..=mid, line);
            painter.hline(first.center().x.min(r.center().x)..=last.center().x.max(r.center().x), mid, line);
            for part in &parts {
                painter.vline(part.center().x, mid..=part.min.y, line);
            }
        }

        let mut action = None;
        for (k, node) in nodes.iter().enumerate() {
            let r = rect_of(node);
            match node.kind {
                TreeKind::Item(part) => {
                    if self.tile(ui, r, part, ("build_tree", k)) && k > 0 {
                        action = Some(Action::Select(part.to_owned()));
                    }
                }
                TreeKind::Scroll(cost) => self.scroll_tile(ui, r, cost, ("build_tree", k)),
            }
        }
        action
    }

    fn way_button(&self, ui: &mut egui::Ui, i: usize, active: bool) -> bool {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(76.0, 26.0), Sense::click());
        let fill = if active {
            Color32::from_rgb(42, 46, 51)
        } else if response.hovered() {
            style::TAB_HOVER
        } else {
            style::TAB
        };
        let stroke = if active { style::BORDER_UPGRADE } else { Color32::from_rgb(42, 44, 47) };
        let painter = ui.painter();
        painter.rect(rect, 2.0, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        let color = if active || response.hovered() { style::TAB_TEXT_ACTIVE } else { style::TAB_TEXT };
        let label = format!("{} {}", self.t("Forma", "Way"), i + 1);
        spaced(painter, rect.center(), Align2::CENTER_CENTER, &label, semibold(12.0), color);
        response.clicked()
    }

    /// The parts of `id` (built the `option`-th way), each followed by its own parts.
    /// `anchor` is the bottom of the parent's icon, where this level's line starts.
    fn recipe_rows(&self, ui: &mut egui::Ui, id: &str, option: usize, depth: usize, anchor: Option<Pos2>) -> Option<Action> {
        let recipe = self.db.items.get(id)?.recipes.get(option)?;
        let mut action = None;
        let mut line_from = anchor;
        for part in &recipe.components {
            let (icon, clicked) = self.item_row(ui, part, depth, line_from);
            if clicked {
                action = Some(Action::Select(part.clone()));
            }
            // The next sibling's line continues from this row.
            if let Some(from) = line_from.as_mut() {
                from.y = icon.center().y;
            }
            let has_recipe = self.db.items.get(part).is_some_and(|p| !p.recipes.is_empty());
            if has_recipe && depth < MAX_DEPTH {
                let child_anchor = Pos2::new(icon.min.x + 11.0, icon.max.y);
                action = self.recipe_rows(ui, part, 0, depth + 1, Some(child_anchor)).or(action);
            }
        }
        self.scroll_row(ui, recipe.scroll_cost, depth, line_from);
        action
    }

    /// One row of the unfolded recipe. Returns its icon's rect and whether it was clicked.
    fn item_row(&self, ui: &mut egui::Ui, id: &str, depth: usize, line_from: Option<Pos2>) -> (Rect, bool) {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 3.0, Color32::from_white_alpha(10));
        }
        let icon = self.row_icon(rect, depth);
        connector(painter, line_from, icon);
        self.paint_icon(painter, icon, id);
        let border = if response.hovered() { style::BORDER_HOVER } else { self.border(id) };
        painter.rect_stroke(icon, 2.0, Stroke::new(1.0, border), StrokeKind::Inside);

        let item = self.db.items.get(id);
        let tag = item.map(|i| {
            let pos = Pos2::new(rect.max.x - 4.0, rect.center().y);
            self.price_tag(painter, pos, Align2::RIGHT_CENTER, i.cost, semibold(14.0))
        });
        let color = if item.is_some_and(|i| i.antique) { style::ANTIQUE } else { style::TEXT };
        let mut job = LayoutJob::default();
        job.append(self.name(id), 0.0, TextFormat { font_id: regular(15.0), color, ..Default::default() });
        if let Some(n) = item.map(|i| i.recipes.len()).filter(|n| *n > 1) {
            let ways = format!("  {n} {}", self.t("formas", "ways"));
            job.append(&ways, 0.0, TextFormat { font_id: regular(12.0), color: style::TEXT_DIM, ..Default::default() });
        }
        let right = tag.map_or(rect.max.x, |t| t.min.x);
        job.wrap.max_width = (right - 8.0 - (icon.max.x + 8.0)).max(40.0);
        let galley = painter.layout_job(job);
        painter.galley(Pos2::new(icon.max.x + 8.0, rect.center().y - galley.size().y / 2.0), galley, color);
        (icon, response.on_hover_ui(|ui| self.hover_card(ui, id)).clicked())
    }

    fn scroll_row(&self, ui: &mut egui::Ui, scroll_cost: u32, depth: usize, line_from: Option<Pos2>) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::hover());
        let painter = ui.painter();
        let icon = self.row_icon(rect, depth);
        connector(painter, line_from, icon);
        let mid = rect.center().y;
        if scroll_cost > 0 {
            self.paint_texture(painter, icon, "_recipe", Color32::WHITE);
            painter.rect_stroke(icon, 2.0, Stroke::new(1.0, style::BORDER_UPGRADE), StrokeKind::Inside);
            let label = self.ui_text("recipe");
            painter.text(Pos2::new(icon.max.x + 8.0, mid), Align2::LEFT_CENTER, label, regular(15.0), style::TEXT);
            self.price_tag(painter, Pos2::new(rect.max.x - 4.0, mid), Align2::RIGHT_CENTER, scroll_cost, semibold(14.0));
        } else {
            let label = self.t("Sin receta: se combinan solas", "No recipe: they combine on their own");
            painter.text(Pos2::new(icon.min.x + 4.0, mid), Align2::LEFT_CENTER, label, regular(13.0), style::TEXT_DIM);
        }
    }

    fn row_icon(&self, row: Rect, depth: usize) -> Rect {
        let min = Pos2::new(row.min.x + depth as f32 * INDENT, row.center().y - ROW_ICON.y / 2.0);
        Rect::from_min_size(min, ROW_ICON)
    }
}

fn tip_is_empty(tip: &Tip) -> bool {
    tip.stats.is_empty() && tip.abilities.is_empty() && tip.notes.is_empty()
}

/// The middle of Dota's item tooltip: the stat bonuses, each ability with its cooldown
/// and mana cost, and the notes. Shared by the hover tooltip and the recipe panel.
fn tip_body(ui: &mut egui::Ui, tip: &Tip) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let mut first = true;
        let mut gap = |ui: &mut egui::Ui| {
            if !std::mem::take(&mut first) {
                ui.add_space(8.0);
            }
        };
        if !tip.stats.is_empty() {
            gap(ui);
            for stat in &tip.stats {
                let mut job = LayoutJob::default();
                job.append(&stat.value, 0.0, TextFormat { font_id: semibold(15.0), color: Color32::WHITE, ..Default::default() });
                job.append(&stat.label, 5.0, TextFormat { font_id: regular(15.0), color: style::TIP_STAT, ..Default::default() });
                ui.label(job);
            }
        }
        for ability in &tip.abilities {
            gap(ui);
            if !ability.title.is_empty() {
                ability_header(ui, ability);
                ui.add_space(2.0);
            }
            if !ability.text.is_empty() {
                ui.label(tip_text(&ability.text, 14.0, style::TIP_TEXT));
            }
        }
        if !tip.notes.is_empty() {
            gap(ui);
            for note in &tip.notes {
                ui.label(tip_text(note, 13.0, style::TIP_NOTE));
            }
        }
    });
}

/// The item's lore, in italics on a darker strip, as at the bottom of Dota's tooltip.
fn tip_lore(ui: &mut egui::Ui, lore: &str) {
    Frame::NONE.fill(style::TIP_LORE_BG).inner_margin(egui::Margin::symmetric(6, 5)).corner_radius(2).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(lore).font(regular(13.0)).italics().color(style::TIP_LORE));
    });
}

/// Lays out the tree under `id` from slot `start`, one slot per icon on the bottom
/// row of each branch. Returns how many slots the branch takes.
fn place_tree<'a>(db: &'a Db, id: &'a str, option: usize, depth: usize, start: f32, parent: Option<usize>, out: &mut Vec<TreeNode<'a>>) -> f32 {
    let index = out.len();
    out.push(TreeNode { kind: TreeKind::Item(id), depth, center: start + 0.5, parent });
    let recipe = if depth < MAX_DEPTH { db.items.get(id).and_then(|i| i.recipes.get(option)) } else { None };
    let Some(recipe) = recipe else { return 1.0 };
    let mut width = 0.0;
    for part in &recipe.components {
        width += place_tree(db, part, 0, depth + 1, start + width, Some(index), out);
    }
    if recipe.scroll_cost > 0 {
        out.push(TreeNode { kind: TreeKind::Scroll(recipe.scroll_cost), depth: depth + 1, center: start + width + 0.5, parent: Some(index) });
        width += 1.0;
    }
    // Centred over its first and last part.
    let mut parts = out.iter().filter(|n| n.parent == Some(index)).map(|n| n.center);
    if let Some(first) = parts.next() {
        out[index].center = (first + parts.last().unwrap_or(first)) / 2.0;
    }
    width.max(1.0)
}

/// An ability's title bar in the item tooltip, with its mana cost and cooldown on the right.
fn ability_header(ui: &mut egui::Ui, ability: &Ability) {
    Frame::NONE.fill(style::TIP_ABILITY).inner_margin(egui::Margin::symmetric(6, 4)).corner_radius(2).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            // A long title wraps before the costs, which take their icon, gaps and number.
            let costs: f32 = [&ability.cooldown, &ability.mana]
                .into_iter()
                .filter(|value| !value.is_empty())
                .map(|value| {
                    let text = ui.painter().layout_no_wrap(value.clone(), semibold(14.0), style::TEXT);
                    text.size().x + 12.0 + 6.0 + 3.0 * 4.0
                })
                .sum();
            let width = (ui.available_width() - costs - ui.spacing().item_spacing.x).max(1.0);
            let title = ui.painter().layout(ability.title.clone(), semibold(15.0), style::TEXT, width);
            ui.label(title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (value, mana) in [(&ability.cooldown, false), (&ability.mana, true)] {
                    if value.is_empty() {
                        continue;
                    }
                    let color = if mana { style::MANA } else { style::TIP_STAT };
                    ui.label(RichText::new(value).font(semibold(14.0)).color(color));
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                    let painter = ui.painter();
                    if mana {
                        let square = Rect::from_center_size(rect.center(), Vec2::splat(10.0));
                        painter.rect(square, 2.0, style::MANA_ICON, Stroke::new(1.0, style::MANA), StrokeKind::Inside);
                    } else {
                        // A clock face, as on Dota's cooldown icon.
                        let c = rect.center();
                        painter.circle_stroke(c, 5.0, Stroke::new(1.5, style::TIP_STAT));
                        let hand = Stroke::new(1.2, style::TIP_STAT);
                        painter.line_segment([c, c + Vec2::new(0.0, -3.2)], hand);
                        painter.line_segment([c, c + Vec2::new(2.4, 0.0)], hand);
                    }
                    ui.add_space(6.0);
                }
            });
        });
    });
}

/// Tooltip text from the game files: the item's values in white, colours where the text
/// asks for them, the rest in `color`.
fn tip_text(spans: &[Span], size: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for Span(text, kind) in spans {
        let (font_id, color) = match kind.as_str() {
            "v" => (semibold(size), Color32::WHITE),
            "" => (regular(size), color),
            hex => (regular(size), Color32::from_hex(hex).unwrap_or(color)),
        };
        job.append(text, 0.0, TextFormat { font_id, color, ..Default::default() });
    }
    job
}

/// The olive elbow that ties a row to its parent: down from `from`, then across to the icon.
fn connector(painter: &Painter, from: Option<Pos2>, icon: Rect) {
    let Some(from) = from else { return };
    let line = Stroke::new(2.0, style::TREE_LINE);
    let y = icon.center().y;
    painter.line_segment([from, Pos2::new(from.x, y)], line);
    painter.line_segment([Pos2::new(from.x, y), Pos2::new(icon.min.x, y)], line);
}

/// The next size in [`ZOOMS`] up (`step` 1) or down (-1) from `zoom`, or 100% (0).
fn step_scale(scale: u32, step: i32) -> u32 {
    match step {
        0 => 100,
        1 => SCALES.into_iter().find(|&s| s > scale).unwrap_or(SCALES[SCALES.len() - 1]),
        _ => SCALES.into_iter().rev().find(|&s| s < scale).unwrap_or(SCALES[0]),
    }
}

fn shop_lists(id: &str) -> bool {
    !matches!(id, "item_dagon_2" | "item_dagon_3" | "item_dagon_4" | "item_dagon_5")
}

/// Dota's « / » button: two chevrons pointing left or right.
fn double_chevron(painter: &Painter, center: Pos2, left: bool, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    let d = if left { -1.0 } else { 1.0 };
    for offset in [-3.5, 3.5] {
        let x = center.x + offset;
        let tip = Pos2::new(x + d * 3.0, center.y);
        painter.line_segment([Pos2::new(x - d * 3.0, center.y - 6.0), tip], stroke);
        painter.line_segment([tip, Pos2::new(x - d * 3.0, center.y + 6.0)], stroke);
    }
}

/// Four squares for the grid layout, three bars for the column layout.
fn layout_icon(painter: &Painter, center: Pos2, layout: Layout, color: Color32) {
    match layout {
        Layout::Grid => {
            let (side, gap) = (6.0, 2.0);
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let c = center + Vec2::new(dx, dy) * (side + gap) / 2.0;
                painter.rect_filled(Rect::from_center_size(c, Vec2::splat(side)), 1.0, color);
            }
        }
        Layout::Columns => {
            for dx in [-5.0, 0.0, 5.0] {
                let r = Rect::from_center_size(center + Vec2::new(dx, 0.0), Vec2::new(3.5, 14.0));
                painter.rect_filled(r, 1.0, color);
            }
        }
    }
}

impl eframe::App for ShopApp {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // egui closes the gear menu on a click elsewhere in the window. A click outside it,
        // in Dota or another program, closes it too: the window loses the focus, or the
        // overlay hides.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(self.focused);
        let left = std::mem::replace(&mut self.focused, focused) && !focused;
        if left || self.overlay.as_ref().is_some_and(crate::overlay::Overlay::take_hidden) {
            egui::Popup::close_all(ctx);
        }
        if self.tray.as_ref().is_some_and(crate::tray::Tray::take_reopened)
            && let Some(overlay) = self.overlay.take()
        {
            overlay.stop();
            ctx.send_viewport_cmd(ViewportCommand::Decorations(!self.settings.hide_title_bar));
            if self.needs_setup() {
                self.resize_window(ctx, frame, SETUP_SIZE);
            }
            ctx.request_repaint();
            return;
        }
        if self.gsi.as_ref().is_ok_and(|listener| !listener.is_running()) {
            // The listener stopped on an error: open a new one right away.
            self.gsi = Err(io::Error::other("the GSI listener stopped"));
            self.gsi_retry_at = Instant::now();
        }
        if self.gsi.is_err() {
            let now = Instant::now();
            if now >= self.gsi_retry_at {
                self.gsi = self.start_gsi(ctx, self.gsi_port);
                self.gsi_retry_at = now + GSI_RETRY_DELAY;
            }
            if self.gsi.is_err() {
                ctx.request_repaint_after(self.gsi_retry_at.saturating_duration_since(now));
            }
        }
        let had_game = self.event_game().is_some();
        self.live = self.gsi.as_ref().map_or_else(|_| gsi::Snapshot::default(), gsi::Listener::snapshot);
        if had_game && self.event_game().is_none() {
            // After a match the shop stays open; its status line says Dota's state.
            self.browsing = true;
        }
        let needs_setup = self.needs_setup();
        // Only the connection screen and the shop's status line show how Dota was launched.
        let tray_hidden = self.tray.as_ref().is_some_and(crate::tray::Tray::hidden);
        self.dota.set_active(self.live.game.is_none() && self.manual_hero.is_none() && !tray_hidden);
        self.track_position(ctx, frame);
        if self.settings.notify_updates {
            self.updates.check_when_due(ctx);
        }
        if self.settings.overlay_mode && !tray_hidden && self.display_read.is_none_or(|read| read.elapsed() >= DISPLAY_MODE_INTERVAL) {
            // The player may switch Dota between fullscreen and borderless while the app runs.
            self.display_mode = crate::keys::dota_display_mode();
            self.display_read = Some(Instant::now());
            ctx.request_repaint_after(DISPLAY_MODE_INTERVAL);
        }
        // Dota opening, closing or changing resolution, or the window moving to another
        // screen, changes the size of Dota's icons: follow it.
        self.reference_px = window::reference_height(frame);
        self.native_ppp = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(self.native_ppp);
        let zoom = zoom_for(self.settings.scale, self.reference_px, self.native_ppp);
        if (zoom - ctx.zoom_factor()).abs() > 0.005 {
            self.set_zoom(ctx, frame, zoom);
        }
        if needs_setup != std::mem::replace(&mut self.setup_shown, needs_setup) {
            let size = if needs_setup {
                Vec2::new(SETUP_SIZE.x, SETUP_SIZE.y.min(self.height_limit(ctx)))
            } else {
                Vec2::new(window_width(self.settings.recipe_panel), self.shop_height(ctx))
            };
            self.requested_height = Some(size.y);
            self.resize_to = None;
            self.resize_window(ctx, frame, size);
        }
        if !ctx.input(|i| i.viewport().close_requested()) {
            // The shop key is armed once a hero is known, not when browsing without one.
            let hero_known = self.event_game().is_some() || self.manual_hero.is_some();
            if self.settings.overlay_mode && !self.overlay_failed && self.overlay.is_none()
                && hero_known
                && !self.outside_event()
                && !tray_hidden
            {
                self.start_overlay(ctx, frame);
            }
            return;
        }
        if self.position_changed.take().is_some() {
            self.settings.save();
        }
        if self.tray.is_none() {
            self.tray = crate::tray::Tray::attach(frame, ctx, self.settings.lang);
        }
        if self.tray.as_ref().is_some_and(|tray| !tray.exiting() && tray.prepare_to_hide()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            if let Some(overlay) = self.overlay.take() {
                overlay.stop();
                ctx.send_viewport_cmd(ViewportCommand::Decorations(!self.settings.hide_title_bar));
                if needs_setup {
                    self.resize_window(ctx, frame, SETUP_SIZE);
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if std::mem::take(&mut self.first_frame) {
            style::init_native_window(frame);
            self.tray = crate::tray::Tray::attach(frame, ui.ctx(), self.settings.lang);
            window::set_position_lock(frame, self.settings.lock_position);
            window::place(frame, self.settings.shop_side, self.settings.window);
        }
        if let Some(size) = self.resize_to.take() {
            ui.ctx().send_viewport_cmd(ViewportCommand::MinInnerSize(MIN_SIZE));
            self.resize_window(ui.ctx(), frame, size);
        }

        let zoom_step = ui.input(|i| {
            if !i.modifiers.command {
                None
            } else if i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals) {
                Some(1)
            } else if i.key_pressed(egui::Key::Minus) {
                Some(-1)
            } else if i.key_pressed(egui::Key::Num0) {
                Some(0)
            } else {
                None
            }
        });
        if self.needs_setup() {
            let area = ui.max_rect();
            let action = egui::CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
                setup::show(ui, self.settings.lang, self.icons.get("_app"), &self.connection())
            }).inner;
            let ctx = ui.ctx().clone();
            match action {
                Some(setup::Action::Browse) => {
                    self.browsing = true;
                    ctx.request_repaint();
                }
                Some(setup::Action::Update) => self.updates.install(&ctx, self.settings.lang),
                Some(setup::Action::Install) => self.gsi_config = gsi::install_config(self.gsi_port).map(|()| true),
                Some(setup::Action::Retry) => {
                    self.gsi = self.start_gsi(&ctx, self.gsi_port);
                    self.gsi_retry_at = Instant::now() + GSI_RETRY_DELAY;
                }
                Some(setup::Action::SwitchPort) => {
                    let port = if self.gsi_port == gsi::PORT { gsi::ALTERNATE_PORT } else { gsi::PORT };
                    match self.start_gsi(&ctx, port).and_then(|listener| {
                        gsi::install_config(port).map(|()| listener)
                    }) {
                        Ok(listener) => {
                            self.gsi = Ok(listener);
                            self.gsi_port = port;
                            self.gsi_config = Ok(true);
                        }
                        Err(error) => self.gsi_config = Err(error),
                    }
                }
                None => {}
            }
            // The settings are reachable here too: language, position lock, scale...
            let mut right = area.right() - 8.0;
            if self.settings.hide_title_bar || self.overlay.is_some() {
                let controls = if self.overlay.is_some() { WINDOW_BUTTON.x } else { 2.0 * WINDOW_BUTTON.x + 2.0 };
                let x = area.right() - controls - 4.0;
                if self.can_drag_window() {
                    let top = Rect::from_min_max(area.min, Pos2::new(x - 44.0, area.top() + WINDOW_BUTTON.y));
                    let response = ui.interact(top, Id::unique("setup-window-drag"), Sense::drag());
                    self.drag_window(ui, &response);
                }
                self.window_buttons(ui, ui.painter(), Pos2::new(x, area.top()));
                right = x - 6.0;
            }
            let gear = Rect::from_min_size(Pos2::new(right - 34.0, area.top() + 6.0), Vec2::splat(34.0));
            let mut setting = self.gear_button(ui, gear);
            if let Some(step) = zoom_step {
                setting = Some(Action::Scale(step_scale(self.settings.scale, step)));
            }
            if let Some(setting) = setting {
                self.apply(&ctx, frame, setting);
            }
            return;
        }

        let mut action = None;
        if self.settings.recipe_panel {
            let panel = match self.settings.shop_side {
                Side::Right => egui::Panel::right("shop"),
                Side::Left => egui::Panel::left("shop"),
            };
            // Fixed widths: dragging the line between the two panels would squeeze one of
            // them, and the window itself is sized by the app.
            panel
                .resizable(false)
                .exact_size(SHOP_WIDTH)
                .show_separator_line(false)
                .frame(Frame::NONE.fill(style::SHOP_BG))
                .show(ui, |ui| action = self.shop(ui));
            egui::CentralPanel::default().frame(Frame::NONE.fill(style::TIP_BODY)).show(ui, |ui| {
                action = self.detail(ui).or(action.take());
            });
        } else {
            // Without the recipe panel the shop fills the window.
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(style::SHOP_BG))
                .show(ui, |ui| action = self.shop(ui));
        }

        let (back, escape, find) = ui.input(|i| (
            i.pointer.button_pressed(PointerButton::Extra1),
            i.key_pressed(egui::Key::Escape),
            i.modifiers.command && i.key_pressed(egui::Key::F),
        ));
        if let Some(step) = zoom_step {
            action = Some(Action::Scale(step_scale(self.settings.scale, step)));
        }
        self.fit_height(ui.ctx(), frame);
        if back {
            action = Some(Action::Back);
        }
        if escape {
            self.search.clear();
        }
        if find {
            self.focus_search = true;
        }
        if let Some(a) = action {
            let ctx = ui.ctx().clone();
            self.apply(&ctx, frame, a);
        }
    }
}

fn load_icons(ctx: &egui::Context) -> HashMap<&'static str, TextureHandle> {
    let mut icons = HashMap::new();
    let brand: (&str, &[u8]) = ("_app", include_bytes!("../assets/midway-helper.png"));
    for (name, bytes) in ICONS.iter().copied().chain([brand]) {
        let Ok(image) = image::load_from_memory_with_format(bytes, image::ImageFormat::Png) else {
            continue;
        };
        let rgba = image.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let pixels = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
        icons.insert(name, ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR));
    }
    icons
}

/// Items that are not sold (event rewards) have no price.
fn price(cost: u32) -> String {
    if cost == 0 { "—".to_owned() } else { cost.to_string() }
}

/// Lower case without accents, so "tunica" finds "Túnica".
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{SHOP_WIDTH, fold, grid_cell, max_height, place_tree, shop_lists, step_scale, zoom_for};

    #[test]
    fn scale_steps_through_the_offered_sizes() {
        assert_eq!(step_scale(90, 1), 100);
        assert_eq!(step_scale(100, 1), 110);
        assert_eq!(step_scale(150, 1), 150);
        assert_eq!(step_scale(100, -1), 90);
        assert_eq!(step_scale(90, -1), 90);
        assert_eq!(step_scale(117, 1), 125, "a scale set by hand steps to the next offered one");
        assert_eq!(step_scale(150, 0), 100);
    }

    #[test]
    fn full_scale_matches_dotas_shop_icons() {
        // A 2560x1600 screen at 150%: Dota's shop icons are 60 px wide there.
        let zoom = zoom_for(100, Some(1600.0), 1.5);
        let icon_px = grid_cell(SHOP_WIDTH).1.x * zoom * 1.5;
        assert!((icon_px - 60.0).abs() < 0.5, "{icon_px}");
        // 1080p at 100%: Dota's icons are 40.5 px wide.
        let icon_px = grid_cell(SHOP_WIDTH).1.x * zoom_for(100, Some(1080.0), 1.0);
        assert!((icon_px - 40.5).abs() < 0.5, "{icon_px}");
        let bigger = zoom_for(125, Some(1600.0), 1.5);
        assert!((bigger / zoom - 1.25).abs() < 0.001);
        // The window may be as tall as Dota's shop: 1239 of 1600 px.
        assert!((max_height(Some(1600.0), 1.5 * zoom) * 1.5 * zoom - 1239.0).abs() < 0.5);
    }

    #[test]
    fn the_build_tree_gives_each_bottom_icon_a_slot_and_centres_items_over_their_parts() {
        let db = crate::data::Db::load();
        let mut nodes = Vec::new();
        let slots = place_tree(&db, "item_treads_of_ermacor", 0, 0, 0.0, None, &mut nodes);
        // Power Treads' 3 parts, Bracer's 3 parts twice, and three recipe scrolls.
        assert_eq!(slots, 11.0);
        assert_eq!(nodes.iter().map(|n| n.depth).max(), Some(3));
        for (index, node) in nodes.iter().enumerate() {
            let parts: Vec<f32> = nodes.iter().filter(|n| n.parent == Some(index)).map(|n| n.center).collect();
            if let (Some(first), Some(last)) = (parts.first(), parts.last()) {
                assert_eq!(node.center, (first + last) / 2.0);
            }
            assert!(node.parent.is_none_or(|p| nodes[p].depth + 1 == node.depth));
            assert!((0.0..slots).contains(&node.center));
        }
        // Icons on one row never share a slot.
        for depth in 0..=3 {
            let mut centres: Vec<f32> = nodes.iter().filter(|n| n.depth == depth).map(|n| n.center).collect();
            centres.sort_by(f32::total_cmp);
            assert!(centres.windows(2).all(|w| w[1] - w[0] >= 1.0), "row {depth}: {centres:?}");
        }
    }

    #[test]
    fn shop_lists_only_the_base_dagon() {
        let db = crate::data::Db::load();
        assert!(shop_lists("item_dagon"));
        for level in 2..=5 {
            let id = format!("item_dagon_{level}");
            assert!(!shop_lists(&id));
            assert!(db.items.contains_key(&id));
        }
    }

    #[test]
    fn fold_ignores_case_and_accents() {
        assert_eq!(fold("Túnica Élfica"), "tunica elfica");
        assert_eq!(fold("Piña"), "pina");
    }
}
