use eframe::egui::{self, Grid, RichText, Ui};

use crate::core::crack::{self, CrackMode};
use crate::core::drawdown::{self, SoilCol, PROCEDURES};
use crate::core::i18n::{tr, trf, Key};
use crate::core::pile_form::{self as pf, PileField};
use crate::core::project::Project;
use crate::core::situation_form::{self as sit_f, CodeField};
use crate::core::strength_form::{self as sf, Field as SField, Law};

use super::dialogs::FileTask;
use super::fields::{choice, edit_field, Look};
use super::state::{EditKey, Msg, UiState};
use super::theme::{MUTED, TEXT};
use super::widgets::muted;

pub fn crack_form(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>, width: f32) {
    let lang = st.lang;
    let m = p.model();
    ui.add_space(10.0);
    ui.label(RichText::new(tr(lang, Key::CrackHeading)).color(TEXT));
    ui.add(egui::Label::new(RichText::new(tr(lang, Key::CrackHint)).color(MUTED)).wrap());
    ui.add_space(4.0);
    Grid::new("crack_form")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr(lang, Key::CrackMode)).color(MUTED));
            let names: Vec<String> = CrackMode::ALL
                .iter()
                .map(|k| k.label(lang).to_string())
                .collect();
            let cur = CrackMode::of(m).label(lang);
            if let Some(v) = choice(ui, "crack_mode", cur, &names, width - 12.0) {
                if let Some(i) = names.iter().position(|n| *n == v) {
                    if let Some(c) = crack::set_mode(m, CrackMode::ALL[i]) {
                        out.push(Msg::Execute(c, false));
                    }
                }
            }
            ui.end_row();
            for f in crack::fields(m) {
                ui.label(RichText::new(f.label(lang)).color(MUTED));
                let key = EditKey::Crack(f);
                let cur = crack::get(m, f, lang);
                let (t, _) = edit_field(ui, st, key, &cur, None, width, Look::Boxed, false);
                if let Some(t) = t {
                    match crack::set(m, f, &t) {
                        Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, t)),
                        Ok(None) => {}
                        Err(e) => out.push(Msg::Refused(key, t, e.message(lang))),
                    }
                }
                ui.end_row();
            }
        });
}

pub fn drawdown_form(
    ui: &mut Ui,
    p: &Project,
    st: &mut UiState,
    out: &mut Vec<Msg>,
    sit: u32,
    width: f32,
) {
    let lang = st.lang;
    let m = p.model();
    ui.add_space(10.0);
    ui.label(RichText::new(tr(lang, Key::DrawdownHeading)).color(TEXT));
    ui.add_space(2.0);
    let mut on = drawdown::drawdown(m, sit).is_some();
    if m.water_lines.is_empty() && !on {
        ui.add(egui::Label::new(RichText::new(tr(lang, Key::DrawdownNoLine)).color(MUTED)).wrap());
        return;
    }
    if ui
        .checkbox(&mut on, tr(lang, Key::DrawdownEnabled))
        .changed()
    {
        if let Some(c) = drawdown::set_enabled(m, sit, on) {
            out.push(Msg::Execute(c, false));
        }
    }
    let Some(d) = drawdown::drawdown(m, sit) else {
        return;
    };
    ui.add_space(4.0);
    Grid::new(("drawdown_form", sit))
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr(lang, Key::DrawdownBefore)).color(MUTED));
            let opts = drawdown::before_choices(m);
            let cur = drawdown::before_text(m, sit);
            if let Some(v) = choice(ui, ("dd_before", sit), &cur, &opts, width - 12.0) {
                match drawdown::set_before(m, sit, &v) {
                    Ok(Some(c)) => out.push(Msg::Execute(c, false)),
                    Ok(None) => {}
                    Err(e) => out.push(Msg::Status(e.message(lang))),
                }
            }
            ui.end_row();
            ui.label(RichText::new(tr(lang, Key::DrawdownProcedure)).color(MUTED));
            let names: Vec<String> = PROCEDURES
                .iter()
                .map(|x| drawdown::procedure_label(*x, lang).to_string())
                .collect();
            let cur = drawdown::procedure_label(d.procedure, lang);
            if let Some(v) = choice(ui, ("dd_proc", sit), cur, &names, width - 12.0) {
                if let Some(i) = names.iter().position(|n| *n == v) {
                    if let Some(c) = drawdown::set_procedure(m, sit, PROCEDURES[i]) {
                        out.push(Msg::Execute(c, false));
                    }
                }
            }
            ui.end_row();
        });
    ui.add_space(6.0);
    muted(ui, tr(lang, Key::DrawdownSoils));
    let cw = ((width + 100.0) / 2.0 - 30.0).max(50.0);
    Grid::new(("drawdown_soils", sit))
        .num_columns(3)
        .spacing([6.0, 4.0])
        .show(ui, |ui| {
            ui.label("");
            for col in SoilCol::ALL {
                ui.label(RichText::new(col.header(lang)).color(MUTED));
            }
            ui.end_row();
            for row in drawdown::soil_rows(m, sit, lang) {
                let mut listed = row.listed;
                if row.drained {
                    if ui.checkbox(&mut listed, &row.name).changed() {
                        if let Some(c) = drawdown::set_soil_listed(m, sit, row.soil, listed) {
                            out.push(Msg::Execute(c, false));
                        }
                    }
                } else {
                    let t = trf(lang, Key::DrawdownUndrainedSoil, &[&row.name]);
                    ui.label(RichText::new(t).color(MUTED));
                }
                for (col, cell) in SoilCol::ALL.into_iter().zip(&row.cells) {
                    if !cell.editable {
                        ui.label(RichText::new(&cell.text).color(MUTED));
                        continue;
                    }
                    let key = EditKey::Drawdown(sit, row.soil, col);
                    let (t, _) = edit_field(ui, st, key, &cell.text, None, cw, Look::Boxed, true);
                    if let Some(t) = t {
                        match drawdown::set_soil_value(m, sit, row.soil, col, &t) {
                            Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, t)),
                            Ok(None) => {}
                            Err(e) => out.push(Msg::Refused(key, t, e.message(lang))),
                        }
                    }
                }
                ui.end_row();
            }
        });
}

pub fn strength_form(
    ui: &mut Ui,
    p: &Project,
    st: &mut UiState,
    out: &mut Vec<Msg>,
    soil: u32,
    width: f32,
) {
    let lang = st.lang;
    let m = p.model();
    let Some(s) = m.soil(soil) else {
        return;
    };
    ui.add_space(10.0);
    ui.label(RichText::new(tr(lang, Key::LawStrength)).color(TEXT));
    ui.add_space(2.0);
    Grid::new(("strength_form", soil))
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr(lang, Key::LawLaw)).color(MUTED));
            let names = sf::law_choices(lang);
            let cur = Law::of(&s.strength).label(lang);
            if let Some(v) = choice(ui, ("law", soil), cur, &names, width - 12.0) {
                if let Some(i) = names.iter().position(|n| *n == v) {
                    if let Some(c) = sf::set_law(m, soil, Law::ALL[i]) {
                        out.push(Msg::Execute(c, false));
                    }
                }
            }
            ui.end_row();
            for f in sf::fields(&s.strength) {
                if matches!(f, SField::C | SField::Phi | SField::Cu) {
                    continue;
                }
                ui.label(RichText::new(f.label(lang)).color(MUTED));
                let key = EditKey::Strength(soil, f);
                let cur = sf::text(&s.strength, f, lang);
                let picked = if f.is_choice() {
                    choice(ui, key, &cur, &sf::undrained_choices(lang), width - 12.0)
                } else {
                    edit_field(ui, st, key, &cur, None, width, Look::Boxed, false).0
                };
                if let Some(t) = picked {
                    match sf::set_field(m, soil, f, &t, lang) {
                        Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, t)),
                        Ok(None) => {}
                        Err(e) => out.push(Msg::Refused(key, t, e.message(lang))),
                    }
                }
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (p.stamp(), soil).hash(&mut h);
        h.finish()
    };
    super::plot_view::plot(ui, st, "strength_plot", key, 340.0, 0.7, |size| {
        sf::strength_plot(s, size, lang)
    });
}

fn commit<E>(
    out: &mut Vec<Msg>,
    key: EditKey,
    text: String,
    res: Result<Option<crate::core::commands::Command>, E>,
    message: impl Fn(&E) -> String,
) {
    match res {
        Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, text)),
        Ok(None) => {}
        Err(e) => out.push(Msg::Refused(key, text, message(&e))),
    }
}

pub fn situation_form(
    ui: &mut Ui,
    p: &Project,
    st: &mut UiState,
    out: &mut Vec<Msg>,
    id: u32,
    width: f32,
) {
    let lang = st.lang;
    let m = p.model();
    let Some(s) = m.situation(id) else {
        return;
    };

    if !m.pore_grids.is_empty() || s.water.grid.is_some() {
        ui.add_space(10.0);
        Grid::new(("sit_grid", id))
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label(RichText::new(tr(lang, Key::SitGrid)).color(MUTED));
                let opts = sit_f::grid_choices(m);
                let cur = sit_f::grid_text_of(m, s);
                if let Some(v) = choice(ui, ("sit_grid_c", id), &cur, &opts, width - 12.0) {
                    match sit_f::set_grid(m, id, &v) {
                        Ok(Some(c)) => out.push(Msg::Execute(c, false)),
                        Ok(None) => {}
                        Err(e) => out.push(Msg::Status(e.message(lang))),
                    }
                }
                ui.end_row();
            });
    }

    ui.add_space(10.0);
    ui.label(RichText::new(tr(lang, Key::CodeHeading)).color(TEXT));
    let mut on = s.seismic_code.is_some();
    if ui.checkbox(&mut on, tr(lang, Key::CodeEnabled)).changed() {
        if let Some(c) = sit_f::set_code_enabled(m, id, on) {
            out.push(Msg::Execute(c, false));
        }
    }
    if s.seismic_code.is_some() {
        Grid::new(("sit_code", id))
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for f in CodeField::ALL {
                    ui.label(RichText::new(f.label(lang)).color(MUTED));
                    let key = EditKey::Code(id, f);
                    let cur = sit_f::code_text(s, f, lang);
                    let (t, _) = edit_field(ui, st, key, &cur, None, width, Look::Boxed, false);
                    if let Some(t) = t {
                        let r = sit_f::set_code_field(m, id, f, &t);
                        commit(out, key, t, r, |e| e.message(lang));
                    }
                    ui.end_row();
                }
            });
        if let Some(k) = sit_f::code_coefficients(s, lang) {
            muted(ui, &k);
        }
    }

    ui.add_space(10.0);
    ui.label(RichText::new(tr(lang, Key::NewmarkHeading)).color(TEXT));
    let mut on = s.newmark.is_some();
    if ui
        .checkbox(&mut on, tr(lang, Key::NewmarkEnabled))
        .changed()
    {
        if let Some(c) = sit_f::set_newmark_enabled(m, id, on) {
            out.push(Msg::Execute(c, false));
        }
    }
    if let Some(n) = s.newmark.as_deref() {
        Grid::new(("sit_newmark", id))
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for f in sit_f::newmark_fields(n) {
                    ui.label(RichText::new(f.label(lang)).color(MUTED));
                    let key = EditKey::Newmark(id, f);
                    let cur = sit_f::newmark_text(n, f, lang);
                    let picked = match f {
                        sit_f::NewmarkField::Method => {
                            choice(ui, key, &cur, &sit_f::method_choices(lang), width - 12.0)
                        }
                        sit_f::NewmarkField::Motion => {
                            choice(ui, key, &cur, &sit_f::motion_choices(lang), width - 12.0)
                        }
                        sit_f::NewmarkField::Record => {
                            ui.add(egui::Label::new(RichText::new(&cur).color(MUTED)).wrap());
                            None
                        }
                        _ => edit_field(ui, st, key, &cur, None, width, Look::Boxed, false).0,
                    };
                    if let Some(t) = picked {
                        let r = sit_f::set_newmark_field(m, id, f, &t, lang);
                        commit(out, key, t, r, |e| e.message(lang));
                    }
                    ui.end_row();
                }
            });

        Grid::new(("sit_newmark_surface", id))
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label(RichText::new(tr(lang, Key::NewmarkSurface)).color(MUTED));
                let kind = sit_f::SurfaceKind::of(n);
                let opts = sit_f::surface_choices(lang);
                if let Some(v) = choice(
                    ui,
                    ("nm_surface", id),
                    kind.label(lang),
                    &opts,
                    width - 12.0,
                ) {
                    if let Some(k) = sit_f::SurfaceKind::ALL.iter().find(|k| k.label(lang) == v) {
                        let critical = st.method_result(p).and_then(|r| r.critical.as_ref());
                        if let Some(c) = sit_f::set_newmark_surface(m, id, *k, critical) {
                            out.push(Msg::Execute(c, false));
                        }
                    }
                }
                ui.end_row();
                for f in sit_f::surface_fields(n) {
                    ui.label(RichText::new(f.label(lang)).color(MUTED));
                    let key = EditKey::NewmarkSurface(id, f);
                    let cur = sit_f::surface_text(n, f, lang);
                    let (t, _) = edit_field(ui, st, key, &cur, None, width, Look::Boxed, false);
                    if let Some(t) = t {
                        let r = sit_f::set_surface_field(m, id, f, &t);
                        commit(out, key, t, r, |e| e.message(lang));
                    }
                    ui.end_row();
                }
            });
        if n.surface.is_none() {
            muted(ui, tr(lang, Key::NewmarkSurfaceCritical));
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr(lang, Key::NewmarkImport)).clicked() {
            out.push(Msg::OpenFile(FileTask::ImportAccelerogram));
        }
        ui.checkbox(&mut st.acc_in_g, tr(lang, Key::NewmarkInG));
    });

    let soils = sit_f::water_soils(m);
    if soils.is_empty() {
        return;
    }
    ui.add_space(10.0);
    ui.label(RichText::new(tr(lang, Key::SoilWaterHeading)).color(TEXT));
    let opts = sit_f::condition_choices(m, lang);
    Grid::new(("sit_soil_water", id))
        .num_columns(3)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for soil in soils {
                let name = m
                    .soil(soil)
                    .map_or_else(|| soil.to_string(), |x| format!("{soil} {}", x.name));
                ui.label(RichText::new(name).color(MUTED));
                let c = sit_f::soil_condition(s, soil);
                let cur = sit_f::condition_text(m, c, lang);
                if let Some(v) = choice(ui, ("soil_water", id, soil), &cur, &opts, width - 12.0) {
                    match sit_f::set_soil_condition(m, id, soil, &v, lang) {
                        Ok(Some(c)) => out.push(Msg::Execute(c, false)),
                        Ok(None) => {}
                        Err(e) => out.push(Msg::Status(e.message(lang))),
                    }
                }
                if matches!(c, Some(slope::PoreCondition::Ru { .. })) {
                    let key = EditKey::SoilRu(id, soil);
                    let cur = sit_f::ru_text(s, soil, lang);
                    let (t, _) = edit_field(ui, st, key, &cur, None, 48.0, Look::Boxed, true);
                    if let Some(t) = t {
                        let r = sit_f::set_soil_ru(m, id, soil, &t);
                        commit(out, key, t, r, |e| e.message(lang));
                    }
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
        });
}

pub fn pile_form(
    ui: &mut Ui,
    p: &Project,
    st: &mut UiState,
    out: &mut Vec<Msg>,
    id: u32,
    width: f32,
) {
    let lang = st.lang;
    let m = p.model();
    let Some(sp) = pf::soil_pressure(m, id) else {
        return;
    };
    ui.add_space(10.0);
    let mut on = sp.is_some();
    if ui
        .checkbox(&mut on, tr(lang, Key::PileSoilPressure))
        .changed()
    {
        if let Some(c) = pf::set_enabled(m, id, on) {
            out.push(Msg::Execute(c, false));
        }
    }
    let Some(sp) = sp else {
        return;
    };
    Grid::new(("pile_form", id))
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for f in PileField::ALL {
                ui.label(RichText::new(f.label(lang)).color(MUTED));
                let key = EditKey::Pile(id, f);
                let cur = pf::text(&sp, f, lang);
                let picked = if f.is_choice() {
                    choice(ui, key, &cur, &pf::yes_no(lang), width - 12.0)
                } else {
                    edit_field(ui, st, key, &cur, None, width, Look::Boxed, false).0
                };
                if let Some(t) = picked {
                    let r = pf::set_field(m, id, f, &t, lang);
                    commit(out, key, t, r, |e| e.message(lang));
                }
                ui.end_row();
            }
        });
}
