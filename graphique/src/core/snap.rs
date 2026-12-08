use slope::Model;

use super::format::nice_floor;
use super::pick::{segment_distance, snap as round_to};
use super::view::{ground_surface, water_polyline, Transform};

pub const SNAP_RADIUS: f64 = 6.0;

pub const EDGE_RADIUS: f64 = 4.0;

pub const MIN_GRID: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SnapKind {
    Point,
    Crossing,
    OnSegment,
    Grid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Region { region: u32, index: usize },

    Water { line: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap {
    pub x: f64,
    pub z: f64,
    pub kind: SnapKind,

    pub point: Option<u32>,

    pub draft: Option<usize>,

    pub edge: Option<Edge>,
}

impl Snap {
    pub fn at(&self) -> (f64, f64) {
        (self.x, self.z)
    }
}

pub fn grid_step(scale: f64) -> f64 {
    if !(scale.is_finite() && scale > 0.0) {
        return MIN_GRID;
    }
    nice_floor(6.0 / scale).max(MIN_GRID)
}

pub type Segment = ((f64, f64), (f64, f64), Edge);

pub fn section_segments(m: &Model) -> Vec<Segment> {
    let mut out = Vec::new();
    for r in &m.regions {
        let Some(poly) = m.region_polygon(r) else {
            continue;
        };
        let n = poly.len();
        if n < 2 {
            continue;
        }
        for i in 0..n {
            out.push((
                poly[i],
                poly[(i + 1) % n],
                Edge::Region {
                    region: r.id,
                    index: i,
                },
            ));
        }
    }
    let ground = ground_surface(m);
    if let (Some(g0), Some(g1)) = (ground.first(), ground.last()) {
        for w in &m.water_lines {
            let pts = water_polyline(&w.points, g0.0, g1.0);
            for s in pts.windows(2) {
                out.push((s[0], s[1], Edge::Water { line: w.id }));
            }
        }
    }
    out
}

pub fn segment_crossing(
    a: ((f64, f64), (f64, f64)),
    b: ((f64, f64), (f64, f64)),
) -> Option<(f64, f64)> {
    let (p, r) = (a.0, (a.1 .0 - a.0 .0, a.1 .1 - a.0 .1));
    let (q, s) = (b.0, (b.1 .0 - b.0 .0, b.1 .1 - b.0 .1));
    let den = r.0 * s.1 - r.1 * s.0;
    let scale = (r.0.hypot(r.1) * s.0.hypot(s.1)).max(1e-300);
    if den.abs() <= 1e-12 * scale {
        return None;
    }
    let qp = (q.0 - p.0, q.1 - p.1);
    let t = (qp.0 * s.1 - qp.1 * s.0) / den;
    let u = (qp.0 * r.1 - qp.1 * r.0) / den;
    let eps = 1e-9;
    (t > eps && t < 1.0 - eps && u > eps && u < 1.0 - eps).then_some((p.0 + t * r.0, p.1 + t * r.1))
}

pub fn section_crossings(segs: &[Segment]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for i in 0..segs.len() {
        for j in i + 1..segs.len() {
            if let Some(p) = segment_crossing((segs[i].0, segs[i].1), (segs[j].0, segs[j].1)) {
                out.push(p);
            }
        }
    }
    out
}

fn project(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.0 + t * dx, a.1 + t * dy)
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

pub fn snap(m: &Model, t: &Transform, at: (f64, f64), draft: &[(f64, f64)], grid: f64) -> Snap {
    let art = |p: (f64, f64)| t.to_art(p.0, p.1);

    let mut best: Option<(f64, Snap)> = None;
    let consider = |d: f64, s: Snap, best: &mut Option<(f64, Snap)>| {
        if d <= SNAP_RADIUS && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            *best = Some((d, s));
        }
    };
    for p in &m.points {
        let s = Snap {
            x: p.x,
            z: p.z,
            kind: SnapKind::Point,
            point: Some(p.id),
            draft: None,
            edge: None,
        };
        consider(dist(art((p.x, p.z)), at), s, &mut best);
    }
    for (i, p) in draft.iter().enumerate() {
        let s = Snap {
            x: p.0,
            z: p.1,
            kind: SnapKind::Point,
            point: None,
            draft: Some(i),
            edge: None,
        };
        consider(dist(art(*p), at), s, &mut best);
    }
    if let Some((_, s)) = best {
        return s;
    }

    let segs = section_segments(m);
    for p in section_crossings(&segs) {
        let s = Snap {
            x: p.0,
            z: p.1,
            kind: SnapKind::Crossing,
            point: None,
            draft: None,
            edge: None,
        };
        consider(dist(art(p), at), s, &mut best);
    }
    if let Some((_, s)) = best {
        return s;
    }

    let mut near: Option<(f64, (f64, f64), Edge)> = None;
    for (a, b, e) in &segs {
        let d = segment_distance(at, art(*a), art(*b));
        if d <= EDGE_RADIUS && near.is_none_or(|(bd, _, _)| d < bd) {
            let w = t.to_world(at.0, at.1);
            near = Some((d, project(w, *a, *b), *e));
        }
    }
    if let Some((_, p, e)) = near {
        return Snap {
            x: p.0,
            z: p.1,
            kind: SnapKind::OnSegment,
            point: None,
            draft: None,
            edge: Some(e),
        };
    }

    let (x, z) = t.to_world(at.0, at.1);
    Snap {
        x: round_to(x, grid),
        z: round_to(z, grid),
        kind: SnapKind::Grid,
        point: None,
        draft: None,
        edge: None,
    }
}
