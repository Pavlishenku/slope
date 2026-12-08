use eframe::egui::{self, Frame, Key, Margin, Rect, Stroke, TextEdit, Ui};

use super::state::{EditKey, UiState};
use super::theme::{BG, BLUE, BORDER_W, ORANGE, PANEL, TEXT_SOFT};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Boxed,

    Flat,
}

#[allow(clippy::too_many_arguments)]
pub fn edit_field(
    ui: &mut Ui,
    st: &mut UiState,
    key: EditKey,
    current: &str,
    rect: Option<Rect>,
    width: f32,
    look: Look,
    right: bool,
) -> (Option<String>, egui::Response) {
    let editing = matches!(&st.edit, Some((k, _)) if *k == key);
    let mut text = match &st.edit {
        Some((k, t)) if *k == key => t.clone(),
        _ => current.to_string(),
    };
    let bad = st.bad == Some(key);
    let mut te = TextEdit::singleline(&mut text)
        .id_salt((key, look == Look::Flat))
        .desired_width(width)
        .margin(Margin::symmetric(6, 3));
    if right {
        te = te.align(egui::Align2::RIGHT_CENTER);
    }
    if bad {
        te = te.frame(
            Frame::new()
                .fill(PANEL)
                .stroke(Stroke::new(BORDER_W, ORANGE))
                .inner_margin(Margin::symmetric(4, 1)),
        );
    } else if look == Look::Flat {
        te = te.frame(Frame::new().inner_margin(Margin::symmetric(6, 3)));
    }
    let r = match rect {
        Some(rc) => ui.put(rc, te),
        None => ui.add(te),
    };
    let _ = editing;
    if r.has_focus() {
        st.edit = Some((key, text.clone()));
    }
    if r.lost_focus() {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            st.edit = None;
            if bad {
                st.bad = None;
            }
            return (None, r);
        }
        st.edit = None;
        if text != current {
            return (Some(text), r);
        }
        if bad {
            st.bad = None;
        }
    }
    (None, r)
}

pub fn choice(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    options: &[String],
    width: f32,
) -> Option<String> {
    let mut picked = None;
    egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for o in options {
                let sel = o == current;
                let rt = egui::RichText::new(o.as_str()).color(if sel { BG } else { TEXT_SOFT });
                let mut b = egui::Button::new(rt)
                    .frame_when_inactive(sel)
                    .min_size(egui::vec2(ui.available_width(), 0.0));
                if sel {
                    b = b.fill(BLUE);
                }
                if ui.add(b).clicked() && !sel {
                    picked = Some(o.clone());
                }
            }
        });
    picked
}
