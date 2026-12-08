use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow,
    Stroke, Style, TextStyle, Vec2,
};

use crate::core::palette::{self, Rgb};
use crate::core::prefs::Look;

pub const FONT: &[u8] = include_bytes!("../../assets/SlopePixel.ttf");

pub const SHARP_FONT: &[u8] = crate::core::pdf::DEJAVU_SANS;

pub const FONT_PX: f32 = 12.0;

pub const BORDER_W: f32 = 2.0;

pub const fn c(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.0, rgb.1, rgb.2)
}

pub const BG: Color32 = c(palette::BG_TOP);
pub const PANEL: Color32 = c(palette::PANEL);
pub const ALT_ROW: Color32 = c(palette::ALT_ROW);
pub const BORDER: Color32 = c(palette::BORDER);
pub const TEXT: Color32 = c(palette::TEXT);
pub const TEXT_SOFT: Color32 = c(palette::TEXT_SOFT);
pub const MUTED: Color32 = c(palette::MUTED);
pub const BLUE: Color32 = c(palette::BLUE);
pub const ORANGE: Color32 = c(palette::ORANGE);
pub const GREEN: Color32 = c(palette::GREEN);
pub const YELLOW: Color32 = c(palette::YELLOW);

pub fn border() -> Stroke {
    Stroke::new(BORDER_W, BORDER)
}

pub fn fonts(look: Look) -> FontDefinitions {
    let mut f = FontDefinitions::empty();
    let (name, data) = match look {
        Look::Pixel => ("pixel", FONT),
        Look::Sharp => ("sharp", SHARP_FONT),
    };
    f.font_data
        .insert(name.into(), Arc::new(FontData::from_static(data)));
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        f.families.insert(fam, vec![name.into()]);
    }
    f
}

pub fn font() -> FontId {
    FontId::new(FONT_PX, FontFamily::Proportional)
}

pub fn style(base: &Style) -> Style {
    let mut s = base.clone();
    for (ts, fam) in [
        (TextStyle::Small, FontFamily::Proportional),
        (TextStyle::Body, FontFamily::Proportional),
        (TextStyle::Button, FontFamily::Proportional),
        (TextStyle::Heading, FontFamily::Proportional),
        (TextStyle::Monospace, FontFamily::Monospace),
    ] {
        s.text_styles.insert(ts, FontId::new(FONT_PX, fam));
    }
    s.animation_time = 0.0;
    let v = &mut s.visuals;
    *v = egui::Visuals::dark();
    v.text_options.subpixel_binning = false;
    v.text_options.font_hinting = true;
    let sq = CornerRadius::ZERO;
    let w = |bg: Color32, weak: Color32, stroke: Color32, fg: Color32| egui::style::WidgetVisuals {
        bg_fill: bg,
        weak_bg_fill: weak,
        bg_stroke: Stroke::new(BORDER_W, stroke),
        corner_radius: sq,
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    };
    v.widgets.noninteractive = w(PANEL, PANEL, BORDER, TEXT_SOFT);
    v.widgets.inactive = w(BG, PANEL, BORDER, TEXT_SOFT);
    v.widgets.hovered = w(BG, PANEL, BLUE, TEXT);
    v.widgets.active = w(BORDER, BORDER, BLUE, TEXT);
    v.widgets.open = w(PANEL, PANEL, BLUE, TEXT);
    v.selection.bg_fill = BLUE.linear_multiply(0.45);
    v.selection.stroke = Stroke::new(BORDER_W, BLUE);
    v.hyperlink_color = BLUE;
    v.faint_bg_color = ALT_ROW;
    v.extreme_bg_color = BG;
    v.text_edit_bg_color = Some(PANEL);
    v.warn_fg_color = YELLOW;
    v.error_fg_color = ORANGE;
    v.window_corner_radius = sq;
    v.menu_corner_radius = sq;
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.window_fill = PANEL;
    v.window_stroke = border();
    v.panel_fill = BG;
    v.grid.striped = true;
    v.table.striped = true;
    v.indent_has_left_vline = false;
    v.collapsing_header_frame = false;
    v.button_frame = true;
    v.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 0.5 };
    let sp = &mut s.spacing;
    sp.item_spacing = Vec2::new(4.0, 4.0);
    sp.button_padding = Vec2::new(12.0, 4.0);
    sp.window_margin = Margin::same(8);
    sp.menu_margin = Margin::same(2);
    sp.interact_size = Vec2::new(24.0, FONT_PX + 10.0);
    sp.icon_width = 14.0;
    sp.icon_width_inner = 8.0;
    sp.icon_spacing = 8.0;
    sp.indent = 16.0;
    sp.combo_height = 300.0;
    sp.menu_width = 260.0;
    sp.scroll = egui::style::ScrollStyle::solid();
    sp.scroll.bar_width = 10.0;
    sp.scroll.floating = false;
    sp.scroll.bar_inner_margin = 0.0;
    sp.scroll.bar_outer_margin = 0.0;
    s.interaction.selectable_labels = false;
    s
}

pub fn menu_bar_style(s: &mut Style) {
    egui::containers::menu::menu_style(s);
    s.spacing.button_padding = Vec2::new(8.0, 4.0);
    for w in [&mut s.visuals.widgets.hovered, &mut s.visuals.widgets.open] {
        w.weak_bg_fill = BORDER;
        w.bg_fill = BORDER;
        w.fg_stroke = Stroke::new(1.0, TEXT);
    }
}

pub fn menu_style(s: &mut Style) {
    egui::containers::menu::menu_style(s);
    s.visuals.widgets.hovered.weak_bg_fill = BLUE;
    s.visuals.widgets.hovered.bg_fill = BLUE;
    s.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, BG);
    s.visuals.widgets.hovered.bg_stroke = Stroke::new(BORDER_W, BLUE);
    s.visuals.widgets.open.weak_bg_fill = BORDER;
    s.visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    s.spacing.button_padding = Vec2::new(12.0, 4.0);
    s.spacing.item_spacing = Vec2::new(0.0, 0.0);
    s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(BORDER_W, BORDER);
}

pub fn apply(ctx: &egui::Context, scale: u8, look: Look) {
    ctx.set_fonts(fonts(look));
    ctx.all_styles_mut(|s| *s = style(s));
    ctx.set_pixels_per_point(f32::from(scale.clamp(1, 2)));
}
