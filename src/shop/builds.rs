//! The Builds tab: for the hero being played, or one picked here, the best build and two
//! alternatives, each around a different souvenir. A build says what to have in each act,
//! the items to end with and which augments to look for.
//!
//! The builds come from the Run Advisor of midwaymadness.org, and the tab credits it (see
//! tools/README.md).

use eframe::egui::{
    self, Align2, Color32, Galley, Id, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
    text::{LayoutJob, TextFormat},
};
use std::sync::Arc;

use super::{Action, ICON_RATIO, ShopApp, TIP_WIDTH, tip_body};
use crate::{
    data::{Augment, Build},
    settings::Lang,
    style::{self, bold, regular, semibold, spaced},
};

const GAP: f32 = 5.0;
const HERO_H: f32 = 32.0;
const CARD_H: f32 = 90.0;
const SECTION_H: f32 = 26.0;
const SMALL_TILE: Vec2 = Vec2::new(44.0, 32.0);
const AUGMENT_H: f32 = 38.0;
const AUGMENTS: f32 = 4.0;
const CREDIT_H: f32 = 24.0;
/// The final items are drawn six to a row across the narrowest shop, 408 points.
const FINAL_H: f32 = 48.0;
/// What the tab takes, for the window to be tall enough.
pub const HEIGHT: f32 = HERO_H
    + CARD_H
    + 4.0 * SECTION_H
    + FINAL_H
    + 3.0 * (SMALL_TILE.y + GAP)
    + AUGMENTS * AUGMENT_H
    + SMALL_TILE.y
    + CREDIT_H
    + 24.0;

/// The game's colours for common, uncommon, rare and legendary.
const RARITIES: [(&str, &str, Color32); 4] = [
    ("Común", "Common", Color32::from_rgb(176, 195, 217)),
    ("Poco común", "Uncommon", Color32::from_rgb(94, 152, 217)),
    ("Raro", "Rare", Color32::from_rgb(136, 71, 255)),
    ("Legendario", "Legendary", Color32::from_rgb(211, 100, 230)),
];

/// Text in at most `rows` lines, cut with "…" when it does not fit.
fn lines(painter: &Painter, text: &str, font: egui::FontId, color: Color32, width: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap.max_width = width;
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = rows == 1;
    painter.layout_job(job)
}

/// How many of the winning runs had something; 0 stands for under five in a hundred.
fn share(percent: u32) -> String {
    if percent == 0 { "<5 %".to_owned() } else { format!("{percent} %") }
}

/// "2026-12-29" as Spanish or English readers write it.
fn date(iso: &str, lang: Lang) -> String {
    match (lang, iso.split('-').collect::<Vec<_>>().as_slice()) {
        (Lang::Es, [year, month, day]) => format!("{day}/{month}/{year}"),
        _ => iso.to_owned(),
    }
}

impl ShopApp {
    /// The hero whose builds show: the one picked in the tab, unless another hero has been
    /// played since, then the one being played.
    fn builds_hero(&self) -> Option<&str> {
        let playing = self.my_hero_id();
        self.build_hero
            .as_ref()
            .filter(|(_, picked_while)| picked_while.as_deref() == playing)
            .map(|(id, _)| id.as_str())
            .or(playing)
    }

    pub(super) fn builds(&self, ui: &mut egui::Ui) -> Option<Action> {
        let hero = self.builds_hero();
        let mut action = self.hero_picker(ui, hero);
        let Some(builds) = hero.and_then(|id| self.db.builds.heroes.get(id)).filter(|b| !b.is_empty()) else {
            ui.add_space(12.0);
            let text = self.t(
                "Elige un héroe para ver sus builds. En una partida del evento se elige solo.",
                "Pick a hero to see its builds. In an event match it is picked for you.",
            );
            ui.label(RichText::new(text).font(regular(16.0)).color(style::TEXT_DIM));
            return action;
        };
        let chosen = self.build.min(builds.len() - 1);
        action = self.build_cards(ui, builds, chosen).or(action);
        let build = &builds[chosen];

        self.builds_section(ui, self.t("Objetos finales", "Final items"), "");
        let tile_w = ((ui.available_width() - 5.0 * GAP) / 6.0).floor();
        let tile = Vec2::new(tile_w, (tile_w * ICON_RATIO).round());
        action = self.tile_row(ui, &build.items, tile, 0.0, "final").or(action);

        self.builds_section(ui, self.t("Qué tener en cada acto", "What to have in each act"), "");
        for (i, act) in build.acts.iter().enumerate() {
            let top = ui.cursor().min;
            let label = format!("{} {}", self.t("Acto", "Act"), i + 1);
            let at = Pos2::new(top.x, top.y + SMALL_TILE.y / 2.0);
            ui.painter().text(at, Align2::LEFT_CENTER, label, semibold(15.0), style::TEXT_DIM);
            action = self.tile_row(ui, act, SMALL_TILE, 56.0, ("act", i)).or(action);
            ui.add_space(GAP);
        }

        let hint = self.t("el más útil primero", "most useful first");
        self.builds_section(ui, self.t("Aumentos", "Augments"), hint);
        for pick in &build.augments {
            if let Some(augment) = self.db.builds.augments.get(&pick.id) {
                self.augment_row(ui, &pick.id, augment, pick.percent);
            }
        }

        if !build.swaps.is_empty() {
            self.builds_section(ui, self.t("También sirven", "Also good"), "");
            action = self.tile_row(ui, &build.swaps, SMALL_TILE, 0.0, "swap").or(action);
        }
        self.credit(ui).or(action)
    }

    fn hero_picker(&self, ui: &mut egui::Ui, hero: Option<&str>) -> Option<Action> {
        let mut heroes: Vec<_> = self.db.heroes.iter().map(|(id, hero)| (self.tr(&hero.name), id)).collect();
        heroes.sort();
        let name = hero.and_then(|id| self.db.heroes.get(id)).map(|hero| self.tr(&hero.name));
        let mut picked = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
            ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
            let text = RichText::new(name.unwrap_or(self.t("Elegir héroe", "Pick a hero"))).font(semibold(16.0));
            egui::ComboBox::from_id_salt("builds-hero")
                .selected_text(text.color(style::TAB_TEXT_ACTIVE))
                .width(ui.available_width())
                .height(420.0)
                .show_ui(ui, |ui| {
                    for (name, id) in heroes {
                        let text = RichText::new(name).font(regular(15.0));
                        if ui.selectable_label(hero == Some(id.as_str()), text).clicked() {
                            picked = Some(Action::BuildHero(id.clone()));
                        }
                    }
                });
        });
        ui.add_space(6.0);
        picked
    }

    /// The three builds side by side, each by its souvenir.
    fn build_cards(&self, ui: &mut egui::Ui, builds: &[Build], chosen: usize) -> Option<Action> {
        let n = builds.len() as f32;
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), CARD_H), Sense::hover());
        let width = (row.width() - (n - 1.0) * GAP) / n;
        let mut action = None;
        for (i, build) in builds.iter().enumerate() {
            let min = Pos2::new(row.min.x + i as f32 * (width + GAP), row.min.y);
            let rect = Rect::from_min_size(min, Vec2::new(width, CARD_H));
            let response = ui.interact(rect, Id::unique(("build", i)), Sense::click());
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            let active = i == chosen;
            painter.rect_filled(rect, 2.0, if active || response.hovered() { style::BUTTON_HOVER } else { style::BUTTON });
            let (stroke, color) = match (active, response.hovered()) {
                (true, _) => (2.0, style::BORDER_SELECTED),
                (_, true) => (1.5, style::BORDER_HOVER),
                _ => (1.0, style::BORDER_BASIC),
            };

            let icon = Rect::from_min_size(rect.min + Vec2::splat(7.0), Vec2::new(48.0, 35.0));
            self.paint_souvenir(&painter, icon, &build.souvenir);
            let rank = match i {
                0 => self.t("Mejor", "Best").to_owned(),
                _ => format!("Alt. {i}"),
            };
            let color_rank = if i == 0 { style::GOLD } else { style::HEADER };
            let x = icon.max.x + 7.0;
            spaced(&painter, Pos2::new(x, icon.min.y + 1.0), Align2::LEFT_TOP, &rank, semibold(13.0), color_rank);
            let used = build.percent.map(share).unwrap_or_default();
            painter.text(Pos2::new(x, icon.max.y), Align2::LEFT_BOTTOM, used, regular(14.0), style::TEXT_DIM);

            let name = self.db.builds.souvenirs.get(&build.souvenir).map_or("", |s| self.tr(&s.name));
            let name = lines(&painter, name, semibold(14.0), style::TEXT, width - 12.0, 2);
            painter.galley(Pos2::new(rect.min.x + 7.0, icon.max.y + 5.0), name, style::TEXT);
            painter.rect_stroke(rect, 2.0, Stroke::new(stroke, color), StrokeKind::Inside);
            if response.on_hover_ui(|ui| self.souvenir_card(ui, build)).clicked() {
                action = Some(Action::Build(i));
            }
        }
        action
    }

    /// A souvenir's icon. Most have an item's shape; the ones that use an ability's square
    /// icon are drawn whole in the middle.
    fn paint_souvenir(&self, painter: &Painter, rect: Rect, id: &str) {
        let square = self.icons.get(id).is_some_and(|icon| icon.aspect_ratio() < 1.1);
        let size = if square { Vec2::splat(rect.height()) } else { rect.size() };
        self.paint_texture(painter, Rect::from_center_size(rect.center(), size), id, Color32::WHITE);
    }

    fn souvenir_card(&self, ui: &mut egui::Ui, build: &Build) {
        let Some(souvenir) = self.db.builds.souvenirs.get(&build.souvenir) else { return };
        ui.set_width(TIP_WIDTH);
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(RichText::new(self.tr(&souvenir.name)).font(bold(17.0)).color(Color32::WHITE));
        let used = match (self.settings.lang, build.percent.map(share)) {
            (Lang::Es, Some(share)) => format!("Recuerdo · en el {share} de las victorias con este héroe"),
            (Lang::En, Some(share)) => format!("Souvenir · in {share} of this hero's wins"),
            (Lang::Es, None) => "Recuerdo".to_owned(),
            (Lang::En, None) => "Souvenir".to_owned(),
        };
        ui.label(RichText::new(used).font(regular(14.0)).color(style::GOLD));
        ui.add_space(6.0);
        tip_body(ui, if self.settings.lang == Lang::Es { &souvenir.tip_es } else { &souvenir.tip_en });
    }

    fn builds_section(&self, ui: &mut egui::Ui, title: &str, hint: &str) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), SECTION_H), Sense::hover());
        let y = rect.max.y - 5.0;
        spaced(ui.painter(), Pos2::new(rect.min.x, y), Align2::LEFT_BOTTOM, title, semibold(14.0), style::HEADER);
        ui.painter().text(Pos2::new(rect.max.x, y), Align2::RIGHT_BOTTOM, hint, regular(13.0), style::TEXT_DIM);
    }

    /// A row of item icons; a click shows the item's recipe, as in the other tabs.
    fn tile_row(&self, ui: &mut egui::Ui, ids: &[String], tile: Vec2, indent: f32, salt: impl std::hash::Hash + std::fmt::Debug + Copy) -> Option<Action> {
        let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), tile.y), Sense::hover());
        let mut action = None;
        for (k, id) in ids.iter().enumerate() {
            let min = Pos2::new(row.min.x + indent + k as f32 * (tile.x + GAP), row.min.y);
            if self.tile(ui, Rect::from_min_size(min, tile), id, ("build", salt, k)) {
                action = Some(Action::Select(id.clone()));
            }
        }
        action
    }

    fn augment_row(&self, ui: &mut egui::Ui, id: &str, augment: &Augment, percent: u32) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), AUGMENT_H), Sense::hover());
        let response = ui.interact(rect, Id::unique(("augment", id)), Sense::hover());
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 2.0, style::BUTTON);
        }
        // Abilities have square icons, and souvenirs those of an item.
        let size = if augment.souvenir { Vec2::new(44.0, 32.0) } else { Vec2::splat(32.0) };
        let icon = Rect::from_center_size(Pos2::new(rect.min.x + 22.0, rect.center().y), size);
        self.paint_souvenir(painter, icon, &augment.icon);

        let used = painter.layout_no_wrap(share(percent), regular(14.0), style::TEXT_DIM);
        let used_min = Pos2::new(rect.max.x - used.size().x - 4.0, rect.center().y - used.size().y / 2.0);
        let x = rect.min.x + 54.0;
        let width = used_min.x - x - 8.0;
        painter.galley(used_min, used, style::TEXT_DIM);
        let color = if augment.souvenir { style::GOLD } else { style::TEXT };
        let name = lines(painter, self.tr(&augment.name), semibold(15.0), color, width, 1);
        painter.galley(Pos2::new(x, rect.min.y + 1.0), name, color);
        let what = augment.values.iter().map(|v| self.tr(&v.name)).collect::<Vec<_>>().join(" · ");
        let what = lines(painter, &what, regular(14.0), style::TEXT_DIM, width, 1);
        painter.galley(Pos2::new(x, rect.min.y + 18.0), what, style::TEXT_DIM);
        response.on_hover_ui(|ui| self.augment_card(ui, augment));
    }

    /// What an augment adds at each rarity.
    fn augment_card(&self, ui: &mut egui::Ui, augment: &Augment) {
        ui.set_width(TIP_WIDTH);
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(RichText::new(self.tr(&augment.name)).font(bold(17.0)).color(Color32::WHITE));
        let kind = if augment.souvenir {
            self.t("Aumento de recuerdo", "Souvenir augment")
        } else {
            self.t("Aumento de habilidad", "Ability augment")
        };
        ui.label(RichText::new(kind).font(regular(14.0)).color(style::GOLD));
        for value in &augment.values {
            ui.add_space(6.0);
            ui.label(RichText::new(self.tr(&value.name)).font(semibold(15.0)).color(style::TEXT));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for ((es, en, color), tier) in RARITIES.iter().zip(&value.tiers) {
                    if tier.trim_matches(['0', '.']).is_empty() {
                        continue;
                    }
                    let text = format!("{} {tier}{}", self.t(es, en), value.unit);
                    ui.label(RichText::new(text).font(regular(14.0)).color(*color));
                }
            });
        }
    }

    /// Where the builds come from, and when.
    fn credit(&self, ui: &mut egui::Ui) -> Option<Action> {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), CREDIT_H), Sense::hover());
        let text = format!("{} Run Advisor · midwaymadness.org · {}", self.t("Datos de", "Data from"), date(&self.db.builds.date, self.settings.lang));
        let galley = ui.painter().layout_no_wrap(text, regular(13.0), style::HINT);
        let link = Align2::LEFT_BOTTOM.anchor_size(rect.left_bottom(), galley.size());
        let tip = self.t(
            "Builds sacadas de las partidas ganadas que suben los jugadores a midwaymadness.org. El % es cuántas de esas victorias lo llevaban. Clic para abrir la web.",
            "Builds from the winning runs players upload to midwaymadness.org. The % is how many of those wins had it. Click to open the site.",
        );
        let response = ui
            .interact(link, Id::unique("builds-credit"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
        let color = if response.hovered() { style::GOLD } else { style::HINT };
        ui.painter().galley_with_override_text_color(link.min, galley, color);
        response.clicked().then_some(Action::BuildSource)
    }
}

#[cfg(test)]
mod tests {
    use super::{Lang, date, share};

    #[test]
    fn a_share_too_small_to_measure_is_not_zero() {
        assert_eq!(share(0), "<5 %");
        assert_eq!(share(45), "45 %");
    }

    #[test]
    fn writes_the_date_as_each_language_does() {
        assert_eq!(date("2026-12-29", Lang::Es), "29/12/2026");
        assert_eq!(date("2026-12-29", Lang::En), "2026-12-29");
    }
}
