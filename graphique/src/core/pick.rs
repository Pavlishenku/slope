use slope::Model;

use super::entity::Target;
use super::format::Unit;
use super::i18n::{trf, Key, Lang};
use super::view::{
    ground_surface, into_slope, reinforcement_shape, water_polyline, ReinforcementShape, Transform,
};

pub const POINT_RADIUS: f64 = 5.0;

pub const LINE_RADIUS: f64 = 3.0;

pub fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (qx, qy) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - qx).powi(2) + (p.1 - qy).powi(2)).sqrt()
}

pub fn point_in_polygon(poly: &[(f64, f64)], p: (f64, f64)) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1);
            if p.0 < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn polyline_distance(pts: &[(f64, f64)], p: (f64, f64)) -> f64 {
    pts.windows(2)
        .map(|w| segment_distance(p, w[0], w[1]))
        .fold(f64::INFINITY, f64::min)
}

pub fn pick(m: &Model, t: &Transform, at: (f64, f64)) -> Option<Target> {
    let art = |x: f64, z: f64| t.to_art(x, z);

    let mut best: Option<(f64, u32)> = None;
    for p in &m.points {
        let (ax, ay) = art(p.x, p.z);
        let d = ((ax - at.0).powi(2) + (ay - at.1).powi(2)).sqrt();
        if d <= POINT_RADIUS && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, p.id));
        }
    }
    if let Some((_, id)) = best {
        return Some(Target::Point(id));
    }

    let ground = ground_surface(m);
    let side = into_slope(&ground);
    for r in &m.reinforcements {
        let (a, b) = match reinforcement_shape(r, side) {
            ReinforcementShape::Nail { head, end }
            | ReinforcementShape::Anchor { head, end, .. } => (head, end),
            ReinforcementShape::Geosynthetic { a, b } => (a, b),
            ReinforcementShape::Pile { top, bottom } => (top, bottom),
        };
        if segment_distance(at, art(a.0, a.1), art(b.0, b.1)) <= LINE_RADIUS {
            return Some(Target::Reinforcement(r.id()));
        }
    }

    if let (Some(g0), Some(g1)) = (ground.first(), ground.last()) {
        for w in &m.water_lines {
            let pts: Vec<(f64, f64)> = water_polyline(&w.points, g0.0, g1.0)
                .into_iter()
                .map(|(x, z)| art(x, z))
                .collect();
            if polyline_distance(&pts, at) <= LINE_RADIUS {
                return Some(Target::WaterLine(w.id));
            }
        }
    }

    let world = t.to_world(at.0, at.1);
    m.regions
        .iter()
        .rev()
        .find(|r| {
            m.region_polygon(r)
                .is_some_and(|poly| point_in_polygon(&poly, world))
        })
        .map(|r| Target::Region(r.id))
}

pub fn snap(v: f64, step: f64) -> f64 {
    if step <= 0.0 || !step.is_finite() {
        return v;
    }
    let r = (v / step).round() * step;
    if r == 0.0 {
        0.0
    } else {
        (r * 1e9).round() / 1e9
    }
}

pub const SNAP_STEP: f64 = 0.1;

pub fn hover_text(x: f64, z: f64, lang: Lang) -> String {
    let f = |v: f64| {
        let s = format!("{:.2}", Unit::Length.to_display(v));
        let s = if s == "-0.00" { "0.00".to_string() } else { s };
        match lang {
            Lang::Fr => s.replace('.', ","),
            Lang::En => s,
        }
    };
    trf(lang, Key::HoverCoords, &[&f(x), &f(z)])
}
