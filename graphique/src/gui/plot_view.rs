use eframe::egui::{
    self, Color32, ColorImage, Pos2, Rect, Sense, TextureHandle, TextureOptions, Ui, Vec2,
};

use crate::core::display::DisplayList;
use crate::core::prefs::Look;

use super::state::UiState;
use super::vector::{self, SHARP_UNIT};

type PlotKey = (u64, i32, i32, crate::core::i18n::Lang, Look);

pub fn plot(
    ui: &mut Ui,
    st: &UiState,
    name: &'static str,
    key: u64,
    max_width: f32,
    ratio: f32,
    make: impl FnOnce((i32, i32)) -> DisplayList,
) {
    let ppp = ui.ctx().pixels_per_point();
    let sharp = st.look == Look::Sharp;
    let unit = if sharp {
        SHARP_UNIT
    } else {
        st.pixel.clamp(1, 4) as f32 / ppp
    };
    let width = ui.available_width().min(max_width).max(60.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, width * ratio), Sense::hover());
    let origin = Pos2::new(
        (rect.min.x * ppp).ceil() / ppp,
        (rect.min.y * ppp).ceil() / ppp,
    );
    let aw = ((rect.max.x - origin.x) / unit).floor().max(16.0) as i32;
    let ah = ((rect.max.y - origin.y) / unit).floor().max(16.0) as i32;
    let painter = ui.painter_at(rect);
    let full = (key, aw, ah, st.lang, st.look);
    if sharp {
        vector::paint(&painter, &make((aw, ah)), origin, unit);
        return;
    }
    let store = egui::Id::unique(("plot_view", name));
    let cached: Option<(PlotKey, TextureHandle)> = ui.data(|d| d.get_temp(store));
    let tex = match cached {
        Some((k, t)) if k == full => t,
        _ => {
            let cv = make((aw, ah)).render();
            let bytes: Vec<u8> = cv.pixels().iter().flatten().copied().collect();
            let img = ColorImage::from_rgba_unmultiplied(
                [cv.width() as usize, cv.height() as usize],
                &bytes,
            );
            let t = ui.ctx().load_texture(name, img, TextureOptions::NEAREST);
            ui.data_mut(|d| d.insert_temp(store, (full, t.clone())));
            t
        }
    };
    painter.image(
        tex.id(),
        Rect::from_min_size(origin, Vec2::new(aw as f32 * unit, ah as f32 * unit)),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
}
