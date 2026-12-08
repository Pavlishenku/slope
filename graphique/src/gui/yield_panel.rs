use eframe::egui::{self, Grid, RichText, Ui};
use slope::{Level, Mechanism, MechanismKind};

use crate::core::i18n::{tr, Key};
use crate::core::journal::diagnostic_text;
use crate::core::palette_commands::Action;
use crate::core::project::Project;
use crate::core::view::{fs_step, method_name};
use crate::core::yield_form::{self as yf, StartKind};

use super::fields::{choice, edit_field, Look};
use super::state::{EditKey, Msg, UiState};
use super::theme::{self, MUTED, ORANGE, TEXT, TEXT_SOFT, YELLOW};
use super::widgets::{button, muted};

fn push(out: &mut Vec<Msg>, c: Option<crate::core::commands::Command>) {
    if let Some(c) = c {
        out.push(Msg::Execute(c, false));
    }
}

fn wrapped(ui: &mut Ui, text: &str, colour: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
}

fn pairs(ui: &mut Ui, id: &str, rows: Vec<(String, String)>) {
    let col = (ui.available_width() * 0.55).max(60.0);
    Grid::new(id)
        .num_columns(2)
        .spacing([12.0, 2.0])
        .max_col_width(col)
        .show(ui, |ui| {
            for (a, b) in rows {
                wrapped(ui, &a, TEXT_SOFT);
                wrapped(ui, &b, TEXT_SOFT);
                ui.end_row();
            }
        });
}

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let m = p.model();
    let mut on = m.yield_design.is_some();
    if ui.checkbox(&mut on, tr(lang, Key::YieldEnable)).changed() {
        push(out, yf::set_enabled(m, on));
    }
    let Some(y) = &m.yield_design else {
        ui.add_space(4.0);
        wrapped(ui, tr(lang, Key::YieldOff), MUTED);
        return;
    };
    ui.add_space(4.0);
    if button(ui, &Action::RunYield.label(lang)).clicked() {
        out.push(Msg::Action(Action::RunYield));
    }

    ui.add_space(6.0);
    muted(ui, tr(lang, Key::YieldResults));
    match (p.yield_report(), st.situation_id(p)) {
        (Some(r), Some(sit)) => {
            let rows = yf::rows(r, sit, lang);
            st.mechanism = st.mechanism.min(rows.len().saturating_sub(1));
            Grid::new("yield_rows")
                .num_columns(3)
                .striped(true)
                .spacing([10.0, 2.0])
                .show(ui, |ui| {
                    for k in [Key::ColName, Key::ColFs, Key::ColRatio] {
                        ui.label(RichText::new(tr(lang, k)).color(MUTED));
                    }
                    ui.end_row();
                    for (i, row) in rows.iter().enumerate() {
                        let colour = if i == st.mechanism { ORANGE } else { TEXT_SOFT };
                        let name =
                            egui::Button::new(RichText::new(&row.name).color(colour)).frame(false);
                        if ui.add(name).clicked() {
                            st.mechanism = i;
                        }
                        ui.label(RichText::new(&row.fs).color(TEXT_SOFT));
                        let (text, c) = match row.ratio {
                            Some(q) => (
                                crate::core::format::format_number(q, lang),
                                theme::c(fs_step(q, 1.0).colour()),
                            ),
                            None => ("—".to_string(), MUTED),
                        };
                        ui.label(RichText::new(text).color(c));
                        ui.end_row();
                    }
                });
            if let Some(row) = rows.get(st.mechanism) {
                wrapped(ui, &row.counts, MUTED);
            }
            if let Some(c) = st.yield_critical(p) {
                ui.add_space(6.0);
                muted(ui, tr(lang, Key::YieldCritical));
                pairs(ui, "yield_critical", yf::critical_lines(c, lang));
                ui.add_space(4.0);
                wrapped(ui, yf::work_heading(c, lang), MUTED);
                pairs(ui, "yield_work", yf::work_lines(&c.work, lang));
            }
        }
        _ => wrapped(ui, tr(lang, Key::YieldNoResult), MUTED),
    }

    let w = (ui.available_width() - 130.0).max(80.0);
    let critical = st.method_result(p).and_then(|r| r.critical.as_ref());
    for (i, mech) in y.mechanisms.iter().enumerate() {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let kind = yf::kind_of(mech);
            ui.label(RichText::new(yf::mechanism_title(i, kind, lang)).color(TEXT));
            if y.mechanisms.len() > 1 && button(ui, tr(lang, Key::BtnDelete)).clicked() {
                push(out, yf::remove_mechanism(m, i));
            }
        });
        Grid::new(("yield_mech", i))
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                if let Mechanism::MultiWedge { start, method, .. } = mech {
                    ui.label(RichText::new(tr(lang, Key::YieldStart)).color(MUTED));
                    let cur = StartKind::of(start).label(lang);
                    if let Some(v) =
                        choice(ui, ("yield_start", i), cur, &yf::start_choices(lang), w)
                    {
                        if let Some(k) = StartKind::ALL.iter().find(|k| k.label(lang) == v) {
                            match yf::set_start(m, i, *k, critical) {
                                Some(c) => out.push(Msg::Execute(c, false)),
                                None if *k == StartKind::Polyline => {
                                    out.push(Msg::Status(tr(lang, Key::YieldNoCritical).into()))
                                }
                                None => {}
                            }
                        }
                    }
                    ui.end_row();
                    if StartKind::of(start) == StartKind::Search {
                        ui.label(RichText::new(tr(lang, Key::YieldMethod)).color(MUTED));
                        let cur = method_name(*method, lang);
                        if let Some(v) =
                            choice(ui, ("yield_method", i), cur, &yf::method_choices(lang), w)
                        {
                            match yf::set_method(m, i, &v, lang) {
                                Ok(c) => push(out, c),
                                Err(e) => out.push(Msg::Status(e.message(lang))),
                            }
                        }
                        ui.end_row();
                    }
                }
                for f in yf::fields(mech) {
                    ui.label(RichText::new(f.label(lang)).color(MUTED));
                    let key = EditKey::Yield(i, f);
                    let cur = yf::text(mech, f, lang);
                    let (t, _) = edit_field(ui, st, key, &cur, None, w, Look::Boxed, false);
                    if let Some(t) = t {
                        match yf::set_field(m, i, f, &t, lang) {
                            Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, t)),
                            Ok(None) => {}
                            Err(e) => out.push(Msg::Refused(key, t, e.message(lang))),
                        }
                    }
                    ui.end_row();
                }
            });
        let (mut flag, label) = match mech {
            Mechanism::LogSpiral { refine, .. } => (*refine, Key::YieldRefine),
            Mechanism::MultiWedge { optimise, .. } => (*optimise, Key::YieldOptimise),
        };
        if ui.checkbox(&mut flag, tr(lang, label)).changed() {
            push(out, yf::set_refine(m, i, flag));
        }
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if button(ui, tr(lang, Key::YieldAddSpiral)).clicked() {
            push(out, yf::add_mechanism(m, MechanismKind::LogSpiral));
        }
        if button(ui, tr(lang, Key::YieldAddWedge)).clicked() {
            push(out, yf::add_mechanism(m, MechanismKind::MultiWedge));
        }
    });

    ui.add_space(8.0);
    muted(ui, tr(lang, Key::YieldCheck));
    let diags = yf::diagnostics(m);
    if diags.is_empty() {
        wrapped(ui, tr(lang, Key::ThreeDCheckOk), MUTED);
    }
    for d in &diags {
        let colour = match d.level {
            Level::Error => ORANGE,
            Level::Warning => YELLOW,
            Level::Info => MUTED,
        };
        wrapped(ui, &diagnostic_text(d, lang), colour);
    }
}
