use eframe::egui::{self, Color32, Grid, Rect, RichText, Sense, Ui, Vec2};

use crate::core::i18n::{tr, trf, Key};
use crate::core::palette_commands::Action;
use crate::core::phasing as ph;
use crate::core::proba as pr;
use crate::core::project::Project;
use crate::core::view::method_name;

use super::fields::choice;
use super::state::{Msg, UiState};
use super::theme::{self, MUTED, TEXT_SOFT};
use super::widgets::{button, cell_text, header_cell, muted, row_height};

fn wrapped(ui: &mut Ui, text: &str, colour: Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(colour)).wrap());
}

pub fn stages(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let m = p.model();
    if m.phasing.is_none() {
        wrapped(ui, tr(lang, Key::PhasingNone), MUTED);
        return;
    }
    let w = (ui.available_width() - 70.0).max(80.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr(lang, Key::ResStage)).color(TEXT_SOFT));
        let opts = ph::stage_choices(m);
        let cur = ph::stage_choice(m, st.stage_id(p));
        if let Some(v) = choice(ui, "res_stage", &cur, &opts, w) {
            st.stage = ph::stage_of_choice(m, &v);
        }
    });
    ui.add_space(4.0);
    if button(ui, &Action::RunStaged.label(lang)).clicked() {
        out.push(Msg::Action(Action::RunStaged));
    }
    ui.add_space(6.0);
    let Some(r) = p.staged() else {
        wrapped(ui, tr(lang, Key::ResNoStaged), MUTED);
        return;
    };
    let rows = ph::stage_rows(r, lang);
    let total = ui.available_width().min(340.0);
    let widths = [
        total * 0.3,
        total * 0.26,
        total * 0.15,
        total * 0.15,
        total * 0.14,
    ];
    let heads = [
        tr(lang, Key::ColStage),
        tr(lang, Key::ColMethod),
        tr(lang, Key::ColFs),
        tr(lang, Key::ColFsRequired),
        tr(lang, Key::ColRatio),
    ];
    let h = row_height();
    let shown = st.stage_id(p);
    egui::Frame::new()
        .stroke(theme::border())
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (hr, _) = ui.allocate_exact_size(Vec2::new(total - 4.0, h), Sense::hover());
            let mut x = hr.left();
            for (i, (t, wd)) in heads.iter().zip(widths).enumerate() {
                let r = Rect::from_min_size(egui::pos2(x, hr.top()), Vec2::new(wd - 1.0, h));
                header_cell(ui, r, t, i > 1);
                x += wd - 1.0;
            }
            for (k, row) in rows.iter().enumerate() {
                let (rr, resp) = ui.allocate_exact_size(Vec2::new(total - 4.0, h), Sense::click());
                let bg = if shown == Some(row.stage) {
                    theme::c(crate::core::palette::BLUE_FILL)
                } else if k % 2 == 1 {
                    theme::ALT_ROW
                } else {
                    theme::BG
                };
                ui.painter().rect_filled(rr, 0.0, bg);
                if resp.clicked() {
                    st.stage = Some(row.stage);
                    st.method = Some(row.method);
                }
                let ratio_col = row.step.map_or(MUTED, |s| theme::c(s.colour()));
                let cells = [
                    (&row.name, TEXT_SOFT, false),
                    (&row.method_name, TEXT_SOFT, false),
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
        });
    if let Some((stage, method, q)) = ph::governing(r) {
        ui.add_space(6.0);
        let name = r
            .stages
            .iter()
            .find(|s| s.stage == stage)
            .map_or_else(String::new, |s| format!("{stage} — {}", s.name));
        let text = trf(
            lang,
            Key::ResGoverning,
            &[
                &name,
                method_name(method, lang),
                &crate::core::format::format_number(q, lang),
            ],
        );
        wrapped(ui, &text, TEXT_SOFT);
    }
}

pub fn reliability(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let m = p.model();
    if m.probabilistic.is_none() {
        wrapped(ui, tr(lang, Key::ProbaNone), MUTED);
        return;
    }
    if button(ui, &Action::RunProbabilistic.label(lang)).clicked() {
        out.push(Msg::Action(Action::RunProbabilistic));
    }
    ui.add_space(6.0);
    let Some(r) = p.probabilistic() else {
        wrapped(ui, tr(lang, Key::ResNoProba), MUTED);
        return;
    };
    if r.methods.is_empty() {
        return;
    }
    let mi = st.proba_method.min(r.methods.len() - 1);
    let w = (ui.available_width() - 90.0).max(80.0);
    if r.methods.len() > 1 {
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(lang, Key::ResMethod)).color(TEXT_SOFT));
            let names: Vec<String> = r
                .methods
                .iter()
                .map(|x| method_name(x.method, lang).to_string())
                .collect();
            if let Some(v) = choice(ui, "proba_res_method", &names[mi], &names, w) {
                if let Some(i) = names.iter().position(|n| *n == v) {
                    st.proba_method = i;
                }
            }
        });
    }
    let x = &r.methods[mi];
    muted(
        ui,
        &format!(
            "{} — {}",
            method_name(x.method, lang),
            pr::approach_label(r.approach, lang)
        ),
    );

    let col = (ui.available_width() * 0.5).max(60.0);
    Grid::new("proba_summary")
        .num_columns(2)
        .spacing([10.0, 2.0])
        .max_col_width(col)
        .show(ui, |ui| {
            for (a, b) in pr::summary_rows(x, r.approach, lang) {
                wrapped(ui, &a, TEXT_SOFT);
                wrapped(ui, &b, TEXT_SOFT);
                ui.end_row();
            }
        });
    if let Some(h) = &x.histogram {
        ui.add_space(6.0);
        histogram(ui, st, h, x, (r as *const _ as usize, mi));
    }
    if let Some(set) = &m.probabilistic {
        let shares = pr::variance_rows(m, set, x, lang);
        if !shares.is_empty() {
            ui.add_space(6.0);
            muted(ui, tr(lang, Key::ProbaVarianceShares));
            Grid::new("proba_shares")
                .num_columns(2)
                .spacing([10.0, 2.0])
                .show(ui, |ui| {
                    for (a, b) in shares {
                        ui.label(RichText::new(a).color(TEXT_SOFT));
                        ui.label(RichText::new(b).color(TEXT_SOFT));
                        ui.end_row();
                    }
                });
        }
    }
    if r.approach == slope::ReliabilityApproach::MonteCarlo {
        ui.add_space(4.0);
        wrapped(ui, &pr::rejections_text(r, lang), MUTED);
    }
    ui.add_space(6.0);
    if button(ui, &Action::ExportProbaCsv.label(lang)).clicked() {
        out.push(Msg::Action(Action::ExportProbaCsv));
    }
}

fn histogram(
    ui: &mut Ui,
    st: &UiState,
    h: &slope::Histogram,
    x: &slope::ReliabilityResult,
    (report, method): (usize, usize),
) {
    let key = (report as u64).wrapping_mul(31).wrapping_add(method as u64);
    let lang = st.lang;
    super::plot_view::plot(ui, st, "proba_histogram", key, 360.0, 0.62, |size| {
        pr::histogram_list(h, x, size, lang).0
    });
}
