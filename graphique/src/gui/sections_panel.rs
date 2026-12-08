use eframe::egui::{self, Grid, Rect, RichText, ScrollArea, Sense, Ui, Vec2};

use crate::core::i18n::{tr, trf, Key};
use crate::core::project::Project;
use crate::core::results_view::{Table, Value};
use crate::core::sections as sc;

use super::dialogs::FileTask;
use super::fields::{edit_field, Look};
use super::state::{EditKey, Msg, UiState};
use super::theme::{self, ALT_ROW, BLUE, MUTED, ORANGE, TEXT_SOFT};
use super::widgets::{button, cell_text, header_cell, muted, row_height, CELL};

fn push(out: &mut Vec<Msg>, e: Option<crate::core::project::StudyEdit>) {
    if let Some(e) = e {
        out.push(Msg::Study(e));
    }
}

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(560.0);
            ui.set_min_height(height);
            ui.add_space(4.0);
            list(ui, p, st, out);
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.add_space(4.0);
            muted(ui, tr(lang, Key::SectionsGoverning));
            ui.add_space(2.0);
            match p.sections_report() {
                Some(r) => static_table(ui, &sc::governing_table(r, lang), lang),
                None => {
                    muted(ui, tr(lang, Key::SectionsNoReport));
                }
            }
        });
    });
}

fn list(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let cur = p.current();
    let n = p.study().sections.len();
    if p.is_project() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(lang, Key::SectionsStudyTitle)).color(TEXT_SOFT));
            let key = EditKey::StudyTitle;
            let title = &p.study().title;
            let (t, _) = edit_field(ui, st, key, title, None, 380.0, Look::Boxed, false);
            if let Some(t) = t {
                if let Some(e) = sc::set_title(p, &t) {
                    out.push(Msg::StudyFrom(e, key, t));
                }
            }
        });
        ui.add_space(4.0);
    }
    ui.horizontal_wrapped(|ui| {
        if button(ui, tr(lang, Key::BtnDuplicate)).clicked() {
            push(out, sc::duplicate(p, lang));
        }
        if button(ui, tr(lang, Key::BtnImport)).clicked() {
            out.push(Msg::OpenFile(FileTask::ImportSection));
        }
        if n > 1 {
            if button(ui, tr(lang, Key::BtnDelete)).clicked() {
                push(out, sc::delete(p, cur));
            }
            if ui
                .add_enabled(cur > 0, egui::Button::new(tr(lang, Key::BtnUp)))
                .clicked()
            {
                push(out, sc::move_section(p, cur, true));
            }
            if ui
                .add_enabled(cur + 1 < n, egui::Button::new(tr(lang, Key::BtnDown)))
                .clicked()
            {
                push(out, sc::move_section(p, cur, false));
            }
            if button(ui, tr(lang, Key::BtnShareSoils)).clicked() {
                push(out, sc::share_soils(p));
            }
        }
    });
    ui.add_space(4.0);
    if !p.is_project() {
        ui.add(egui::Label::new(RichText::new(tr(lang, Key::SectionsSingle)).color(MUTED)).wrap());
        ui.add_space(4.0);
    }
    let rows = sc::section_rows(p, lang);
    ScrollArea::vertical()
        .id_salt("section_rows")
        .auto_shrink([false, true])
        .show(ui, |ui| {
            Grid::new("sections")
                .num_columns(6)
                .striped(true)
                .spacing([10.0, 3.0])
                .show(ui, |ui| {
                    for k in [
                        Key::ColId,
                        Key::ColName,
                        Key::ColStation,
                        Key::ColContent,
                        Key::Col3d,
                        Key::ColFsMin,
                    ] {
                        ui.label(RichText::new(tr(lang, k)).color(MUTED));
                    }
                    ui.end_row();
                    for (i, r) in rows.iter().enumerate() {
                        let colour = if r.current { ORANGE } else { TEXT_SOFT };
                        let mark = if r.current { "▶ " } else { "  " };
                        let id = egui::Button::new(
                            RichText::new(format!("{mark}{}", r.id)).color(colour),
                        )
                        .frame(false);
                        if ui.add(id).clicked() && !r.current {
                            out.push(Msg::SelectSection(i));
                        }
                        let key = EditKey::SectionName(i);
                        let (t, _) =
                            edit_field(ui, st, key, &r.name, None, 170.0, Look::Flat, false);
                        if let Some(t) = t {
                            if let Some(e) = sc::rename(p, i, &t) {
                                out.push(Msg::StudyFrom(e, key, t));
                            }
                        }
                        let key = EditKey::SectionStation(i);
                        let (t, _) =
                            edit_field(ui, st, key, &r.station, None, 70.0, Look::Flat, true);
                        if let Some(t) = t {
                            match sc::set_station(p, i, &t) {
                                Ok(Some(e)) => out.push(Msg::StudyFrom(e, key, t)),
                                Ok(None) => {}
                                Err(e) => out.push(Msg::Refused(key, t, e.message(lang))),
                            }
                        }
                        ui.label(RichText::new(&r.content).color(TEXT_SOFT));
                        let three_d = if r.three_d {
                            tr(lang, Key::Col3d)
                        } else {
                            "—"
                        };
                        ui.label(RichText::new(three_d).color(if r.three_d {
                            BLUE
                        } else {
                            MUTED
                        }));
                        ui.label(RichText::new(&r.fs).color(TEXT_SOFT));
                        ui.end_row();
                    }
                });
        });
    let shared: Vec<String> = p
        .study()
        .soils
        .iter()
        .map(|s| format!("{} {}", s.id, s.name))
        .collect();
    if !shared.is_empty() {
        ui.add_space(4.0);
        let line = trf(lang, Key::SectionsShared, &[&shared.join(", ")]);
        ui.add(egui::Label::new(RichText::new(line).color(MUTED)).wrap());
    }
}

fn static_table(ui: &mut Ui, t: &Table, lang: crate::core::i18n::Lang) {
    let widths: Vec<f32> = t
        .headers
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let cells = t.rows.iter().map(|r| {
                r.get(i)
                    .map_or(0.0, |v| super::widgets::text_width(ui, &v.show(lang)))
            });
            (cells.fold(super::widgets::text_width(ui, h), f32::max) + 20.0).max(56.0)
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let h = row_height();
    egui::Frame::new()
        .stroke(theme::border())
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (hr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
            let mut x = hr.left();
            for (i, (head, w)) in t.headers.iter().zip(&widths).enumerate() {
                let r = Rect::from_min_size(egui::pos2(x, hr.top()), Vec2::new(*w, h));
                header_cell(ui, r, head, i > 0);
                x += w;
            }
            for (k, row) in t.rows.iter().enumerate() {
                let (rr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
                if k % 2 == 1 {
                    ui.painter().rect_filled(rr, 0.0, ALT_ROW);
                }
                let mut x = rr.left();
                for (i, (v, w)) in row.iter().zip(&widths).enumerate() {
                    let r = Rect::from_min_size(egui::pos2(x, rr.top()), Vec2::new(*w, h));
                    let colour = if matches!(v, Value::Empty) {
                        MUTED
                    } else {
                        CELL
                    };
                    cell_text(ui, r, &v.show(lang), colour, i > 0 && i < 5);
                    x += w;
                }
            }
        });
}
