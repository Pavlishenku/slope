use eframe::egui::{self, Grid, Rect, RichText, ScrollArea, Sense, Ui, Vec2};

use crate::core::i18n::{tr, Key, Lang};
use crate::core::proba::{self as pr, CorrCol, MethodKind, VarCol};
use crate::core::project::Project;
use crate::core::tables::{Cell, CellError};

use super::fields::{choice, edit_field, Look};
use super::state::{EditKey, Msg, UiState};
use super::theme::{ALT_ROW, BG, BORDER, MUTED, TEXT_SOFT};
use super::widgets::{self, button, header_cell, muted, row_height};

type Res = Result<Option<crate::core::commands::Command>, CellError>;

fn push(out: &mut Vec<Msg>, c: Option<crate::core::commands::Command>) {
    if let Some(c) = c {
        out.push(Msg::Execute(c, false));
    }
}

fn commit(out: &mut Vec<Msg>, key: EditKey, text: &str, res: Res, lang: Lang) {
    match res {
        Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, text.to_string())),
        Ok(None) => {}
        Err(e) => out.push(Msg::Refused(key, text.to_string(), e.message(lang))),
    }
}

const METHODS: [MethodKind; 3] = [
    MethodKind::MonteCarlo,
    MethodKind::Fosm,
    MethodKind::PointEstimate,
];

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let m = p.model();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(270.0);
            ui.add_space(4.0);
            let mut on = m.probabilistic.is_some();
            if ui.checkbox(&mut on, tr(lang, Key::ProbaEnable)).changed() {
                push(
                    out,
                    if on {
                        pr::enable(m, lang)
                    } else {
                        pr::disable(m)
                    },
                );
            }
            let Some(set) = pr::settings(m) else {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(RichText::new(tr(lang, Key::ProbaNone)).color(MUTED)).wrap(),
                );
                return;
            };
            ui.add_space(4.0);
            Grid::new("proba_settings")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(RichText::new(tr(lang, Key::ColSituation)).color(TEXT_SOFT));
                    let opts = pr::situation_choices(m, lang);
                    let cur = pr::situation_text(m, lang);
                    if let Some(v) = choice(ui, "pr_situation", &cur, &opts, 140.0) {
                        match pr::set_situation(m, &v, lang) {
                            Ok(c) => push(out, c),
                            Err(e) => out.push(Msg::Status(e.message(lang))),
                        }
                    }
                    ui.end_row();
                    ui.label(RichText::new(tr(lang, Key::ProbaMethodLabel)).color(TEXT_SOFT));
                    let names: Vec<String> =
                        METHODS.iter().map(|k| k.label(lang).to_string()).collect();
                    let cur = MethodKind::of(&set.method).label(lang);
                    if let Some(v) = choice(ui, "pr_method", cur, &names, 140.0) {
                        if let Some(i) = names.iter().position(|n| *n == v) {
                            push(out, pr::set_method(m, METHODS[i]));
                        }
                    }
                    ui.end_row();
                    for f in pr::method_fields(set) {
                        ui.label(RichText::new(f.label(lang)).color(TEXT_SOFT));
                        let key = EditKey::ProbaMethod(f);
                        let cur = pr::method_field_text(set, f);
                        let (t, _) = edit_field(ui, st, key, &cur, None, 140.0, Look::Boxed, true);
                        if let Some(t) = t {
                            commit(out, key, &t, pr::set_method_field(m, f, &t), lang);
                        }
                        ui.end_row();
                    }
                });
            if let Some(mut on) = pr::research(set) {
                if ui.checkbox(&mut on, tr(lang, Key::ProbaResearch)).changed() {
                    push(out, pr::set_research(m, on));
                }
            }
        });
        let Some(set) = pr::settings(m) else {
            return;
        };
        ui.separator();
        ScrollArea::vertical()
            .id_salt("pr_tables")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        muted(ui, tr(lang, Key::ProbaVariables));
                        if button(ui, tr(lang, Key::BtnAdd)).clicked() {
                            push(out, pr::add_variable(m, lang));
                        }
                        if !set.variables.is_empty()
                            && button(ui, tr(lang, Key::BtnDelete)).clicked()
                        {
                            push(out, pr::delete_variable(m, set.variables.len() - 1));
                        }
                    });
                    if set.variables.is_empty() {
                        muted(ui, tr(lang, Key::ProbaNoVariable));
                    } else {
                        let heads: Vec<String> =
                            VarCol::ALL.iter().map(|c| c.header(lang)).collect();
                        let widths: Vec<f32> = VarCol::ALL
                            .iter()
                            .map(|c| match c {
                                VarCol::Index => 40.0,
                                VarCol::Kind => 130.0,
                                VarCol::Ref => 150.0,
                                VarCol::Distribution => 110.0,
                                _ => 80.0,
                            })
                            .collect();
                        table(
                            ui,
                            st,
                            "pr_vars",
                            &heads,
                            &widths,
                            set.variables.len(),
                            &|row, col| {
                                let c = VarCol::ALL[col];
                                let cell = pr::var_cell(m, row, c, lang);
                                let opts = c.is_choice().then(|| pr::var_choices(m, row, c, lang));
                                (cell, opts, c.is_numeric())
                            },
                            &|row, col| EditKey::ProbaVar(row, VarCol::ALL[col]),
                            &mut |out, row, col, t| {
                                let c = VarCol::ALL[col];
                                commit(
                                    out,
                                    EditKey::ProbaVar(row, c),
                                    t,
                                    pr::set_var(m, row, c, t, lang),
                                    lang,
                                )
                            },
                            out,
                        );
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        muted(ui, tr(lang, Key::ProbaCorrelations));
                        if set.variables.len() >= 2 && button(ui, tr(lang, Key::BtnAdd)).clicked() {
                            push(out, pr::add_correlation(m));
                        }
                        if !set.correlations.is_empty()
                            && button(ui, tr(lang, Key::BtnDelete)).clicked()
                        {
                            push(out, pr::delete_correlation(m, set.correlations.len() - 1));
                        }
                    });
                    if set.correlations.is_empty() {
                        muted(ui, tr(lang, Key::ProbaNoCorrelation));
                    } else {
                        let heads: Vec<String> =
                            CorrCol::ALL.iter().map(|c| c.header(lang)).collect();
                        let widths = [220.0, 220.0, 80.0];
                        table(
                            ui,
                            st,
                            "pr_corr",
                            &heads,
                            &widths,
                            set.correlations.len(),
                            &|row, col| {
                                let c = CorrCol::ALL[col];
                                let cell = pr::corr_cell(m, row, c, lang);
                                let opts =
                                    (c != CorrCol::Rho).then(|| pr::variable_choices(m, lang));
                                (cell, opts, c == CorrCol::Rho)
                            },
                            &|row, col| EditKey::ProbaCorr(row, CorrCol::ALL[col]),
                            &mut |out, row, col, t| {
                                let c = CorrCol::ALL[col];
                                commit(
                                    out,
                                    EditKey::ProbaCorr(row, c),
                                    t,
                                    pr::set_corr(m, row, c, t, lang),
                                    lang,
                                )
                            },
                            out,
                        );
                    }
                })
            });
    });
}

#[allow(clippy::too_many_arguments)]
#[allow(clippy::type_complexity)]
pub(super) fn table(
    ui: &mut Ui,
    st: &mut UiState,
    salt: &str,
    heads: &[String],
    widths: &[f32],
    rows: usize,
    cell: &dyn Fn(usize, usize) -> (Cell, Option<Vec<String>>, bool),
    key: &dyn Fn(usize, usize) -> EditKey,
    commit: &mut dyn FnMut(&mut Vec<Msg>, usize, usize, &str),
    out: &mut Vec<Msg>,
) {
    let widths: Vec<f32> = heads
        .iter()
        .zip(widths)
        .map(|(h, w)| w.max(widgets::text_width(ui, h) + 20.0))
        .collect();
    let total: f32 = widths.iter().sum();
    let h = row_height();
    egui::Frame::new()
        .stroke(egui::Stroke::new(2.0, BORDER))
        .inner_margin(2)
        .show(ui, |ui| {
            ScrollArea::horizontal().id_salt(salt).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let (hr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
                let mut x = hr.left();
                for (t, w) in heads.iter().zip(&widths) {
                    let r = Rect::from_min_size(egui::pos2(x, hr.top()), Vec2::new(*w, h));
                    header_cell(ui, r, t, false);
                    x += w;
                }
                for row in 0..rows {
                    let (rr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
                    ui.painter()
                        .rect_filled(rr, 0.0, if row % 2 == 1 { ALT_ROW } else { BG });
                    let mut x = rr.left();
                    for (col, w) in widths.iter().enumerate() {
                        let r = Rect::from_min_size(egui::pos2(x, rr.top()), Vec2::new(*w, h));
                        x += w;
                        let (c, opts, numeric) = cell(row, col);
                        let k = key(row, col);
                        if !c.editable {
                            widgets::cell_text(ui, r, &c.text, MUTED, numeric);
                        } else if let Some(opts) = opts {
                            let inner = r.shrink2(Vec2::new(2.0, 1.0));
                            let picked = ui
                                .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                                    choice(ui, k, &c.text, &opts, inner.width() - 8.0)
                                })
                                .inner;
                            if let Some(v) = picked {
                                commit(out, row, col, &v);
                            }
                        } else {
                            let (t, _) = edit_field(
                                ui,
                                st,
                                k,
                                &c.text,
                                Some(r),
                                r.width(),
                                Look::Flat,
                                numeric,
                            );
                            if let Some(t) = t {
                                commit(out, row, col, &t);
                            }
                        }
                    }
                }
            });
        });
}
