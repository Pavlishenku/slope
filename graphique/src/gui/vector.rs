use eframe::egui::{
    self, epaint::Mesh, Color32, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke,
};

use crate::core::display::{
    aligned_left, arrow_barbs, coverage, trapezoids, DisplayList, Marker, Prim,
};
use crate::core::palette::{Rgb, BG_TOP};

use super::theme::c;

pub const SHARP_UNIT: f32 = 2.0;

pub const LINE: f32 = 0.75;

pub const CAP_EM: f32 = 0.729;

const PIXEL_CAP: f32 = 7.0;

pub fn font_size(scale: i32, u: f32) -> f32 {
    PIXEL_CAP * scale.max(1) as f32 * u / CAP_EM
}

fn tint(rgb: Rgb, alpha: f64) -> Color32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(rgb.0, rgb.1, rgb.2, a)
}

fn text_font(scale: i32, u: f32) -> FontId {
    FontId::new(font_size(scale, u), FontFamily::Proportional)
}

fn block_shifts(painter: &Painter, list: &DisplayList, u: f32) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    for b in &list.blocks {
        let widest = b
            .items
            .iter()
            .filter_map(|i| match &list.items.get(*i)?.prim {
                Prim::Text { x, text, scale, .. } => {
                    let g =
                        painter.layout_no_wrap(text.clone(), text_font(*scale, u), Color32::WHITE);
                    Some((x - b.x) as f32 * u + g.size().x)
                }
                _ => None,
            })
            .fold(0.0f32, f32::max);
        let shift = 0.5 * (b.width as f32 * u - widest);
        out.extend(b.items.iter().map(|i| (*i, shift)));
    }
    out
}

pub fn paint(painter: &Painter, list: &DisplayList, origin: Pos2, u: f32) {
    let at = |p: (f64, f64)| Pos2::new(origin.x + p.0 as f32 * u, origin.y + p.1 as f32 * u);
    let ppp = painter.ctx().pixels_per_point();
    let hair = 1.0 / ppp;
    let shifts = block_shifts(painter, list, u);
    for (index, item) in list.items.iter().enumerate() {
        match &item.prim {
            Prim::Background { top, bottom, .. } => {
                let r = Rect::from_min_size(
                    origin,
                    egui::vec2(list.width as f32 * u, list.height as f32 * u),
                );
                let mut m = Mesh::default();
                m.colored_vertex(r.left_top(), c(*top));
                m.colored_vertex(r.right_top(), c(*top));
                m.colored_vertex(r.right_bottom(), c(*bottom));
                m.colored_vertex(r.left_bottom(), c(*bottom));
                m.add_triangle(0, 1, 2);
                m.add_triangle(0, 2, 3);
                painter.add(Shape::mesh(m));
            }
            Prim::Rect {
                x,
                y,
                w,
                h,
                colour,
                pattern,
            } => {
                let r = Rect::from_min_max(
                    at((*x as f64, *y as f64)),
                    at(((x + w) as f64, (y + h) as f64)),
                );
                painter.rect_filled(r, 0.0, tint(*colour, coverage(*pattern)));
            }
            Prim::Polygon {
                pts,
                colour,
                pattern,
            } => {
                let col = tint(*colour, coverage(*pattern));
                let mut m = Mesh::default();
                for q in trapezoids(pts) {
                    let i = m.vertices.len() as u32;
                    for p in q {
                        m.colored_vertex(at(p), col);
                    }
                    m.add_triangle(i, i + 1, i + 2);
                    m.add_triangle(i, i + 2, i + 3);
                }
                if !m.is_empty() {
                    painter.add(Shape::mesh(m));
                }
            }
            Prim::Polyline {
                pts,
                colour,
                width,
                dash,
            } => {
                let w = if *width >= 3 {
                    f32::from(*width) * u
                } else {
                    LINE * u
                };
                let stroke = Stroke::new(w, c(*colour));
                let path: Vec<Pos2> = pts.iter().map(|p| at(*p)).collect();
                if path.len() < 2 {
                    continue;
                }
                match dash {
                    None => {
                        painter.add(Shape::line(path, stroke));
                    }
                    Some((on, off)) => {
                        painter.extend(Shape::dashed_line(
                            &path,
                            stroke,
                            *on as f32 * u,
                            *off as f32 * u,
                        ));
                    }
                }
            }
            Prim::Arrow { tail, tip, colour } => {
                let stroke = Stroke::new(LINE * u, c(*colour));
                let (t0, t1) = (at(*tail), at(*tip));
                painter.line_segment([t0, t1], stroke);
                let (dx, dy) = (tip.0 - tail.0, tip.1 - tail.1);
                let l = (dx * dx + dy * dy).sqrt();
                if l > 0.0 {
                    for (bx, by) in arrow_barbs(dx / l, dy / l) {
                        let e = at((tip.0 + 3.0 * bx, tip.1 + 3.0 * by));
                        painter.line_segment([t1, e], stroke);
                    }
                }
            }
            Prim::Marker {
                at: p,
                marker,
                colour,
            } => {
                let centre = at(*p);
                let col = c(*colour);
                match *marker {
                    Marker::Square { half } => {
                        let s = (2 * half + 1) as f32 * u * 0.8;
                        painter.rect_filled(
                            Rect::from_center_size(centre, egui::vec2(s, s)),
                            0.0,
                            col,
                        );
                    }
                    Marker::Cross { half } => {
                        let h = (half as f32 + 0.5) * u;
                        let stroke = Stroke::new(LINE * u, col);
                        painter.line_segment(
                            [centre - egui::vec2(h, 0.0), centre + egui::vec2(h, 0.0)],
                            stroke,
                        );
                        painter.line_segment(
                            [centre - egui::vec2(0.0, h), centre + egui::vec2(0.0, h)],
                            stroke,
                        );
                    }
                    Marker::Dot => {
                        painter.circle_filled(centre, 0.6 * u, col);
                    }
                    Marker::Tick { half } => {
                        let h = (half as f32 + 0.5) * u;
                        painter.line_segment(
                            [centre - egui::vec2(0.0, h), centre + egui::vec2(0.0, h)],
                            Stroke::new(u, col),
                        );
                    }
                    Marker::WaterTable => {
                        let pts = vec![
                            centre + egui::vec2(-2.5 * u, -3.0 * u),
                            centre + egui::vec2(2.5 * u, -3.0 * u),
                            centre,
                        ];
                        painter.add(Shape::convex_polygon(
                            pts,
                            col,
                            Stroke::new(hair.max(0.5), c(BG_TOP)),
                        ));
                    }
                }
            }
            Prim::Text {
                x,
                baseline,
                width,
                text,
                colour,
                outline,
                scale,
                align,
            } => {
                let galley = painter.layout_no_wrap(text.clone(), text_font(*scale, u), c(*colour));
                let base = galley
                    .rows
                    .first()
                    .and_then(|r| r.row.glyphs.first().map(|g| r.pos.y + g.pos.y))
                    .unwrap_or(galley.size().y * 0.78);
                let left = aligned_left(
                    f64::from(*x),
                    f64::from(*width),
                    f64::from(galley.size().x / u),
                    *align,
                ) as f32;
                let shift = shifts
                    .iter()
                    .find(|(i, _)| *i == index)
                    .map_or(0.0, |s| s.1);
                let pos = Pos2::new(
                    origin.x + left * u + shift,
                    origin.y + *baseline as f32 * u - base,
                );
                if let Some(o) = outline {
                    let oc = c(*o);
                    let d = (u * 0.5).max(hair);
                    for (dx, dy) in [
                        (-d, -d),
                        (0.0, -d),
                        (d, -d),
                        (-d, 0.0),
                        (d, 0.0),
                        (-d, d),
                        (0.0, d),
                        (d, d),
                    ] {
                        painter.galley_with_override_text_color(
                            pos + egui::vec2(dx, dy),
                            galley.clone(),
                            oc,
                        );
                    }
                }
                painter.galley(pos, galley, c(*colour));
            }
        }
    }
}
