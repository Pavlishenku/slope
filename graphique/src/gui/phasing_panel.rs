use eframe::egui::{self, Grid, Rect, RichText, ScrollArea, Sense, Ui, Vec2};

use crate::core::i18n::{tr, Key};
use crate::core::loads_table::{load_cell, load_choices, LoadCol, LOAD_COLUMNS};
use crate::core::phasing::{self as ph, ActionKind};
use crate::core::project::Project;

use super::fields::{choice, edit_field, Look};
use super::results_panel::calc_form;
use super::state::{EditKey, Msg, UiState};
use super::theme::{self, ALT_ROW, BG, BORDER, MUTED, TEXT_SOFT};
use super::widgets::{self, button, header_cell, muted, row_height, select_line};

fn push(out: &mut Vec<Msg>, c: Option<crate::core::commands::Command>) {
    if let Some(c) = c {
        out.push(Msg::Execute(c, false));
    }
}

fn commit(
    out: &mut Vec<Msg>,
    key: EditKey,
    text: &str,
    res: Result<Option<crate::core::commands::Command>, crate::core::tables::CellError>,
    lang: crate::core::i18n::Lang,
) {
    match res {
        Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, text.to_string())),
        Ok(None) => {}
        Err(e) => out.push(Msg::Refused(key, text.to_string(), e.message(lang))),
    }
}

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let m = p.model();
    let height = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(270.0);
            ui.set_min_height(height);
            ui.add_space(4.0);
            let mut on = m.phasing.is_some();
            if ui.checkbox(&mut on, tr(lang, Key::PhasingEnable)).changed() {
                push(
                    out,
                    if on {
                        ph::enable(m, lang)
                    } else {
                        ph::disable(m)
                    },
                );
                st.stage = None;
                st.stage_edit = 0;
                st.action_edit = None;
            }
            let Some(phasing) = ph::phasing(m) else {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(tr(lang, Key::PhasingNone)).color(MUTED)).wrap(),
                );
                return;
            };
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, Key::PhasingSituation)).color(TEXT_SOFT));
                let opts = ph::situation_choices(m, lang);
                let cur = ph::situation_text(m, lang);
                if let Some(v) = choice(ui, "ph_situation", &cur, &opts, 130.0) {
                    match ph::set_situation(m, &v, lang) {
                        Ok(c) => push(out, c),
                        Err(e) => out.push(Msg::Status(e.message(lang))),
                    }
                }
            });
            ui.add_space(2.0);
            muted(ui, tr(lang, Key::PhasingInactive));
            ui.horizontal_wrapped(|ui| {
                for r in &m.regions {
                    let mut off = phasing.inactive_regions.contains(&r.id);
                    if ui.checkbox(&mut off, r.id.to_string()).changed() {
                        push(out, ph::toggle_inactive_region(m, r.id));
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                muted(ui, tr(lang, Key::PhasingStages));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let n = phasing.stages.len();
                    let i = st.stage_edit.min(n.saturating_sub(1));
                    if button(ui, tr(lang, Key::BtnDown)).clicked() {
                        push(out, ph::move_stage(m, i, false));
                        st.stage_edit = (i + 1).min(n.saturating_sub(1));
                    }
                    if button(ui, tr(lang, Key::BtnUp)).clicked() {
                        push(out, ph::move_stage(m, i, true));
                        st.stage_edit = i.saturating_sub(1);
                    }
                    if button(ui, tr(lang, Key::BtnDelete)).clicked() {
                        push(out, ph::delete_stage(m, i));
                        st.stage_edit = i.saturating_sub(1);
                        st.action_edit = None;
                    }
                    if button(ui, tr(lang, Key::BtnAdd)).clicked() {
                        push(out, ph::add_stage(m, lang));
                        st.stage_edit = n;
                        st.action_edit = None;
                    }
                });
            });
            egui::Frame::new()
                .stroke(theme::border())
                .inner_margin(2)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("ph_stages")
                        .auto_shrink([false, true])
                        .max_height((height - 120.0).max(60.0))
                        .show(ui, |ui| {
                            for (i, s) in phasing.stages.iter().enumerate() {
                                let sel = i == st.stage_edit;
                                if select_line(ui, sel, &ph::stage_line(s, lang), TEXT_SOFT, 6.0)
                                    .clicked()
                                {
                                    st.stage_edit = i;
                                    st.action_edit = None;

                                    st.stage = Some(s.id);
                                }
                            }
                        });
                });
        });
        ui.separator();

        let Some(phasing) = ph::phasing(m) else {
            return;
        };
        let Some(stage) = phasing
            .stages
            .get(st.stage_edit.min(phasing.stages.len().saturating_sub(1)))
        else {
            return;
        };
        let si = phasing
            .stages
            .iter()
            .position(|s| s.id == stage.id)
            .unwrap_or(0);
        ScrollArea::vertical()
            .id_salt("ph_stage")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical(|ui| stage_form(ui, p, st, out, si));
            });
    });
}

fn stage_form(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>, si: usize) {
    let lang = st.lang;
    let m = p.model();
    let Some(stage) = ph::phasing(m).and_then(|x| x.stages.get(si)) else {
        return;
    };
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr(lang, Key::ColName)).color(TEXT_SOFT));
        let key = EditKey::StageName(si);
        let (t, _) = edit_field(ui, st, key, &stage.name, None, 220.0, Look::Boxed, false);
        if let Some(t) = t {
            push(out, ph::rename_stage(m, si, &t));
        }
        ui.add_space(12.0);
        let mut own = stage.calculation.is_some();
        if ui
            .checkbox(&mut own, tr(lang, Key::PhasingOwnCalc))
            .changed()
        {
            push(out, ph::set_own_calculation(m, si, own));
        }
    });
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(330.0);
            actions_list(ui, p, st, out, si);
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.set_min_width(300.0);
            if let Some(ai) = st.action_edit {
                action_form(ui, p, st, out, si, ai);
            }
        });
        if let Some(c) = &stage.calculation {
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(300.0);
                calc_form(
                    ui,
                    st,
                    m,
                    c,
                    "stage_calc",
                    &|f| EditKey::StageCalc(si, f),
                    &|new| ph::set_stage_calculation(m, si, new),
                    out,
                );
            });
        }
    });
}

fn actions_list(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>, si: usize) {
    let lang = st.lang;
    let m = p.model();
    let Some(stage) = ph::phasing(m).and_then(|x| x.stages.get(si)) else {
        return;
    };
    ui.horizontal(|ui| {
        muted(ui, tr(lang, Key::PhasingActions));
        let kinds: Vec<String> = ActionKind::ALL
            .iter()
            .map(|k| k.label(lang).to_string())
            .collect();
        if let Some(v) = choice(
            ui,
            ("ph_add", si),
            tr(lang, Key::PhasingAddAction),
            &kinds,
            170.0,
        ) {
            if let Some(i) = kinds.iter().position(|k| *k == v) {
                push(out, ph::add_action(m, si, ActionKind::ALL[i]));
                st.action_edit = Some(stage.actions.len());
            }
        }
    });
    if stage.actions.is_empty() {
        ui.add(egui::Label::new(RichText::new(tr(lang, Key::PhasingNoAction)).color(MUTED)).wrap());
        return;
    }
    egui::Frame::new()
        .stroke(theme::border())
        .inner_margin(2)
        .show(ui, |ui| {
            for (i, a) in stage.actions.iter().enumerate() {
                let sel = st.action_edit == Some(i);
                let line = format!("{}. {}", i + 1, ph::action_text(m, a, lang));
                if select_line(ui, sel, &line, TEXT_SOFT, 6.0).clicked() {
                    st.action_edit = Some(i);
                }
            }
        });
    if let Some(ai) = st.action_edit.filter(|i| *i < stage.actions.len()) {
        ui.horizontal(|ui| {
            if button(ui, tr(lang, Key::BtnDelete)).clicked() {
                push(out, ph::delete_action(m, si, ai));
                st.action_edit = None;
            }
            if button(ui, tr(lang, Key::BtnUp)).clicked() && ai > 0 {
                push(out, ph::move_action(m, si, ai, true));
                st.action_edit = Some(ai - 1);
            }
            if button(ui, tr(lang, Key::BtnDown)).clicked() && ai + 1 < stage.actions.len() {
                push(out, ph::move_action(m, si, ai, false));
                st.action_edit = Some(ai + 1);
            }
        });
    }
}

fn action_form(
    ui: &mut Ui,
    p: &Project,
    st: &mut UiState,
    out: &mut Vec<Msg>,
    si: usize,
    ai: usize,
) {
    let lang = st.lang;
    let m = p.model();
    let Some(a) = ph::phasing(m)
        .and_then(|x| x.stages.get(si))
        .and_then(|s| s.actions.get(ai))
    else {
        return;
    };
    ui.label(RichText::new(ActionKind::of(a).label(lang)).color(theme::TEXT));
    ui.add_space(2.0);
    let w = 160.0;
    Grid::new(("ph_action", si, ai))
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for f in ph::fields(a) {
                ui.label(RichText::new(f.label(lang)).color(TEXT_SOFT));
                let cur = ph::field_text(m, a, f, lang);
                let key = EditKey::StageField(si, ai, f);
                if !ph::field_editable(a, f) {
                    ui.label(RichText::new(cur).color(MUTED));
                } else if f.is_choice() {
                    let opts = ph::field_choices(m, f, lang);
                    if let Some(v) = choice(ui, ("ph_field", key), &cur, &opts, w) {
                        commit(out, key, &v, ph::set_field(m, si, ai, f, &v, lang), lang);
                    }
                } else {
                    let (t, _) = edit_field(ui, st, key, &cur, None, w, Look::Boxed, true);
                    if let Some(t) = t {
                        commit(out, key, &t, ph::set_field(m, si, ai, f, &t, lang), lang);
                    }
                }
                ui.end_row();
            }
        });
    if let Some((fam, ids)) = ph::id_list(a) {
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            for (id, name) in ph::id_options(m, fam) {
                let mut on = ids.contains(&id);
                if ui.checkbox(&mut on, name).changed() {
                    push(out, ph::toggle_id(m, si, ai, id));
                }
            }
        });
    }
    if let Some(loads) = ph::action_loads(a) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            muted(ui, tr(lang, Key::PhasingLoads));
            if button(ui, tr(lang, Key::BtnAdd)).clicked() {
                push(out, ph::add_load(m, si, ai));
            }
            if !loads.is_empty() && button(ui, tr(lang, Key::BtnDelete)).clicked() {
                push(out, ph::delete_load(m, si, ai, loads.len() - 1));
            }
        });
        loads_table(ui, p, st, out, si, ai);
    }
}

fn loads_table(
    ui: &mut Ui,
    p: &Project,
    st: &mut UiState,
    out: &mut Vec<Msg>,
    si: usize,
    ai: usize,
) {
    let lang = st.lang;
    let m = p.model();
    let Some(loads) = ph::phasing(m)
        .and_then(|x| x.stages.get(si))
        .and_then(|s| s.actions.get(ai))
        .and_then(ph::action_loads)
    else {
        return;
    };
    if loads.is_empty() {
        return;
    }
    let widths: Vec<f32> = LOAD_COLUMNS
        .iter()
        .map(|c| {
            let base: f32 = match c {
                LoadCol::Index => 40.0,
                LoadCol::Kind | LoadCol::Nature => 120.0,
                _ => 90.0,
            };
            base.max(widgets::text_width(ui, &c.header(lang)) + 20.0)
        })
        .collect();
    let total: f32 = widths.iter().sum();
    let h = row_height();
    egui::Frame::new()
        .stroke(egui::Stroke::new(2.0, BORDER))
        .inner_margin(2)
        .show(ui, |ui| {
            ScrollArea::horizontal()
                .id_salt(("ph_loads", si, ai))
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
                        ui.painter()
                            .rect_filled(rr, 0.0, if row % 2 == 1 { ALT_ROW } else { BG });
                        let mut x = rr.left();
                        for (col, w) in LOAD_COLUMNS.iter().zip(&widths) {
                            let r = Rect::from_min_size(egui::pos2(x, rr.top()), Vec2::new(*w, h));
                            x += w;
                            let cell = load_cell(load, row, *col, lang);
                            let key = EditKey::StageLoad(si, ai, row, *col);
                            let edit = |out: &mut Vec<Msg>, t: &str| {
                                commit(
                                    out,
                                    key,
                                    t,
                                    ph::edit_load(m, si, ai, row, *col, t, lang),
                                    lang,
                                )
                            };
                            if !cell.editable || *col == LoadCol::Index {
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
                                    edit(out, &v);
                                }
                            } else {
                                let (t, _) = edit_field(
                                    ui,
                                    st,
                                    key,
                                    &cell.text,
                                    Some(r),
                                    r.width(),
                                    Look::Flat,
                                    col.is_numeric(),
                                );
                                if let Some(t) = t {
                                    edit(out, &t);
                                }
                            }
                        }
                    }
                });
        });
}
