use eframe::egui::{self, Grid, RichText, ScrollArea, Ui};

use crate::core::commands::Command;
use crate::core::i18n::{tr, trf, Key};
use crate::core::journal::entity_name;
use crate::core::project::Project;
use crate::core::tables::{self, Col};

use super::fields::{choice, edit_field, Look};
use super::state::{EditKey, Msg, UiState};
use super::tables_panel::commit;
use super::theme::{MUTED, TEXT};
use super::widgets::muted;

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    let m = p.model();
    ScrollArea::vertical()
        .id_salt("inspector")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(4.0);
            let width = (ui.available_width() - 110.0).max(80.0);
            match st.selection.as_slice() {
                [] if st.load.is_some() => {
                    let i = st.load.unwrap_or(0);
                    super::loads_panel::inspector(ui, p, st, out, i);
                }
                [] => {
                    muted(ui, tr(lang, Key::InspectorEmpty));
                    ui.add_space(4.0);
                    Grid::new("title")
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new(tr(lang, Key::InspectorTitle)).color(MUTED));
                            let (t, _) = edit_field(
                                ui,
                                st,
                                EditKey::Title,
                                &m.title,
                                None,
                                width,
                                Look::Boxed,
                                false,
                            );
                            if let Some(t) = t {
                                if let Some(c) = Command::set_title(m, &t) {
                                    out.push(Msg::ExecuteFrom(c, EditKey::Title, t));
                                }
                            }
                            ui.end_row();
                        });
                    super::model_forms::crack_form(ui, p, st, out, width);
                }
                [t] => {
                    let target = *t;
                    let Some(row) = target.index(m) else {
                        return;
                    };
                    let f = target.family();
                    ui.label(RichText::new(entity_name(target, lang)).color(TEXT));
                    ui.add_space(4.0);
                    Grid::new(("inspect", target))
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            for col in tables::columns(f) {
                                if *col == Col::Id {
                                    continue;
                                }
                                let cell = tables::cell(m, f, row, *col, lang);
                                ui.label(RichText::new(col.header(lang)).color(MUTED));
                                let key = EditKey::Cell(f, target.id(), *col);
                                if !cell.editable {
                                    ui.label(RichText::new(&cell.text).color(MUTED));
                                } else if col.is_choice() {
                                    let opts = tables::choices(m, *col, lang);
                                    if let Some(v) =
                                        choice(ui, ("insp", key), &cell.text, &opts, width - 12.0)
                                    {
                                        commit(p, out, f, row, *col, key, &v, lang);
                                    }
                                } else {
                                    let (t, _) = edit_field(
                                        ui,
                                        st,
                                        key,
                                        &cell.text,
                                        None,
                                        width,
                                        Look::Boxed,
                                        false,
                                    );
                                    if let Some(t) = t {
                                        commit(p, out, f, row, *col, key, &t, lang);
                                    }
                                }
                                ui.end_row();
                            }
                        });
                    match target {
                        crate::core::entity::Target::Situation(id) => {
                            super::model_forms::situation_form(ui, p, st, out, id, width);
                            super::model_forms::drawdown_form(ui, p, st, out, id, width);
                        }
                        crate::core::entity::Target::Reinforcement(id) => {
                            super::model_forms::pile_form(ui, p, st, out, id, width);
                        }
                        crate::core::entity::Target::Soil(id) => {
                            super::model_forms::strength_form(ui, p, st, out, id, width);
                        }
                        _ => {}
                    }
                }
                many => {
                    muted(
                        ui,
                        &trf(lang, Key::InspectorMany, &[&many.len().to_string()]),
                    );
                }
            }
            let _ = egui::Id::NULL;
        });
}
