use eframe::egui::{self, Grid, Rect, RichText, ScrollArea, Sense, Ui, Vec2};

use crate::core::i18n::{tr, trf, Key};
use crate::core::loads_table::{edit_load, load_cell, load_choices, LoadCol, LOAD_COLUMNS};
use crate::core::project::Project;

use super::fields::{choice, edit_field, Look};
use super::state::{EditKey, Msg, UiState};
use super::theme::{ALT_ROW, BG, BORDER, MUTED, TEXT};
use super::widgets::{self, header_cell, muted, row_height};

fn col_width(c: LoadCol) -> f32 {
    match c {
        LoadCol::Index => 48.0,
        LoadCol::Kind | LoadCol::Nature => 130.0,
        _ => 100.0,
    }
}

fn commit(p: &Project, st: &UiState, out: &mut Vec<Msg>, index: usize, col: LoadCol, text: &str) {
    let lang = st.lang;
    let sit = st.situation_id(p);
    let key = EditKey::Load(sit.unwrap_or(0), index, col);
    match edit_load(p.model(), sit, index, col, text, lang) {
        Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, text.to_string())),
        Ok(None) => {}
        Err(e) => out.push(Msg::Refused(key, text.to_string(), e.message(lang))),
    }
}

pub fn inspector(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>, index: usize) {
    let lang = st.lang;
    let sit = st.situation_id(p);
    let Some(load) = sit
        .and_then(|id| p.model().situation(id))
        .and_then(|s| s.loads.get(index))
        .cloned()
    else {
        return;
    };
    let width = (ui.available_width() - 110.0).max(80.0);
    let name = trf(
        lang,
        Key::NameLoad,
        &[&(index + 1).to_string(), &sit.unwrap_or(0).to_string()],
    );
    ui.label(RichText::new(name).color(TEXT));
    ui.add_space(4.0);
    Grid::new(("inspect_load", index))
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for col in LOAD_COLUMNS.iter().skip(1) {
                let cell = load_cell(&load, index, *col, lang);
                if !cell.editable {
                    continue;
                }
                ui.label(RichText::new(col.header(lang)).color(MUTED));
                let key = EditKey::Load(sit.unwrap_or(0), index, *col);
                if col.is_choice() {
                    let opts = load_choices(*col, lang);
                    if let Some(v) = choice(ui, ("insp", key), &cell.text, &opts, width - 12.0) {
                        commit(p, st, out, index, *col, &v);
                    }
                } else {
                    let (t, _) =
                        edit_field(ui, st, key, &cell.text, None, width, Look::Boxed, false);
                    if let Some(t) = t {
                        commit(p, st, out, index, *col, &t);
                    }
                }
                ui.end_row();
            }
        });
}

pub fn table(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let sit = st.situation_id(p);
    let loads = sit
        .and_then(|id| p.model().situation(id))
        .map(|s| s.loads.clone())
        .unwrap_or_default();
    if loads.is_empty() {
        ui.add_space(4.0);
        muted(ui, tr(lang, Key::LoadsNone));
        return;
    }
    let widths: Vec<f32> = LOAD_COLUMNS
        .iter()
        .map(|c| col_width(*c).max(widgets::text_width(ui, &c.header(lang)) + 20.0))
        .collect();
    let total: f32 = widths.iter().sum();
    let h = row_height();
    egui::Frame::new()
        .stroke(egui::Stroke::new(2.0, BORDER))
        .inner_margin(2)
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt("loads_table")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let (hr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
                    let mut x = hr.left();
                    for (c, w) in LOAD_COLUMNS.iter().zip(&widths) {
                        let r = Rect::from_min_size(egui::pos2(x, hr.top()), Vec2::new(*w, h));
                        header_cell(ui, r, &c.header(lang), c.is_numeric());
                        x += w;
                    }
                    for (row, load) in loads.iter().enumerate() {
                        let (rr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
                        let bg = if st.load == Some(row) {
                            super::theme::c(crate::core::palette::BLUE_FILL)
                        } else if row % 2 == 1 {
                            ALT_ROW
                        } else {
                            BG
                        };
                        ui.painter().rect_filled(rr, 0.0, bg);
                        let mut x = rr.left();
                        for (col, w) in LOAD_COLUMNS.iter().zip(&widths) {
                            let r = Rect::from_min_size(egui::pos2(x, rr.top()), Vec2::new(*w, h));
                            x += w;
                            let cell = load_cell(load, row, *col, lang);
                            let key = EditKey::Load(sit.unwrap_or(0), row, *col);
                            if *col == LoadCol::Index {
                                let resp = ui.interact(
                                    r,
                                    ui.scope_id().with(("lid", row)),
                                    Sense::click(),
                                );
                                widgets::cell_text(ui, r, &cell.text, widgets::CELL, true);
                                if resp.clicked() {
                                    out.push(Msg::SelectLoad(Some(row)));
                                }
                            } else if !cell.editable {
                                widgets::cell_text(ui, r, &cell.text, MUTED, col.is_numeric());
                            } else if col.is_choice() {
                                let opts = load_choices(*col, lang);
                                let inner = r.shrink2(Vec2::new(2.0, 1.0));
                                let picked = ui
                                    .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                                        choice(ui, key, &cell.text, &opts, inner.width() - 8.0)
                                    })
                                    .inner;
                                if let Some(v) = picked {
                                    commit(p, st, out, row, *col, &v);
                                }
                            } else {
                                let (text, resp) = edit_field(
                                    ui,
                                    st,
                                    key,
                                    &cell.text,
                                    Some(r),
                                    r.width(),
                                    Look::Flat,
                                    col.is_numeric(),
                                );
                                if resp.gained_focus() && st.load != Some(row) {
                                    out.push(Msg::SelectLoad(Some(row)));
                                }
                                if let Some(t) = text {
                                    commit(p, st, out, row, *col, &t);
                                }
                            }
                        }
                    }
                });
        });
}
