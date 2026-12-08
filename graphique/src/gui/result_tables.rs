use eframe::egui::{self, Rect, ScrollArea, Sense, Ui, Vec2};

use crate::core::i18n::{tr, Key};
use crate::core::project::Project;
use crate::core::results_view::{reinforcements_table, slices_table, surfaces_table, Table};

use super::state::{Msg, ResultTab, UiState};
use super::theme::{ALT_ROW, BORDER, MUTED};
use super::widgets::{button, cell_text, header_cell, muted, row_height, tab_bar, CELL};

pub fn current_table(p: &Project, st: &UiState) -> Option<Table> {
    let r = st.method_result(p)?;
    let lang = st.lang;
    Some(match st.result_tab {
        ResultTab::Surfaces => {
            let mut t = surfaces_table(r, lang);
            if let Some((c, asc)) = st.surface_sort {
                if c < t.headers.len() {
                    t.sort(c, asc);
                }
            }
            t
        }
        ResultTab::Slices => slices_table(r, lang),
        ResultTab::Reinforcements => reinforcements_table(p.model(), r, lang),
    })
}

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let tabs = [
        ResultTab::Surfaces,
        ResultTab::Slices,
        ResultTab::Reinforcements,
    ];
    let labels: Vec<String> = [Key::TabSurfaces, Key::TabSlices, Key::TabReinforcements]
        .iter()
        .map(|k| tr(lang, *k).to_string())
        .collect();
    let sel = tabs.iter().position(|t| *t == st.result_tab).unwrap_or(0);
    ui.add_space(4.0);
    if let Some(i) = tab_bar(ui, &labels, sel) {
        st.result_tab = tabs[i];
    }
    ui.add_space(6.0);
    let table = current_table(p, st);
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        let b = ui.add_enabled(
            table.is_some(),
            egui::Button::new(tr(lang, Key::BtnExportCsv)),
        );
        if b.clicked() {
            out.push(Msg::ExportTable);
        }
        let _ = button;
    });
    ui.add_space(6.0);
    let Some(t) = table else {
        muted(ui, tr(lang, Key::NoResults));
        return;
    };
    let sortable = st.result_tab == ResultTab::Surfaces;
    let widths: Vec<f32> = t
        .headers
        .iter()
        .map(|h| (super::widgets::text_width(ui, h) + 30.0).max(76.0))
        .collect();
    let total: f32 = widths.iter().sum();
    let h = row_height();
    egui::Frame::new()
        .stroke(egui::Stroke::new(2.0, BORDER))
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (hr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
            let mut x = hr.left();
            for (i, (head, w)) in t.headers.iter().zip(&widths).enumerate() {
                let r = Rect::from_min_size(egui::pos2(x, hr.top()), Vec2::new(*w, h));
                let mut text = head.clone();
                if let Some((c, asc)) = st.surface_sort.filter(|_| sortable) {
                    if c == i {
                        text.push_str(if asc { " ▲" } else { " ▼" });
                    }
                }
                header_cell(ui, r, &text, i > 0);
                if sortable {
                    let resp = ui.interact(r, ui.scope_id().with(("sort", i)), Sense::click());
                    if resp.clicked() {
                        st.surface_sort = match st.surface_sort {
                            Some((c, true)) if c == i => Some((i, false)),
                            _ => Some((i, true)),
                        };
                    }
                }
                x += w;
            }
            ScrollArea::vertical()
                .id_salt(("result_rows", sel))
                .auto_shrink([false, false])
                .show_rows(ui, h, t.rows.len(), |ui, range| {
                    for k in range {
                        let (rr, _) = ui.allocate_exact_size(Vec2::new(total, h), Sense::hover());
                        if k % 2 == 1 {
                            ui.painter().rect_filled(rr, 0.0, ALT_ROW);
                        }
                        let mut x = rr.left();
                        for (i, (v, w)) in t.rows[k].iter().zip(&widths).enumerate() {
                            let r = Rect::from_min_size(egui::pos2(x, rr.top()), Vec2::new(*w, h));
                            let colour = if matches!(v, crate::core::results_view::Value::Empty) {
                                MUTED
                            } else {
                                CELL
                            };
                            cell_text(ui, r, &v.show(lang), colour, i > 0);
                            x += w;
                        }
                    }
                });
        });
}
