use eframe::egui::{self, Grid, Rect, RichText, ScrollArea, Sense, Ui, Vec2};
use slope::{InterSliceFunction, Method};

use crate::core::calc_form::{self, RadiiKind, SearchKind, METHODS};
use crate::core::commands::Command;
use crate::core::crack;
use crate::core::drawdown;
use crate::core::i18n::{tr, trf, Key};
use crate::core::project::Project;
use crate::core::results_view::{info_line, method_rows};
use crate::core::view::{method_name, situation_label};

use super::fields::{choice, edit_field, Look};
use super::state::{EditKey, Msg, RightTab, UiState};
use super::theme::{self, MUTED, TEXT_SOFT};
use super::widgets::{cell_text, header_cell, muted, row_height, tab_bar};

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    const TABS: [RightTab; 6] = [
        RightTab::Results,
        RightTab::Calculation,
        RightTab::Stages,
        RightTab::Reliability,
        RightTab::ThreeD,
        RightTab::Yield,
    ];
    let labels: Vec<String> = [
        Key::PanelResults,
        Key::PanelCalc,
        Key::PanelStages,
        Key::PanelReliability,
        Key::Panel3d,
        Key::PanelYield,
    ]
    .iter()
    .map(|k| tr(lang, *k).to_string())
    .collect();
    let sel = TABS.iter().position(|t| *t == st.right_tab).unwrap_or(0);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(4.0);
        if let Some(i) = tab_bar(ui, &labels, sel) {
            st.right_tab = TABS[i];
        }
    });
    ui.add_space(6.0);
    ScrollArea::vertical()
        .id_salt("right")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(8, 2))
                .show(ui, |ui| match st.right_tab {
                    RightTab::Results => results(ui, p, st),
                    RightTab::Calculation => calculation(ui, p, st, out),
                    RightTab::Stages => super::reliability_panel::stages(ui, p, st, out),
                    RightTab::Reliability => super::reliability_panel::reliability(ui, p, st, out),
                    RightTab::ThreeD => super::three_d_panel::show(ui, p, st, out),
                    RightTab::Yield => super::yield_panel::show(ui, p, st, out),
                });
        });
}

fn results(ui: &mut Ui, p: &Project, st: &mut UiState) {
    let lang = st.lang;
    let m = p.model();
    let w = (ui.available_width() - 90.0).max(80.0);
    Grid::new("results_form")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr(lang, Key::ResState)).color(TEXT_SOFT));
            let names: Vec<String> = m
                .situations
                .iter()
                .map(|s| format!("{} — {}", s.id, situation_label(s, lang)))
                .collect();
            let cur = st
                .situation_id(p)
                .and_then(|id| m.situations.iter().position(|s| s.id == id))
                .and_then(|i| names.get(i).cloned())
                .unwrap_or_default();
            if let Some(v) = choice(ui, "res_situation", &cur, &names, w) {
                if let Some(i) = names.iter().position(|n| *n == v) {
                    st.situation = Some(m.situations[i].id);
                }
            }
            ui.end_row();
            ui.label(RichText::new(tr(lang, Key::ResMethod)).color(TEXT_SOFT));
            let methods: Vec<Method> = match p.results().and_then(|r| {
                st.situation_id(p)
                    .and_then(|s| r.situations.iter().find(|x| x.situation == s))
            }) {
                Some(sr) => sr.methods.iter().map(|x| x.method).collect(),
                None => m.calculation.methods.clone(),
            };
            let mnames: Vec<String> = methods
                .iter()
                .map(|x| method_name(*x, lang).to_string())
                .collect();
            let shown = st
                .method_result(p)
                .map(|r| r.method)
                .or(st.method)
                .or_else(|| methods.first().copied());
            let cur = shown
                .map(|x| method_name(x, lang).to_string())
                .unwrap_or_default();
            if let Some(v) = choice(ui, "res_method", &cur, &mnames, w) {
                if let Some(i) = mnames.iter().position(|n| *n == v) {
                    st.method = Some(methods[i]);
                }
            }
            ui.end_row();
        });
    ui.add_space(8.0);
    muted(ui, tr(lang, Key::ResDisplay));
    ui.checkbox(&mut st.show_map, tr(lang, Key::ActFsMap));
    ui.checkbox(&mut st.show_slices, tr(lang, Key::ActSlices));
    ui.checkbox(&mut st.show_trials, tr(lang, Key::ActTrials));
    ui.add_space(10.0);
    muted(ui, tr(lang, Key::ResFsByMethod));
    ui.add_space(2.0);

    let rows = match (p.results(), st.situation_id(p)) {
        (Some(r), Some(s)) => method_rows(r, s, lang),
        _ => Vec::new(),
    };
    let total = ui.available_width().min(320.0);
    let widths = [total * 0.34, total * 0.2, total * 0.24, total * 0.22];
    let heads = [
        tr(lang, Key::ColMethod),
        tr(lang, Key::ColFs),
        tr(lang, Key::ColFsRequired),
        tr(lang, Key::ColRatio),
    ];
    let h = row_height();
    egui::Frame::new()
        .stroke(theme::border())
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (hr, _) = ui.allocate_exact_size(Vec2::new(total - 4.0, h), Sense::hover());
            let mut x = hr.left();
            for (i, (t, wd)) in heads.iter().zip(widths).enumerate() {
                let r = Rect::from_min_size(egui::pos2(x, hr.top()), Vec2::new(wd - 1.0, h));
                header_cell(ui, r, t, i > 0);
                x += wd - 1.0;
            }
            for (k, row) in rows.iter().enumerate() {
                let (rr, _) = ui.allocate_exact_size(Vec2::new(total - 4.0, h), Sense::hover());
                if k % 2 == 1 {
                    ui.painter().rect_filled(rr, 0.0, theme::ALT_ROW);
                }
                let ratio_col = row.step.map_or(MUTED, |s| theme::c(s.colour()));
                let cells = [
                    (&row.name, TEXT_SOFT, false),
                    (&row.fs, TEXT_SOFT, true),
                    (&row.required, TEXT_SOFT, true),
                    (&row.ratio, ratio_col, true),
                ];
                let mut x = rr.left();
                for ((t, c, right), wd) in cells.into_iter().zip(widths) {
                    let r = Rect::from_min_size(egui::pos2(x, rr.top()), Vec2::new(wd - 1.0, h));
                    cell_text(ui, r, t, c, right);
                    x += wd - 1.0;
                }
            }
            if rows.is_empty() {
                ui.allocate_exact_size(Vec2::new(total - 4.0, h), Sense::hover());
            }
        });
    ui.add_space(6.0);
    let info = info_line(st.method_result(p), st.last_seconds, lang);
    ui.add(egui::Label::new(RichText::new(info).color(MUTED)).wrap());

    if let Some(n) = p
        .results()
        .zip(st.situation_id(p))
        .and_then(|(r, sit)| crate::core::newmark_view::result(r, sit))
    {
        ui.add_space(8.0);
        muted(ui, tr(lang, Key::NoteNewmark));
        Grid::new("newmark_rows")
            .num_columns(2)
            .spacing([12.0, 2.0])
            .show(ui, |ui| {
                for (label, value) in crate::core::newmark_view::rows(n, lang) {
                    ui.label(RichText::new(label).color(TEXT_SOFT));
                    ui.label(RichText::new(value).color(TEXT_SOFT));
                    ui.end_row();
                }
            });
        if let Some(h) = &n.history {
            ui.add_space(4.0);
            let key = p
                .stamp()
                .0
                .wrapping_add(p.stamp().1 << 40)
                .wrapping_mul(1_000_003)
                .wrapping_add(u64::from(st.situation_id(p).unwrap_or(0)));
            super::plot_view::plot(ui, st, "newmark_history", key, 340.0, 0.6, |size| {
                crate::core::newmark_view::history_plot(h, size, lang)
            });
        }
    }

    let (Some(r), Some(sit), Some(mr)) = (p.results(), st.situation_id(p), st.method_result(p))
    else {
        return;
    };
    if let Some(c) = mr.critical.as_ref().and_then(crack::crack_of) {
        ui.add_space(8.0);
        muted(ui, tr(lang, Key::CrackHeading));
        let text = crack::crack_text(&c, crack::crack_water(r, sit, mr.method), lang);
        ui.add(egui::Label::new(RichText::new(text).color(TEXT_SOFT)).wrap());
    }
    if let Some(pt) = mr.critical.as_ref().and_then(|cr| cr.perturbation) {
        ui.add_space(8.0);
        muted(ui, tr(lang, Key::ResPerturbation));
        let n = |v: f64| crate::core::format::format_number(v, lang);
        let text = trf(
            lang,
            Key::ResPerturbationValues,
            &[&n(pt.lambda), &n(pt.mu)],
        );
        ui.label(RichText::new(text).color(TEXT_SOFT));
    }
    if let Some(sg) = drawdown::stages(r, sit, mr.method) {
        ui.add_space(8.0);
        let proc_name = drawdown::procedure_label(sg.procedure, lang);
        let head = trf(lang, Key::ResStages, &[proc_name]);
        ui.add(egui::Label::new(RichText::new(head).color(MUTED)).wrap());
        Grid::new("stages")
            .num_columns(2)
            .spacing([12.0, 2.0])
            .show(ui, |ui| {
                for (label, value) in drawdown::stage_rows(&sg, lang) {
                    ui.label(RichText::new(label).color(TEXT_SOFT));
                    ui.label(RichText::new(value).color(TEXT_SOFT));
                    ui.end_row();
                }
            });
    }
}

fn calculation(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let m = p.model();
    calc_form(
        ui,
        st,
        m,
        &m.calculation,
        "calc",
        &EditKey::Calc,
        &|new| Command::set_calculation(m, new),
        out,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn calc_form(
    ui: &mut Ui,
    st: &mut UiState,
    m: &slope::Model,
    c: &slope::Calculation,
    salt: &str,
    key_of: &dyn Fn(calc_form::Field) -> EditKey,
    make: &dyn Fn(slope::Calculation) -> Option<Command>,
    out: &mut Vec<Msg>,
) {
    let lang = st.lang;
    let set = |out: &mut Vec<Msg>, new: slope::Calculation| {
        if let Some(cmd) = make(new) {
            out.push(Msg::Execute(cmd, false));
        }
    };
    muted(ui, tr(lang, Key::CalcMethods));
    for meth in METHODS {
        let mut on = c.methods.contains(&meth);
        if ui.checkbox(&mut on, method_name(meth, lang)).changed() {
            set(out, calc_form::toggle_method(c, meth));
        }
    }
    ui.add_space(8.0);
    let w = (ui.available_width() - 150.0).max(80.0);
    Grid::new((salt, "calc_form"))
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr(lang, Key::CalcSearch)).color(TEXT_SOFT));
            let kinds: Vec<String> = SearchKind::ALL
                .iter()
                .map(|k| k.label(lang).to_string())
                .collect();
            let cur = SearchKind::of(&c.search).label(lang);
            if let Some(v) = choice(ui, (salt, "calc_kind"), cur, &kinds, w) {
                if let Some(i) = kinds.iter().position(|n| *n == v) {
                    set(out, calc_form::set_search_kind(c, SearchKind::ALL[i], m));
                }
            }
            ui.end_row();
            if let Some(rk) = calc_form::radii_kind(c) {
                ui.label(RichText::new(tr(lang, Key::CalcRadii)).color(TEXT_SOFT));
                let kinds: Vec<String> = RadiiKind::ALL
                    .iter()
                    .map(|k| k.label(lang).to_string())
                    .collect();
                if let Some(v) = choice(ui, (salt, "calc_radii"), rk.label(lang), &kinds, w) {
                    if let Some(i) = kinds.iter().position(|n| *n == v) {
                        set(out, calc_form::set_radii_kind(c, RadiiKind::ALL[i], m));
                    }
                }
                ui.end_row();
            }
            for f in calc_form::fields(c) {
                ui.label(RichText::new(f.label(lang)).color(TEXT_SOFT));
                let cur = calc_form::get(c, f, lang);
                let key = key_of(f);
                let (t, _) = edit_field(ui, st, key, &cur, None, w, Look::Boxed, false);
                if let Some(t) = t {
                    match calc_form::set(c, f, &t) {
                        Ok(new) => {
                            if let Some(cmd) = make(new) {
                                out.push(Msg::ExecuteFrom(cmd, key, t));
                            }
                        }
                        Err(e) => out.push(Msg::Refused(key, t, e.message(lang))),
                    }
                }
                ui.end_row();
            }
            if c.methods.contains(&Method::MorgensternPrice) {
                ui.label(RichText::new(tr(lang, Key::CalcFunction)).color(TEXT_SOFT));
                let fns = [InterSliceFunction::Constant, InterSliceFunction::HalfSine];
                let names: Vec<String> = [Key::FnConstant, Key::FnHalfSine]
                    .iter()
                    .map(|k| tr(lang, *k).to_string())
                    .collect();
                let cur = &names[usize::from(c.slices.function == InterSliceFunction::HalfSine)];
                if let Some(v) = choice(ui, (salt, "calc_fn"), cur, &names, w) {
                    if let Some(i) = names.iter().position(|n| *n == v) {
                        set(out, calc_form::set_function(c, fns[i]));
                    }
                }
                ui.end_row();
            }
        });
    if let Some(mut on) = calc_form::refine(c) {
        ui.add_space(4.0);
        if ui.checkbox(&mut on, tr(lang, Key::CalcRefine)).changed() {
            set(out, calc_form::set_refine(c, on));
        }
    }
    if calc_form::radii_kind(c).is_some() {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(tr(lang, Key::CalcGridAuto)).color(MUTED)).wrap());
    }
    if let slope::Search::Block { .. } = c.search {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(lang, Key::CalcBaseFrom)).color(TEXT_SOFT));
            let srcs = calc_form::base_sources(m, lang);
            let names: Vec<String> = srcs.iter().map(|x| x.1.clone()).collect();
            if let Some(v) = choice(
                ui,
                (salt, "calc_base_from"),
                tr(lang, Key::CalcBaseChoose),
                &names,
                w,
            ) {
                if let Some(i) = names.iter().position(|n| *n == v) {
                    set(out, calc_form::set_base_from(c, m, srcs[i].0));
                }
            }
        });
    }
    if matches!(
        c.search,
        slope::Search::Random { .. } | slope::Search::Block { .. }
    ) {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(tr(lang, Key::CalcGlobalHint)).color(MUTED)).wrap());
    }
}
