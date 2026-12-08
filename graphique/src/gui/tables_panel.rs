use eframe::egui::{self, Rect, ScrollArea, Sense, Ui, Vec2};

use crate::core::commands::Command;
use crate::core::entity::{Family, Target};
use crate::core::i18n::{tr, Key};
use crate::core::palette_commands::Action;
use crate::core::project::Project;
use crate::core::tables::{self, Col};

use super::fields::{choice, edit_field, Look};
use super::state::{EditKey, Msg, UiState};
use super::theme::{ALT_ROW, BG, BORDER, MUTED};
use super::widgets::{self, button, header_cell, row_height, tab_bar};

pub fn col_width(c: Col) -> f32 {
    match c {
        Col::Id => 48.0,
        Col::Name => 150.0,
        Col::PointList => 200.0,
        Col::Vertices => 340.0,
        Col::FactorSet => 230.0,
        Col::SoilModel | Col::Soil | Col::Nature | Col::Phreatic => 140.0,
        Col::Kind => 120.0,
        Col::Gamma | Col::GammaSat => 100.0,
        _ => 90.0,
    }
}

pub fn add_action(f: Family) -> Action {
    match f {
        Family::Points => Action::AddPoint,
        Family::Soils => Action::AddSoil,
        Family::Regions => Action::AddRegion,
        Family::WaterLines => Action::AddWaterLine,
        Family::Reinforcements => Action::AddReinforcement,
        Family::Situations => Action::AddSituation,
    }
}

const SELECTED_ROW: egui::Color32 = super::theme::c(crate::core::palette::BLUE_FILL);

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let m = p.model();
    let mut labels: Vec<String> = Family::ALL
        .iter()
        .map(|f| tr(lang, f.plural()).to_string())
        .collect();
    labels.push(tr(lang, Key::TabLoads).to_string());
    let sel = if st.loads_tab {
        Family::ALL.len()
    } else {
        Family::ALL
            .iter()
            .position(|f| *f == st.table_family)
            .unwrap_or(0)
    };
    ui.add_space(4.0);
    if let Some(i) = tab_bar(ui, &labels, sel) {
        st.loads_tab = i == Family::ALL.len();
        if let Some(f) = Family::ALL.get(i) {
            st.table_family = *f;
        }
    }
    if st.loads_tab {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let del = ui.add_enabled(
                st.load.is_some(),
                egui::Button::new(tr(lang, Key::BtnDelete)),
            );
            if del.clicked() {
                out.push(Msg::Action(Action::Delete));
            }
        });
        ui.add_space(6.0);
        super::loads_panel::table(ui, p, st, out);
        return;
    }
    let f = st.table_family;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        if button(ui, tr(lang, Key::BtnAdd)).clicked() {
            out.push(Msg::Action(add_action(f)));
        }
        let chosen: Vec<Target> = st
            .selection
            .iter()
            .copied()
            .filter(|t| t.family() == f)
            .collect();
        let del = ui.add_enabled(
            !chosen.is_empty(),
            egui::Button::new(tr(lang, Key::BtnDelete)),
        );
        if del.clicked() {
            if let Some(c) = Command::delete_many(m, &chosen) {
                out.push(Msg::Execute(c, false));
            }
        }
    });
    ui.add_space(6.0);
    grid(ui, p, st, out, f);
}

fn grid(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>, f: Family) {
    let lang = st.lang;
    let m = p.model();
    let cols = tables::columns(f);
    let widths: Vec<f32> = cols
        .iter()
        .map(|c| col_width(*c).max(super::widgets::text_width(ui, &c.header(lang)) + 20.0))
        .collect();
    let total: f32 = widths.iter().sum();
    let h = row_height();
    let n = f.count(m);
    egui::Frame::new()
        .stroke(egui::Stroke::new(2.0, BORDER))
        .inner_margin(2)
        .show(ui, |ui| {
            ScrollArea::both()
                .id_salt(("table", f))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let (hr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
                    let mut x = hr.left();
                    for (c, w) in cols.iter().zip(&widths) {
                        let r = Rect::from_min_size(egui::pos2(x, hr.top()), Vec2::new(*w, h));
                        header_cell(ui, r, &c.header(lang), c.is_numeric());
                        x += w;
                    }
                    for row in 0..n {
                        let Some(target) = f.target(row, m) else {
                            continue;
                        };
                        let (rr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
                        if !ui.is_rect_visible(rr) {
                            continue;
                        }
                        let selected = st.is_selected(target);
                        let bg = if selected {
                            SELECTED_ROW
                        } else if row % 2 == 1 {
                            ALT_ROW
                        } else {
                            BG
                        };
                        ui.painter().rect_filled(rr, 0.0, bg);
                        let mut x = rr.left();
                        for (c, w) in cols.iter().zip(&widths) {
                            let r = Rect::from_min_size(egui::pos2(x, rr.top()), Vec2::new(*w, h));
                            x += w;
                            cell(ui, p, st, out, f, row, target, *c, r);
                        }
                    }
                });
        });
}

#[allow(clippy::too_many_arguments)]
fn cell(
    ui: &mut Ui,
    p: &Project,
    st: &mut UiState,
    out: &mut Vec<Msg>,
    f: Family,
    row: usize,
    target: Target,
    col: Col,
    r: Rect,
) {
    let lang = st.lang;
    let m = p.model();
    let cell = tables::cell(m, f, row, col, lang);
    let key = EditKey::Cell(f, target.id(), col);
    if col == Col::Id {
        let resp = ui.interact(r, ui.scope_id().with(("id", f, row)), Sense::click());
        widgets::cell_text(ui, r, &cell.text, widgets::CELL, true);
        if resp.clicked() {
            let add = ui.input(|i| i.modifiers.command || i.modifiers.shift);
            out.push(Msg::Select(vec![target], add));
        }
        return;
    }
    if !cell.editable {
        widgets::cell_text(ui, r, &cell.text, MUTED, col.is_numeric());
        return;
    }
    if col.is_choice() {
        let opts = tables::choices(m, col, lang);
        let inner = r.shrink2(Vec2::new(2.0, 1.0));
        let picked = ui
            .scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                choice(ui, key, &cell.text, &opts, inner.width() - 8.0)
            })
            .inner;
        if let Some(v) = picked {
            commit(p, out, f, row, col, key, &v, lang);
        }
        return;
    }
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
    if resp.gained_focus() && !st.is_selected(target) {
        out.push(Msg::Select(vec![target], false));
    }
    if let Some(t) = text {
        commit(p, out, f, row, col, key, &t, lang);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn commit(
    p: &Project,
    out: &mut Vec<Msg>,
    f: Family,
    row: usize,
    col: Col,
    key: EditKey,
    text: &str,
    lang: crate::core::i18n::Lang,
) {
    match tables::edit(p.model(), f, row, col, text, lang) {
        Ok(Some(c)) => out.push(Msg::ExecuteFrom(c, key, text.to_string())),
        Ok(None) => {}
        Err(e) => out.push(Msg::Refused(key, text.to_string(), e.message(lang))),
    }
}
