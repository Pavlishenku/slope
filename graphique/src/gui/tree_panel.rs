use eframe::egui::{self, RichText, ScrollArea, Ui};

use crate::core::project::Project;
use crate::core::tree::tree;

use super::state::{Msg, UiState};
use super::theme::TEXT_SOFT;
use super::widgets::select_line;

pub fn show(ui: &mut Ui, p: &Project, st: &UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    ScrollArea::both()
        .id_salt("tree")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(2.0);
            for fam in tree(p.model(), lang) {
                egui::CollapsingHeader::new(RichText::new(&fam.label).color(TEXT_SOFT))
                    .id_salt(("tree", fam.family))
                    .default_open(true)
                    .show(ui, |ui| {
                        for line in &fam.children {
                            let sel = st.is_selected(line.target);
                            let r = select_line(ui, sel, &line.text, TEXT_SOFT, 18.0);
                            if r.clicked() {
                                let add = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                                out.push(Msg::Select(vec![line.target], add));
                            }
                        }
                    });
            }
        });
}
