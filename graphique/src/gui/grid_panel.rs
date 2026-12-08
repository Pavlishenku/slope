use eframe::egui::{self, Grid, RichText, ScrollArea, TextEdit, Ui};

use crate::core::i18n::{tr, Key};
use crate::core::pore_grid::{self as pg, GridCol};
use crate::core::project::Project;
use crate::core::tables::Cell;

use super::dialogs::FileTask;
use super::fields::{choice, edit_field, Look};
use super::proba_panel::table;
use super::state::{EditKey, Msg, UiState};
use super::theme::{self, MUTED, TEXT_SOFT};
use super::widgets::{button, muted, select_line};

fn push(out: &mut Vec<Msg>, c: Option<crate::core::commands::Command>) {
    if let Some(c) = c {
        out.push(Msg::Execute(c, false));
    }
}

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let m = p.model();
    let height = ui.available_height();
    let n = m.pore_grids.len();
    st.grid_edit = st.grid_edit.min(n.saturating_sub(1));
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(270.0);
            ui.set_min_height(height);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                muted(ui, tr(lang, Key::TabGrids));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if n > 0 && button(ui, tr(lang, Key::BtnDelete)).clicked() {
                        push(out, pg::delete_grid(m, st.grid_edit));
                        st.grid_edit = st.grid_edit.saturating_sub(1);
                    }
                    if button(ui, tr(lang, Key::BtnAdd)).clicked() {
                        push(out, pg::add_grid(m, lang));
                        st.grid_edit = n;
                    }
                });
            });
            if n == 0 {
                ui.add(
                    egui::Label::new(RichText::new(tr(lang, Key::GridNone)).color(MUTED)).wrap(),
                );
                return;
            }
            egui::Frame::new()
                .stroke(theme::border())
                .inner_margin(2)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("grid_list")
                        .auto_shrink([false, true])
                        .max_height(70.0)
                        .show(ui, |ui| {
                            for (i, g) in m.pore_grids.iter().enumerate() {
                                if select_line(
                                    ui,
                                    i == st.grid_edit,
                                    &pg::grid_text(g),
                                    TEXT_SOFT,
                                    6.0,
                                )
                                .clicked()
                                {
                                    st.grid_edit = i;
                                }
                            }
                        });
                });
            let gi = st.grid_edit;
            let g = &m.pore_grids[gi];
            ui.add_space(4.0);
            Grid::new("grid_settings")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new(tr(lang, Key::ColName)).color(TEXT_SOFT));
                    let key = EditKey::GridName(gi);
                    let (t, _) = edit_field(ui, st, key, &g.name, None, 150.0, Look::Boxed, false);
                    if let Some(t) = t {
                        if let Some(c) = pg::set_name(m, gi, &t) {
                            out.push(Msg::ExecuteFrom(c, key, t));
                        }
                    }
                    ui.end_row();
                    ui.label(RichText::new(tr(lang, Key::GridQuantity)).color(TEXT_SOFT));
                    let opts = pg::quantity_choices(lang);
                    let cur = pg::quantity_label(g.quantity, lang);
                    if let Some(v) = choice(ui, ("grid_q", gi), cur, &opts, 150.0) {
                        push(out, pg::set_quantity(m, gi, &v, lang));
                    }
                    ui.end_row();
                });
            ui.checkbox(&mut st.grid_fill, tr(lang, Key::GridFill));
            ui.add_space(4.0);
            muted(ui, tr(lang, Key::GridPasteHint));
            ui.add(
                TextEdit::multiline(&mut st.grid_paste)
                    .id_salt("grid_paste")
                    .desired_rows(3)
                    .desired_width(260.0),
            );
            ui.horizontal(|ui| {
                if button(ui, tr(lang, Key::GridImportText)).clicked() {
                    match pg::import_points(m, gi, &st.grid_paste) {
                        Ok(c) => {
                            push(out, c);
                            st.grid_paste.clear();
                        }
                        Err(e) => out.push(Msg::Status(e.message(lang))),
                    }
                }
                if button(ui, tr(lang, Key::GridImportFile)).clicked() {
                    out.push(Msg::OpenFile(FileTask::ImportGridCsv));
                }
            });
        });
        let Some(g) = m.pore_grids.get(st.grid_edit) else {
            return;
        };
        let gi = st.grid_edit;
        ui.separator();
        ScrollArea::vertical()
            .id_salt("grid_points")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        muted(ui, tr(lang, Key::GridPoints));
                        if button(ui, tr(lang, Key::BtnAdd)).clicked() {
                            push(out, pg::add_point(m, gi));
                        }
                        if !g.points.is_empty() && button(ui, tr(lang, Key::BtnDelete)).clicked() {
                            push(out, pg::delete_point(m, gi, g.points.len() - 1));
                        }
                    });
                    let heads: Vec<String> = GridCol::ALL
                        .iter()
                        .map(|c| c.header(g.quantity, lang))
                        .collect();
                    table(
                        ui,
                        st,
                        "grid_table",
                        &heads,
                        &[90.0, 90.0, 90.0],
                        g.points.len(),
                        &|row, col| {
                            let cell = Cell {
                                text: pg::cell(g, row, GridCol::ALL[col], lang),
                                editable: true,
                            };
                            (cell, None, true)
                        },
                        &|row, col| EditKey::GridCell(gi, row, GridCol::ALL[col]),
                        &mut |out, row, col, t| {
                            let c = GridCol::ALL[col];
                            let key = EditKey::GridCell(gi, row, c);
                            match pg::set_cell(m, gi, row, c, t) {
                                Ok(Some(cmd)) => {
                                    out.push(Msg::ExecuteFrom(cmd, key, t.to_string()))
                                }
                                Ok(None) => {}
                                Err(e) => {
                                    out.push(Msg::Refused(key, t.to_string(), e.message(lang)))
                                }
                            }
                        },
                        out,
                    );
                });
            });
    });
}
