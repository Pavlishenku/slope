use eframe::egui::{self, Grid, RichText, Ui};
use slope::{Level, Search3d, Surface3d};

use crate::core::i18n::{tr, Key};
use crate::core::journal::diagnostic_text;
use crate::core::project::Project;
use crate::core::three_d_form::{self as f3, EndsKind, SearchKind, METHODS_3D};
use crate::core::view::{fs_step, method_name};
use crate::core::view3d::Colouring;

use super::fields::{choice, edit_field, Look};
use super::state::{EditKey, Msg, UiState, ViewMode};
use super::theme::{self, MUTED, ORANGE, TEXT_SOFT, YELLOW};
use super::widgets::muted;

fn push(out: &mut Vec<Msg>, e: Option<crate::core::project::StudyEdit>) {
    if let Some(e) = e {
        out.push(Msg::Study(e));
    }
}

fn wrapped(ui: &mut Ui, text: &str, colour: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
}

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let mut on = p.setting_3d().is_some();
    if ui.checkbox(&mut on, tr(lang, Key::ThreeDEnable)).changed() {
        push(out, f3::set_enabled(p, on));
    }
    let Some(t) = p.setting_3d() else {
        ui.add_space(4.0);
        wrapped(ui, tr(lang, Key::ThreeDOff), MUTED);
        return;
    };
    let w = (ui.available_width() - 130.0).max(80.0);

    ui.add_space(6.0);
    Grid::new("view3d_form")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr(lang, Key::ThreeDView)).color(TEXT_SOFT));
            let names: Vec<String> = ViewMode::ALL
                .iter()
                .map(|m| m.label(lang).to_string())
                .collect();
            if let Some(v) = choice(ui, "view3d_mode", st.view_mode.label(lang), &names, w) {
                if let Some(i) = names.iter().position(|n| *n == v) {
                    st.view_mode = ViewMode::ALL[i];
                }
            }
            ui.end_row();
            ui.label(RichText::new(tr(lang, Key::ThreeDColour)).color(TEXT_SOFT));
            let all = [Colouring::Normal, Colouring::Shear];
            let names: Vec<String> = all.iter().map(|c| c.label(lang).to_string()).collect();
            if let Some(v) = choice(ui, "view3d_colour", st.colouring.label(lang), &names, w) {
                if let Some(i) = names.iter().position(|n| *n == v) {
                    st.colouring = all[i];
                }
            }
            ui.end_row();
        });
    if st.view_mode == ViewMode::Axonometric {
        wrapped(ui, tr(lang, Key::ThreeDHint), MUTED);
    }

    ui.add_space(8.0);
    muted(ui, tr(lang, Key::ThreeDResults));
    match (p.report_3d(), st.situation_id(p)) {
        (Some(r), Some(sit)) => {
            let rows = f3::rows(r, sit, lang);
            Grid::new("rows3d")
                .num_columns(4)
                .striped(true)
                .spacing([10.0, 2.0])
                .show(ui, |ui| {
                    for k in [
                        Key::ColMethod,
                        Key::ColFs,
                        Key::ColFsRequired,
                        Key::ColRatio,
                    ] {
                        ui.label(RichText::new(tr(lang, k)).color(MUTED));
                    }
                    ui.end_row();
                    for row in &rows {
                        let shown = st.method_result_3d(p).map(|m| m.method) == Some(row.method);
                        let name = egui::Button::new(RichText::new(&row.name).color(if shown {
                            ORANGE
                        } else {
                            TEXT_SOFT
                        }))
                        .frame(false);
                        if ui.add(name).clicked() {
                            st.method_3d = Some(row.method);
                        }
                        ui.label(RichText::new(&row.fs).color(TEXT_SOFT));
                        ui.label(RichText::new(&row.required).color(TEXT_SOFT));
                        let (text, colour) = match row.ratio {
                            Some(q) => (
                                crate::core::format::format_number(q, lang),
                                theme::c(fs_step(q, 1.0).colour()),
                            ),
                            None => ("—".to_string(), MUTED),
                        };
                        ui.label(RichText::new(text).color(colour));
                        ui.end_row();
                    }
                });
            if let Some(row) = rows
                .iter()
                .find(|r| Some(r.method) == st.method_result_3d(p).map(|m| m.method))
            {
                wrapped(ui, &row.valid, MUTED);
            }
            if let Some(c) = st.method_result_3d(p).and_then(|m| m.critical.as_ref()) {
                ui.add_space(6.0);
                muted(ui, tr(lang, Key::ThreeDCritical));
                Grid::new("critical3d")
                    .num_columns(2)
                    .spacing([12.0, 2.0])
                    .show(ui, |ui| {
                        for (label, value) in f3::critical_lines(c, lang) {
                            ui.label(RichText::new(label).color(TEXT_SOFT));
                            ui.label(RichText::new(value).color(TEXT_SOFT));
                            ui.end_row();
                        }
                    });
            }
        }
        _ => wrapped(ui, tr(lang, Key::ThreeDNoResult), MUTED),
    }

    ui.add_space(8.0);
    muted(ui, tr(lang, Key::ThreeDMethods));
    ui.horizontal_wrapped(|ui| {
        for m in METHODS_3D {
            let mut on = t.calculation.methods.contains(&m);
            if ui.checkbox(&mut on, method_name(m, lang)).changed() {
                push(out, f3::set_method(p, m, on));
            }
        }
    });
    ui.add_space(4.0);
    muted(ui, tr(lang, Key::ThreeDSettings));
    Grid::new("form3d")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr(lang, Key::ThreeDSearch)).color(TEXT_SOFT));
            let kind = SearchKind::of(&t.calculation.search);
            if let Some(v) = choice(
                ui,
                "search3d",
                kind.label(lang),
                &f3::search_choices(lang),
                w,
            ) {
                if let Some(k) = SearchKind::ALL.iter().find(|k| k.label(lang) == v) {
                    push(out, f3::set_search_kind(p, *k));
                }
            }
            ui.end_row();
            if let Search3d::Surface {
                surface: Surface3d::Cylinder { ends, .. },
            } = &t.calculation.search
            {
                ui.label(RichText::new(tr(lang, Key::ThreeDEnds)).color(TEXT_SOFT));
                let cur = EndsKind::of(ends);
                if let Some(v) = choice(ui, "ends3d", cur.label(lang), &f3::ends_choices(lang), w) {
                    if let Some(k) = EndsKind::ALL.iter().find(|k| k.label(lang) == v) {
                        push(out, f3::set_ends(p, *k));
                    }
                }
                ui.end_row();
            }
            for f in f3::fields(t) {
                ui.label(RichText::new(f.label(lang)).color(TEXT_SOFT));
                let key = EditKey::ThreeD(f);
                let cur = f3::text(t, f, lang);
                let (txt, _) = edit_field(ui, st, key, &cur, None, w, Look::Boxed, false);
                if let Some(txt) = txt {
                    match f3::set(p, f, &txt) {
                        Ok(Some(e)) => out.push(Msg::StudyFrom(e, key, txt)),
                        Ok(None) => {}
                        Err(e) => out.push(Msg::Refused(key, txt, e.message(lang))),
                    }
                }
                ui.end_row();
            }
        });
    if let Search3d::EllipsoidGrid { refine, .. } = &t.calculation.search {
        let mut on = *refine;
        if ui.checkbox(&mut on, tr(lang, Key::ThreeDRefine)).changed() {
            push(out, f3::set_refine(p, on));
        }
    }

    ui.add_space(8.0);
    muted(ui, tr(lang, Key::ThreeDCheck));
    let diags = f3::diagnostics(p);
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
