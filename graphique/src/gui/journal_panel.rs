use eframe::egui::{CursorIcon, ScrollArea, Ui};

use crate::core::journal::{Journal, Severity};

use super::state::{Msg, UiState};
use super::theme::{ORANGE, TEXT_SOFT, YELLOW};
use super::widgets::{row_height, select_line};

pub fn show(ui: &mut Ui, journal: &Journal, st: &mut UiState, out: &mut Vec<Msg>) {
    let h = row_height() - 6.0;
    let n = journal.entries.len();
    let mut area = ScrollArea::vertical()
        .id_salt("journal")
        .auto_shrink([false, false])
        .stick_to_bottom(true);
    if st.journal_to_end {
        area = area.vertical_scroll_offset(h * n as f32);
        st.journal_to_end = false;
    }
    ui.add_space(4.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    area.show_rows(ui, h, n, |ui, range| {
        for e in &journal.entries[range] {
            let colour = match e.severity {
                Severity::Info => TEXT_SOFT,
                Severity::Warning => YELLOW,
                Severity::Error => ORANGE,
            };
            let mut r = select_line(ui, false, &e.line(), colour, 8.0);
            if !e.entities.is_empty() {
                r = r.on_hover_cursor(CursorIcon::PointingHand);
                if r.clicked() {
                    out.push(Msg::Select(e.entities.clone(), false));
                }
            }
        }
    });
}
