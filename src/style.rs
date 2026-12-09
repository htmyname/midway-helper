//! The look of Dota's in-game shop: its colours (sampled from screenshots), its font
//! (Radiance, read from the player's own Dota install) and a few drawing helpers.

use std::{fs, sync::Arc};

use eframe::egui::{
    self, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Galley, Mesh, Painter, Pos2, Rect, Shape,
    text::{LayoutJob, TextFormat},
};

/// Behind the shop: the dark strip with the search box and the tabs.
pub const SHOP_BG: Color32 = Color32::from_rgb(12, 13, 15);
/// The shop body fades from this at the top...
pub const BODY_TOP: Color32 = Color32::from_rgb(26, 27, 30);
/// ...to this further down.
pub const BODY_BOTTOM: Color32 = Color32::from_rgb(11, 12, 13);
/// The recipe tree under the item grid.
pub const TREE_BG: Color32 = Color32::from_rgb(28, 27, 26);
pub const TREE_LINE: Color32 = Color32::from_rgb(119, 112, 60);

pub const TAB: Color32 = Color32::from_rgb(17, 17, 17);
pub const TAB_HOVER: Color32 = Color32::from_rgb(24, 24, 25);
pub const TAB_TEXT: Color32 = Color32::from_rgb(197, 197, 197);
pub const TAB_TEXT_ACTIVE: Color32 = Color32::from_rgb(242, 242, 242);

pub const HEADER: Color32 = Color32::from_rgb(194, 201, 207);
pub const HINT: Color32 = Color32::from_rgb(98, 103, 107);
pub const TEXT: Color32 = Color32::from_rgb(222, 224, 228);
pub const TEXT_DIM: Color32 = Color32::from_rgb(140, 146, 151);
pub const SEARCH_BG: Color32 = Color32::from_rgb(11, 11, 12);
pub const BUTTON: Color32 = Color32::from_rgb(35, 37, 40);
pub const BUTTON_HOVER: Color32 = Color32::from_rgb(52, 55, 59);

/// Borders of upgrade items in the grid, and of basic ones.
pub const BORDER_UPGRADE: Color32 = Color32::from_rgb(139, 112, 59);
pub const BORDER_BASIC: Color32 = Color32::from_rgb(52, 54, 57);
pub const BORDER_HOVER: Color32 = Color32::from_rgb(214, 186, 122);
pub const BORDER_SELECTED: Color32 = Color32::from_rgb(242, 210, 122);

pub const GOLD: Color32 = Color32::from_rgb(230, 192, 100);
pub const ANTIQUE: Color32 = Color32::from_rgb(190, 150, 255);

/// The item tooltip that the recipe panel is drawn as.
pub const TIP_HEADER_TOP: Color32 = Color32::from_rgb(44, 49, 55);
pub const TIP_HEADER_BOTTOM: Color32 = Color32::from_rgb(28, 32, 36);
pub const TIP_BODY: Color32 = Color32::from_rgb(18, 21, 24);
/// The item hover tooltip, after Dota's: stat names, ability text, ability title bars,
/// notes, and the lore at the bottom.
pub const TIP_STAT: Color32 = Color32::from_rgb(160, 166, 172);
pub const TIP_TEXT: Color32 = Color32::from_rgb(178, 184, 190);
pub const TIP_ABILITY: Color32 = Color32::from_rgb(38, 43, 49);
pub const TIP_NOTE: Color32 = Color32::from_rgb(118, 124, 130);
pub const TIP_LORE: Color32 = Color32::from_rgb(110, 118, 124);
pub const TIP_LORE_BG: Color32 = Color32::from_rgb(15, 17, 19);
pub const MANA: Color32 = Color32::from_rgb(122, 178, 238);
pub const MANA_ICON: Color32 = Color32::from_rgb(38, 104, 186);

const SEMIBOLD: &str = "semibold";
const BOLD: &str = "bold";

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// Dark theme, Radiance when Dota is installed, and the colours above for the few
/// stock widgets the app uses.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = SHOP_BG;
    visuals.window_fill = Color32::from_rgb(24, 27, 31);
    visuals.window_stroke = egui::Stroke::new(1.0, Color32::from_rgb(58, 63, 68));
    visuals.extreme_bg_color = SEARCH_BG;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = Color32::from_rgb(92, 78, 40);
    ctx.set_visuals_of(egui::Theme::Dark, visuals);
    ctx.all_styles_mut(|style| {
        style.interaction.tooltip_delay = 0.1;
        for (text_style, font) in style.text_styles.iter_mut() {
            font.size = match text_style {
                egui::TextStyle::Small => 12.0,
                egui::TextStyle::Heading => 20.0,
                _ => 15.0,
            };
        }
    });
}

/// Radiance comes with Dota as loose files; it is read from there rather than shipped
/// with the app. Without it egui's own font is used.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let dir = crate::steam::dota_dir().map(|d| d.join("game/dota/panorama/fonts"));
    for (family, file) in [
        (FontFamily::Proportional, "radiance-regular.otf"),
        (FontFamily::Name(SEMIBOLD.into()), "radiance-semibold.otf"),
        (FontFamily::Name(BOLD.into()), "radiance-bold.otf"),
    ] {
        let mut chain = fallback.clone();
        if let Some(bytes) = dir.as_ref().and_then(|d| fs::read(d.join(file)).ok()) {
            fonts.font_data.insert(file.to_owned(), Arc::new(FontData::from_owned(bytes)));
            chain.insert(0, file.to_owned());
        }
        fonts.families.insert(family, chain);
    }
    ctx.set_fonts(fonts);
}

/// Upper-case text with Dota's wide letter spacing, as in the shop's headers and tabs.
pub fn spaced(painter: &Painter, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32) -> Rect {
    let spacing = font.size * 0.1;
    let job = LayoutJob::single_section(
        text.to_uppercase(),
        TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() },
    );
    let galley = painter.layout_job(job);
    // The spacing also follows the last letter; leave it out when placing the text.
    let size = galley.size() - egui::vec2(spacing, 0.0);
    let rect = align.anchor_size(pos, size);
    painter.galley(rect.min, galley, color);
    rect
}

/// An upper-case header that fits `width`: the largest size from `max` down at which no
/// word has to be split, wrapping between words. For the narrow columns layout.
pub fn fitted_header(painter: &Painter, text: &str, max: f32, width: f32, color: Color32) -> Arc<Galley> {
    let upper = text.to_uppercase();
    let job = |text: &str, size: f32, wrap: f32| {
        let format = TextFormat { font_id: semibold(size), color, extra_letter_spacing: size * 0.06, ..Default::default() };
        let mut job = LayoutJob::single_section(text.to_owned(), format);
        job.wrap.max_width = wrap;
        job
    };
    let mut size = max;
    while size > 9.0
        && upper.split_whitespace().any(|w| painter.layout_job(job(w, size, f32::INFINITY)).size().x > width)
    {
        size -= 1.0;
    }
    painter.layout_job(job(&upper, size, width))
}

/// Fills `rect` with a colour that fades from `top` to `bottom`.
pub fn gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub fn init_native_window(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};

    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::Win32(window) = handle.as_raw() else { return };
    crate::app_icon::set_window(window.hwnd.get());
    // egui's theme can leave the Windows 11 title bar light, so set it directly.
    let dark: i32 = 1;
    // SAFETY: the handle is this app's live window, and the value is the 4-byte BOOL
    // the attribute takes.
    unsafe {
        DwmSetWindowAttribute(window.hwnd.get(), DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const dark).cast(), 4);
    }
}
