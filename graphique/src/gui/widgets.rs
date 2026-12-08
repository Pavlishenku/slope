use eframe::egui::{
    self, Align2, Color32, CursorIcon, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};

use super::theme::{self, BG, BLUE, BORDER, BORDER_W, MUTED, PANEL, TEXT, TEXT_SOFT};

pub fn text_width(ui: &Ui, text: &str) -> f32 {
    ui.ctx().fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), theme::font(), TEXT)
            .size()
            .x
    })
}

pub fn dock_title(ui: &mut Ui, text: &str) {
    let h = theme::FONT_PX + 10.0 + BORDER_W;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, PANEL);
    p.hline(
        rect.x_range(),
        rect.bottom() - BORDER_W / 2.0,
        Stroke::new(BORDER_W, BORDER),
    );
    p.text(
        rect.left_center() + Vec2::new(8.0, -1.0),
        Align2::LEFT_CENTER,
        text,
        theme::font(),
        MUTED,
    );
}

pub fn tab(ui: &mut Ui, selected: bool, text: &str) -> Response {
    let pad = Vec2::new(10.0, 4.0);
    let size = Vec2::new(text_width(ui, text), theme::FONT_PX) + 2.0 * pad + Vec2::splat(BORDER_W);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let (fill, stroke, fg) = if selected {
        (BG, BLUE, TEXT)
    } else if resp.hovered() {
        (PANEL, BORDER, TEXT)
    } else {
        (PANEL, BORDER, MUTED)
    };
    let p = ui.painter();
    p.rect(
        rect,
        0.0,
        fill,
        Stroke::new(BORDER_W, stroke),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::font(),
        fg,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn tab_bar(ui: &mut Ui, labels: &[String], selected: usize) -> Option<usize> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (i, l) in labels.iter().enumerate() {
            if tab(ui, i == selected, l).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

pub fn tool_button(ui: &mut Ui, checked: bool, text: &str) -> Response {
    let rt = if checked {
        RichText::new(text).color(BG)
    } else {
        RichText::new(text)
    };
    let mut b = egui::Button::new(rt);
    if checked {
        b = b.fill(BLUE).stroke(Stroke::new(BORDER_W, BLUE));
    }
    ui.add(b)
}

pub fn button(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Button::new(text))
}

pub fn muted(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).color(MUTED))
}

pub fn header_cell(ui: &Ui, rect: Rect, text: &str, align_right: bool) {
    let p = ui.painter();
    p.rect_filled(rect, 0.0, PANEL);
    let s = Stroke::new(BORDER_W, BORDER);
    p.vline(rect.right() - BORDER_W / 2.0, rect.y_range(), s);
    p.hline(rect.x_range(), rect.bottom() - BORDER_W / 2.0, s);
    let (pos, anchor) = if align_right {
        (
            rect.right_center() - Vec2::new(8.0, 0.0),
            Align2::RIGHT_CENTER,
        )
    } else {
        (
            rect.left_center() + Vec2::new(6.0, 0.0),
            Align2::LEFT_CENTER,
        )
    };
    p.with_clip_rect(rect)
        .text(pos, anchor, text, theme::font(), MUTED);
}

pub fn cell_text(ui: &Ui, rect: Rect, text: &str, colour: Color32, align_right: bool) {
    let (pos, anchor) = if align_right {
        (
            rect.right_center() - Vec2::new(8.0, 0.0),
            Align2::RIGHT_CENTER,
        )
    } else {
        (
            rect.left_center() + Vec2::new(6.0, 0.0),
            Align2::LEFT_CENTER,
        )
    };
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .text(pos, anchor, text, theme::font(), colour);
}

pub fn row_height() -> f32 {
    theme::FONT_PX + 10.0
}

pub fn select_line(
    ui: &mut Ui,
    selected: bool,
    text: &str,
    colour: Color32,
    indent: f32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), row_height() - 6.0),
        Sense::click(),
    );
    let p = ui.painter();
    let fg = if selected {
        p.rect_filled(rect, 0.0, BLUE);
        BG
    } else {
        if resp.hovered() {
            p.rect_filled(rect, 0.0, PANEL);
        }
        colour
    };
    p.with_clip_rect(rect.intersect(ui.clip_rect())).text(
        rect.left_center() + Vec2::new(indent, 0.0),
        Align2::LEFT_CENTER,
        text,
        theme::font(),
        fg,
    );
    resp
}

pub const CELL: Color32 = TEXT_SOFT;
