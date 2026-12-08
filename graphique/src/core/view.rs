use std::f64::consts::{FRAC_PI_2, PI, TAU};

use slope::{
    FsMap, Load, Method, MethodResult, Model, PoreCondition, Reinforcement, Search, Situation,
    SituationKind, SurfaceGeometry, SurfaceResult,
};

use super::crack::crack_of;
pub use super::display::arrow_pixels;
use super::display::{Align, DisplayList, Marker, Prim, Role};
use super::format::{format_number, format_quantity, format_round, nice_near, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::palette::*;
use super::raster::{pixel_of, text_width, Canvas, Pattern};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub xmin: f64,
    pub xmax: f64,
    pub zmin: f64,
    pub zmax: f64,
}

impl BBox {
    pub const EMPTY: BBox = BBox {
        xmin: f64::INFINITY,
        xmax: f64::NEG_INFINITY,
        zmin: f64::INFINITY,
        zmax: f64::NEG_INFINITY,
    };

    pub fn include(&mut self, x: f64, z: f64) {
        if x.is_finite() && z.is_finite() {
            self.xmin = self.xmin.min(x);
            self.xmax = self.xmax.max(x);
            self.zmin = self.zmin.min(z);
            self.zmax = self.zmax.max(z);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.xmin > self.xmax || self.zmin > self.zmax
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Margins {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub scale: f64,
    pub ox: f64,
    pub oy: f64,
}

impl Transform {
    pub fn to_art(&self, x: f64, z: f64) -> (f64, f64) {
        (self.ox + x * self.scale, self.oy - z * self.scale)
    }

    pub fn to_pixel(&self, x: f64, z: f64) -> (i32, i32) {
        let (ax, ay) = self.to_art(x, z);
        pixel_of(ax, ay)
    }

    pub fn to_world(&self, ax: f64, ay: f64) -> (f64, f64) {
        ((ax - self.ox) / self.scale, (self.oy - ay) / self.scale)
    }
}

pub fn fit(b: &BBox, w: i32, h: i32, m: Margins) -> Transform {
    let b = if b.is_empty() {
        BBox {
            xmin: 0.0,
            xmax: 1.0,
            zmin: 0.0,
            zmax: 1.0,
        }
    } else {
        *b
    };
    let aw = (w - m.left - m.right).max(1) as f64;
    let ah = (h - m.top - m.bottom).max(1) as f64;
    let bw = (b.xmax - b.xmin).max(1e-9);
    let bh = (b.zmax - b.zmin).max(1e-9);
    let (bw, bh) = if bw <= 1e-9 && bh <= 1e-9 {
        (1.0, 1.0)
    } else {
        (bw, bh)
    };
    let scale = (aw / bw).min(ah / bh);
    let (xc, zc) = ((b.xmin + b.xmax) / 2.0, (b.zmin + b.zmax) / 2.0);
    Transform {
        scale,
        ox: m.left as f64 + aw / 2.0 - xc * scale,
        oy: m.top as f64 + ah / 2.0 + zc * scale,
    }
}

pub fn ground_surface(model: &Model) -> Vec<(f64, f64)> {
    let polys: Vec<Vec<(f64, f64)>> = model
        .regions
        .iter()
        .filter_map(|r| model.region_polygon(r))
        .filter(|p| p.len() >= 3)
        .collect();
    let mut edges = Vec::new();
    let mut xs = Vec::new();
    for p in &polys {
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            xs.push(a.0);
            if (a.0 - b.0).abs() > 1e-12 {
                edges.push(if a.0 < b.0 { (a, b) } else { (b, a) });
            }
        }
    }
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let on = |e: &((f64, f64), (f64, f64)), x: f64| {
        let ((x0, z0), (x1, z1)) = *e;
        z0 + (x - x0) * (z1 - z0) / (x1 - x0)
    };
    let mut out: Vec<(f64, f64)> = Vec::new();
    for w in xs.windows(2) {
        let (xa, xb) = (w[0], w[1]);
        let xm = 0.5 * (xa + xb);
        let top = edges
            .iter()
            .filter(|e| e.0 .0 <= xa + 1e-9 && e.1 .0 >= xb - 1e-9)
            .max_by(|e, f| on(e, xm).total_cmp(&on(f, xm)));
        if let Some(e) = top {
            for p in [(xa, on(e, xa)), (xb, on(e, xb))] {
                let same = out
                    .last()
                    .is_some_and(|q| (q.0 - p.0).abs() <= 1e-9 && (q.1 - p.1).abs() <= 1e-9);
                if !same {
                    out.push(p);
                }
            }
        }
    }
    out
}

pub fn polyline_z(pts: &[(f64, f64)], x: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for w in pts.windows(2) {
        let ((x0, z0), (x1, z1)) = (w[0], w[1]);
        let (lo, hi) = (x0.min(x1), x0.max(x1));
        if x < lo - 1e-12 || x > hi + 1e-12 {
            continue;
        }
        let z = if (x1 - x0).abs() <= 1e-12 {
            z0.max(z1)
        } else {
            z0 + (x - x0) * (z1 - z0) / (x1 - x0)
        };
        best = Some(best.map_or(z, |b: f64| b.max(z)));
    }
    if pts.len() == 1 && (pts[0].0 - x).abs() <= 1e-12 {
        return Some(pts[0].1);
    }
    best
}

pub fn water_z(pts: &[(f64, f64)], x: f64) -> Option<f64> {
    let (first, last) = (pts.first()?, pts.last()?);
    if x <= first.0 {
        return Some(first.1);
    }
    if x >= last.0 {
        return Some(last.1);
    }
    polyline_z(pts, x)
}

pub fn water_polyline(pts: &[(f64, f64)], x0: f64, x1: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    if pts.is_empty() || x1 <= x0 {
        return out;
    }
    out.push((x0, water_z(pts, x0).unwrap_or(0.0)));
    out.extend(pts.iter().copied().filter(|p| p.0 > x0 && p.0 < x1));
    out.push((x1, water_z(pts, x1).unwrap_or(0.0)));
    out
}

pub fn situation_water_lines(s: &Situation) -> Vec<u32> {
    let mut ids: Vec<u32> = s.water.phreatic.into_iter().collect();
    for o in &s.water.soils {
        if let PoreCondition::Line { line } = o.condition {
            if !ids.contains(&line) {
                ids.push(line);
            }
        }
    }
    ids
}

pub fn crossings(a: &[(f64, f64)], b: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for s in a.windows(2) {
        for t in b.windows(2) {
            let (p, r) = (s[0], (s[1].0 - s[0].0, s[1].1 - s[0].1));
            let (q, u) = (t[0], (t[1].0 - t[0].0, t[1].1 - t[0].1));
            let den = r.0 * u.1 - r.1 * u.0;
            if den.abs() < 1e-15 {
                continue;
            }
            let qp = (q.0 - p.0, q.1 - p.1);
            let ta = (qp.0 * u.1 - qp.1 * u.0) / den;
            let tb = (qp.0 * r.1 - qp.1 * r.0) / den;
            if (0.0..=1.0).contains(&ta) && (0.0..=1.0).contains(&tb) {
                out.push((p.0 + ta * r.0, p.1 + ta * r.1));
            }
        }
    }
    out.sort_by(|p, q| p.0.total_cmp(&q.0));
    out.dedup_by(|p, q| (p.0 - q.0).abs() < 1e-9 && (p.1 - q.1).abs() < 1e-9);
    out
}

pub fn ponds(water: &[(f64, f64)], ground: &[(f64, f64)]) -> Vec<Vec<(f64, f64)>> {
    let mut xs: Vec<f64> = water.iter().chain(ground.iter()).map(|p| p.0).collect();
    xs.extend(crossings(water, ground).iter().map(|p| p.0));
    let (lo, hi) = match (ground.first(), ground.last()) {
        (Some(a), Some(b)) => (a.0, b.0),
        _ => return Vec::new(),
    };
    xs.retain(|x| *x >= lo && *x <= hi);
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
    let above = |x: f64| match (water_z(water, x), polyline_z(ground, x)) {
        (Some(w), Some(g)) => w > g + 1e-9,
        _ => false,
    };
    let mut out = Vec::new();
    let mut run: Vec<f64> = Vec::new();
    let flush = |run: &mut Vec<f64>, out: &mut Vec<Vec<(f64, f64)>>| {
        if run.len() >= 2 {
            let mut poly: Vec<(f64, f64)> = run
                .iter()
                .map(|&x| (x, water_z(water, x).unwrap_or(0.0)))
                .collect();
            poly.extend(
                run.iter()
                    .rev()
                    .map(|&x| (x, polyline_z(ground, x).unwrap_or(0.0))),
            );
            out.push(poly);
        }
        run.clear();
    };
    for w in xs.windows(2) {
        if above(0.5 * (w[0] + w[1])) {
            if run.is_empty() {
                run.push(w[0]);
            }
            run.push(w[1]);
        } else {
            flush(&mut run, &mut out);
        }
    }
    flush(&mut run, &mut out);
    out
}

pub fn water_markers(water: &[(f64, f64)], ground: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let c = crossings(water, ground);
    if !c.is_empty() {
        return c;
    }
    match (water.first(), water.last()) {
        (Some(a), Some(b)) => {
            let x = 0.5 * (a.0 + b.0);
            vec![(x, water_z(water, x).unwrap_or(a.1))]
        }
        _ => Vec::new(),
    }
}

pub fn into_slope(ground: &[(f64, f64)]) -> f64 {
    match (ground.first(), ground.last()) {
        (Some(a), Some(b)) if b.1 < a.1 => -1.0,
        _ => 1.0,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReinforcementShape {
    Nail {
        head: (f64, f64),
        end: (f64, f64),
    },

    Anchor {
        head: (f64, f64),
        free_end: (f64, f64),
        end: (f64, f64),
    },
    Geosynthetic {
        a: (f64, f64),
        b: (f64, f64),
    },
    Pile {
        top: (f64, f64),
        bottom: (f64, f64),
    },
}

pub fn reinforcement_shape(r: &Reinforcement, side: f64) -> ReinforcementShape {
    let along = |head: (f64, f64), angle: f64, l: f64| {
        (head.0 + side * l * angle.cos(), head.1 - l * angle.sin())
    };
    match r {
        Reinforcement::Nail {
            head,
            angle,
            length,
            ..
        } => ReinforcementShape::Nail {
            head: *head,
            end: along(*head, *angle, *length),
        },
        Reinforcement::Anchor {
            head,
            angle,
            free_length,
            bond_length,
            ..
        } => ReinforcementShape::Anchor {
            head: *head,
            free_end: along(*head, *angle, *free_length),
            end: along(*head, *angle, free_length + bond_length),
        },
        Reinforcement::Geosynthetic { z, x1, x2, .. } => ReinforcementShape::Geosynthetic {
            a: (*x1, *z),
            b: (*x2, *z),
        },
        Reinforcement::Pile {
            x, z_top, z_bottom, ..
        } => ReinforcementShape::Pile {
            top: (*x, *z_top),
            bottom: (*x, *z_bottom),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FsStep {
    Failure,

    BelowRequired,

    Marginal,

    Adequate,

    Safe,
}

impl FsStep {
    pub const ALL: [FsStep; 5] = [
        FsStep::Failure,
        FsStep::BelowRequired,
        FsStep::Marginal,
        FsStep::Adequate,
        FsStep::Safe,
    ];

    pub fn colour(self) -> Rgb {
        match self {
            FsStep::Failure => PINK,
            FsStep::BelowRequired => ORANGE,
            FsStep::Marginal => YELLOW,
            FsStep::Adequate => GREEN,
            FsStep::Safe => BLUE,
        }
    }
}

pub fn fs_bounds(required: f64) -> [f64; 4] {
    [1.0, required, 1.25 * required, 1.5 * required]
}

pub fn fs_step(fs: f64, required: f64) -> FsStep {
    let b = fs_bounds(required);
    if fs < b[0] {
        FsStep::Failure
    } else if fs < b[1] {
        FsStep::BelowRequired
    } else if fs < b[2] {
        FsStep::Marginal
    } else if fs < b[3] {
        FsStep::Adequate
    } else {
        FsStep::Safe
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapCell {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub fs: Option<f64>,
}

fn cell_edges(v: &[f64], pad: f64) -> Vec<f64> {
    let n = v.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![v[0] - pad, v[0] + pad];
    }
    let mut e = Vec::with_capacity(n + 1);
    e.push(v[0] - 0.5 * (v[1] - v[0]));
    for w in v.windows(2) {
        e.push(0.5 * (w[0] + w[1]));
    }
    e.push(v[n - 1] + 0.5 * (v[n - 1] - v[n - 2]));
    e
}

pub fn fs_map_cells(map: &FsMap, t: &Transform) -> Vec<MapCell> {
    let pad = 4.0 / t.scale;
    let ex: Vec<i32> = cell_edges(&map.xs, pad)
        .iter()
        .map(|x| t.to_art(*x, 0.0).0.round() as i32)
        .collect();
    let ez: Vec<i32> = cell_edges(&map.zs, pad)
        .iter()
        .map(|z| t.to_art(0.0, *z).1.round() as i32)
        .collect();
    let nx = map.xs.len();
    let mut out = Vec::new();
    for iz in 0..map.zs.len() {
        for ix in 0..nx {
            let (xa, xb) = (ex[ix].min(ex[ix + 1]), ex[ix].max(ex[ix + 1]));
            let (ya, yb) = (ez[iz].min(ez[iz + 1]), ez[iz].max(ez[iz + 1]));
            out.push(MapCell {
                x: xa,
                y: ya,
                w: xb - xa,
                h: yb - ya,
                fs: map.fs.get(iz * nx + ix).copied().flatten(),
            });
        }
    }
    out
}

pub fn legend_entries(required: f64, lang: Lang) -> Vec<(Rgb, String)> {
    let b = fs_bounds(required);
    let f = |v: f64| format_number(v, lang);
    let mut out = vec![(
        FsStep::Safe.colour(),
        trf(lang, Key::LegendAbove, &[&f(b[3])]),
    )];
    for (i, step) in FsStep::ALL[..4].iter().enumerate().rev() {
        out.push((step.colour(), trf(lang, Key::LegendBelow, &[&f(b[i])])));
    }
    out
}

pub fn legend_origin(w: i32, required: f64, lang: Lang) -> (i32, i32) {
    let widest = legend_entries(required, lang)
        .iter()
        .map(|e| text_width(&e.1, 1))
        .chain(std::iter::once(text_width(tr(lang, Key::FsLegend), 1) - 12))
        .max()
        .unwrap_or(0);
    (w - 12 - widest - 6, 30)
}

pub const LEGEND_SWATCH: i32 = 8;
pub const LEGEND_PITCH: i32 = 9;

pub fn map_cell_colours(step: FsStep) -> (Rgb, Rgb) {
    (
        BG_TOP.mix(step.colour(), 0.2),
        BG_TOP.mix(step.colour(), 0.5),
    )
}

pub fn circle_arc_world(
    (xc, zc): (f64, f64),
    r: f64,
    from: (f64, f64),
    to: (f64, f64),
    n: usize,
) -> Vec<(f64, f64)> {
    let ang = |p: (f64, f64)| {
        let a = (p.1 - zc).atan2(p.0 - xc);
        if a >= FRAC_PI_2 {
            a - TAU
        } else {
            a
        }
    };
    let (a0, a1) = (ang(from), ang(to));
    let n = n.max(1);
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f64 / n as f64;
            (xc + r * a.cos(), zc + r * a.sin())
        })
        .collect()
}

fn segment_circle(a: (f64, f64), b: (f64, f64), c: (f64, f64), r: f64) -> Vec<f64> {
    let d = (b.0 - a.0, b.1 - a.1);
    let f = (a.0 - c.0, a.1 - c.1);
    let qa = d.0 * d.0 + d.1 * d.1;
    if qa <= 0.0 {
        return Vec::new();
    }
    let qb = 2.0 * (f.0 * d.0 + f.1 * d.1);
    let qc = f.0 * f.0 + f.1 * f.1 - r * r;
    let disc = qb * qb - 4.0 * qa * qc;
    if disc < 0.0 {
        return Vec::new();
    }
    let s = disc.sqrt();
    [(-qb - s) / (2.0 * qa), (-qb + s) / (2.0 * qa)]
        .into_iter()
        .filter(|t| (0.0..=1.0).contains(t))
        .collect()
}

pub fn circle_ground_ends(
    ground: &[(f64, f64)],
    centre: (f64, f64),
    r: f64,
) -> Option<((f64, f64), (f64, f64))> {
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for w in ground.windows(2) {
        for t in segment_circle(w[0], w[1], centre, r) {
            pts.push((
                w[0].0 + t * (w[1].0 - w[0].0),
                w[0].1 + t * (w[1].1 - w[0].1),
            ));
        }
    }
    let l = pts.iter().copied().min_by(|p, q| p.0.total_cmp(&q.0))?;
    let h = pts.iter().copied().max_by(|p, q| p.0.total_cmp(&q.0))?;
    ((h.0 - l.0) > 1e-9).then_some((l, h))
}

fn arc_samples(r: f64, from: (f64, f64), to: (f64, f64), centre: (f64, f64), s: f64) -> usize {
    let a0 = (from.1 - centre.1).atan2(from.0 - centre.0);
    let a1 = (to.1 - centre.1).atan2(to.0 - centre.0);
    let sweep = (a1 - a0).abs().max(PI);
    (r * s * sweep).ceil().clamp(2.0, 20_000.0) as usize
}

pub fn surface_polyline(
    g: &SurfaceGeometry,
    from: (f64, f64),
    to: (f64, f64),
    t: &Transform,
) -> Vec<(f64, f64)> {
    match g {
        SurfaceGeometry::Circle { xc, zc, r } => {
            let n = arc_samples(*r, from, to, (*xc, *zc), t.scale);
            circle_arc_world((*xc, *zc), *r, from, to, n)
        }
        SurfaceGeometry::Polyline { points } => points.clone(),
    }
}

pub fn slice_edges(s: &SurfaceResult) -> Vec<((f64, f64), (f64, f64))> {
    let mut out = Vec::new();
    for sl in &s.slices {
        out.push(((sl.x_left, sl.z_base_left), (sl.x_left, sl.z_top_left)));
    }
    if let Some(sl) = s.slices.last() {
        out.push(((sl.x_right, sl.z_base_right), (sl.x_right, sl.z_top_right)));
    }
    out.retain(|(b, t)| (t.1 - b.1).abs() > 1e-9);
    out
}

pub fn slide_arrow(
    art: &[(f64, f64)],
    centre: Option<(f64, f64)>,
) -> Option<((f64, f64), (f64, f64))> {
    if art.len() < 2 {
        return None;
    }
    let seg: Vec<f64> = art
        .windows(2)
        .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
        .collect();
    let total: f64 = seg.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let mut acc = 0.0;
    for (i, l) in seg.iter().enumerate() {
        if acc + l >= total / 2.0 && *l > 0.0 {
            let u = (total / 2.0 - acc) / l;
            let (a, b) = (art[i], art[i + 1]);
            let p = (a.0 + u * (b.0 - a.0), a.1 + u * (b.1 - a.1));
            let d = ((b.0 - a.0) / l, (b.1 - a.1) / l);
            let n = match centre {
                Some(c) => {
                    let (nx, ny) = (p.0 - c.0, p.1 - c.1);
                    let nl = (nx * nx + ny * ny).sqrt().max(1e-12);
                    (nx / nl, ny / nl)
                }
                None => {
                    let (nx, ny) = (-d.1, d.0);
                    if ny >= 0.0 {
                        (nx, ny)
                    } else {
                        (-nx, -ny)
                    }
                }
            };
            let m = (p.0 + 5.0 * n.0, p.1 + 5.0 * n.1);
            return Some((
                (m.0 - 6.0 * d.0, m.1 - 6.0 * d.1),
                (m.0 + 6.0 * d.0, m.1 + 6.0 * d.1),
            ));
        }
        acc += l;
    }
    None
}

pub fn label_box(x: i32, baseline: i32, text_w: i32) -> (i32, i32, i32, i32) {
    (x - 4, baseline - 10, x + text_w + 4, baseline + 3)
}

fn boxes_overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

pub fn fs_label_position(
    g: &SurfaceGeometry,
    t: &Transform,
    text_w: i32,
    (w, h): (i32, i32),
    taken: &[(i32, i32, i32, i32)],
) -> (i32, i32) {
    let candidates: Vec<(i32, i32)> = match g {
        SurfaceGeometry::Circle { xc, zc, .. } => {
            let (px, py) = t.to_pixel(*xc, *zc);
            vec![
                (px + 6, py - 3),
                (px - 6 - text_w, py - 3),
                (px + 6, py + 13),
                (px - 6 - text_w, py + 13),
            ]
        }
        SurfaceGeometry::Polyline { points } => {
            let low = points
                .iter()
                .copied()
                .min_by(|p, q| p.1.total_cmp(&q.1))
                .unwrap_or((0.0, 0.0));
            let (px, py) = t.to_pixel(low.0, low.1);
            vec![(px - text_w / 2, py + 14), (px - text_w / 2, py - 6)]
        }
    };
    let placed: Vec<(i32, i32)> = candidates
        .iter()
        .map(|&(x, y)| clamp_label(x, y, text_w, w, h))
        .collect();
    placed
        .iter()
        .copied()
        .find(|&(x, y)| {
            let b = label_box(x, y, text_w);
            !taken.iter().any(|o| boxes_overlap(b, *o))
        })
        .unwrap_or(placed[0])
}

pub fn clamp_label(x: i32, baseline: i32, text_w: i32, w: i32, h: i32) -> (i32, i32) {
    (x.min(w - text_w - 2).max(2), baseline.min(h - 4).max(10))
}

pub const LABEL_STEP: i32 = 13;

pub fn place_labels(
    labels: &[(i32, i32, i32)],
    taken: &mut Vec<(i32, i32, i32, i32)>,
    (w, h): (i32, i32),
) -> Vec<(i32, i32)> {
    let mut out = Vec::with_capacity(labels.len());
    for &(x, y, tw) in labels {
        let mut cands = vec![(x, y)];
        cands.extend((1..=6).map(|k| (x, y - k * LABEL_STEP)));
        let dx = tw / 2 + 6;
        cands.extend([(x + dx, y), (x - dx, y)]);
        cands.extend((1..=3).map(|k| (x, y + k * LABEL_STEP)));
        let placed: Vec<(i32, i32)> = cands
            .iter()
            .map(|&(a, b)| clamp_label(a, b, tw, w, h))
            .collect();
        let at = placed
            .iter()
            .copied()
            .find(|&(a, b)| {
                let bx = label_box(a, b, tw);
                !taken.iter().any(|o| boxes_overlap(bx, *o))
            })
            .unwrap_or(placed[0]);
        taken.push(label_box(at.0, at.1, tw));
        out.push(at);
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoadShape {
    pub arrows: Vec<((f64, f64), (f64, f64))>,
    pub top: Vec<(f64, f64)>,
    pub label: String,
    pub label_at: (i32, i32),
}

pub const STRIP_ARROW: f64 = 18.0;

pub const LINE_ARROW: f64 = 20.0;

fn tip_at(ground: &[(f64, f64)], t: &Transform, x: f64) -> Option<(f64, f64)> {
    let z = polyline_z(ground, x)?;
    let (ax, ay) = t.to_art(x, z);
    Some((ax, ay.floor() - 0.5))
}

pub fn strip_load_shape(
    (x1, x2, q1, q2): (f64, f64, f64, f64),
    qmax: f64,
    ground: &[(f64, f64)],
    t: &Transform,
    lang: Lang,
) -> Option<LoadShape> {
    let (xa, xb, qa, qb) = if x1 <= x2 {
        (x1, x2, q1, q2)
    } else {
        (x2, x1, q2, q1)
    };
    let width = (xb - xa) * t.scale;
    let n = ((width / 8.0).round() as usize).max(1);
    let len = |q: f64| {
        if qmax > 0.0 {
            STRIP_ARROW * q.abs() / qmax
        } else {
            0.0
        }
    };
    let mut arrows = Vec::new();
    let mut top = Vec::new();
    for i in 0..=n {
        let u = i as f64 / n as f64;
        let x = xa + u * (xb - xa);
        let q = qa + u * (qb - qa);
        let tip = tip_at(ground, t, x)?;
        let l = len(q);
        let tail = (tip.0, tip.1 - l.max(0.0));
        top.push(tail);
        if l >= 3.0 {
            arrows.push(if q >= 0.0 { (tail, tip) } else { (tip, tail) });
        }
    }
    let unit = Unit::Pressure;
    let label = if (qa - qb).abs() <= 1e-9 * qa.abs().max(qb.abs()).max(1.0) {
        format_quantity(qa, unit, lang)
    } else {
        let a = format_number(unit.to_display(qa), lang);
        trf(
            lang,
            Key::LoadRange,
            &[&a, &format_quantity(qb, unit, lang)],
        )
    };
    let lw = text_width(&label, 1);
    let ytop = top.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let xmid = 0.5 * (top[0].0 + top[top.len() - 1].0);
    Some(LoadShape {
        arrows,
        top,
        label_at: (
            (xmid - lw as f64 / 2.0).round() as i32,
            ytop.floor() as i32 - 3,
        ),
        label,
    })
}

pub fn line_load_shape(
    (x, fx, fz): (f64, f64, f64),
    ground: &[(f64, f64)],
    t: &Transform,
    lang: Lang,
) -> Option<LoadShape> {
    let tip = tip_at(ground, t, x)?;
    let m = (fx * fx + fz * fz).sqrt();

    let (dx, dy) = if m > 0.0 {
        (fx / m, fz / m)
    } else {
        (0.0, 1.0)
    };
    let tail = (tip.0 - LINE_ARROW * dx, tip.1 - LINE_ARROW * dy);
    let label = format_quantity(m, Unit::LineForce, lang);
    let lw = text_width(&label, 1);
    let label_at = if dy > 0.3 {
        (
            (tail.0 - lw as f64 / 2.0).round() as i32,
            tail.1.floor() as i32 - 3,
        )
    } else if dx >= 0.0 {
        (
            (tail.0 - lw as f64 - 3.0).round() as i32,
            tail.1.round() as i32 + 3,
        )
    } else {
        ((tail.0 + 3.0).round() as i32, tail.1.round() as i32 + 3)
    };
    Some(LoadShape {
        arrows: vec![(tail, tip)],
        top: Vec::new(),
        label,
        label_at,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScaleBar {
    pub value: f64,

    pub x0: i32,
    pub x1: i32,
    pub y: i32,
    pub label: String,
}

pub fn scale_bar(t: &Transform, w: i32, h: i32, lang: Lang) -> Option<ScaleBar> {
    let v = nice_near(40.0 / t.scale);
    let len = (v * t.scale).round() as i32;
    if v <= 0.0 || len < 4 {
        return None;
    }
    let x1 = w - 12;
    Some(ScaleBar {
        value: v,
        x0: x1 - len,
        x1,
        y: h - 12,
        label: format!("{} {}", format_round(v, lang), Unit::Length.symbol()),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Triad {
    pub origin: (i32, i32),
    pub x_tip: (i32, i32),
    pub z_tip: (i32, i32),

    pub x_label: (i32, i32),
    pub z_label: (i32, i32),
}

pub fn triad(h: i32) -> Triad {
    let o = (20, h - 20);
    Triad {
        origin: o,
        x_tip: (o.0 + 12, o.1),
        z_tip: (o.0, o.1 - 12),
        x_label: (o.0 + 14, o.1 + 3),
        z_label: (o.0 - 2, o.1 - 14),
    }
}

pub fn method_name(m: Method, lang: Lang) -> &'static str {
    tr(
        lang,
        match m {
            Method::Fellenius => Key::MethodFellenius,
            Method::Bishop => Key::MethodBishop,
            Method::Janbu => Key::MethodJanbu,
            Method::Spencer => Key::MethodSpencer,
            Method::MorgensternPrice => Key::MethodMorgensternPrice,
            Method::FelleniusModified => Key::MethodFelleniusModified,
            Method::Perturbations => Key::MethodPerturbations,
        },
    )
}

pub fn situation_label(s: &Situation, lang: Lang) -> String {
    if !s.name.trim().is_empty() {
        return s.name.clone();
    }
    tr(
        lang,
        match s.kind {
            SituationKind::Durable => Key::KindDurable,
            SituationKind::Transient => Key::KindTransient,
            SituationKind::Accidental => Key::KindAccidental,
            SituationKind::Seismic => Key::KindSeismic,
        },
    )
    .to_string()
}

pub fn title_text(
    model: &Model,
    situation: Option<&Situation>,
    result: Option<&MethodResult>,
    lang: Lang,
) -> String {
    let sit = situation.map(|s| situation_label(s, lang));
    if let Some(r) = result {
        let sit = sit.unwrap_or_else(|| tr(lang, Key::Untitled).to_string());
        let m = method_name(r.method, lang);
        return match r.fs {
            Some(fs) => trf(lang, Key::Title3, &[&sit, m, &format_number(fs, lang)]),
            None => trf(lang, Key::Title3NoFs, &[&sit, m]),
        };
    }
    let title = model.title.trim();
    match (title.is_empty(), sit) {
        (false, Some(s)) => trf(lang, Key::Title2, &[title, &s]),
        (false, None) => title.to_string(),
        (true, Some(s)) => s,
        (true, None) => String::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Entity {
    Point(u32),
    Region(u32),
    WaterLine(u32),
    Reinforcement(u32),

    Load(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ViewOptions {
    pub lang: Lang,

    pub situation: Option<u32>,
    pub selection: Vec<Entity>,

    pub show_grid: bool,

    pub show_fs_map: bool,

    pub show_trials: bool,

    pub show_slices: bool,

    pub zoom: f64,

    pub pan: (f64, f64),

    pub crack_water: Option<f64>,

    pub ghosts: Vec<Vec<(f64, f64)>>,

    pub pore_grid: Option<u32>,

    pub grid_fill: bool,

    pub traces: Vec<Trace>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    pub pts: Vec<(f64, f64)>,
    pub colour: Rgb,
    pub dash: Option<(i32, i32)>,
    pub label: String,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            lang: Lang::Fr,
            situation: None,
            selection: Vec::new(),
            show_grid: true,
            show_fs_map: true,
            show_trials: false,
            show_slices: true,
            zoom: 1.0,
            pan: (0.0, 0.0),
            crack_water: None,
            ghosts: Vec::new(),
            pore_grid: None,
            grid_fill: false,
            traces: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub transform: Transform,
    pub ground: Vec<(f64, f64)>,
}

pub fn shown_situation<'m>(model: &'m Model, opts: &ViewOptions) -> Option<&'m Situation> {
    opts.situation
        .and_then(|id| model.situation(id))
        .or_else(|| model.situations.first())
}

pub fn grid_centres(model: &Model, result: Option<&MethodResult>) -> Vec<(f64, f64)> {
    if let Some(m) = result.and_then(|r| r.fs_map.as_ref()) {
        return m
            .zs
            .iter()
            .flat_map(|z| m.xs.iter().map(move |x| (*x, *z)))
            .collect();
    }
    let mut s = &model.calculation.search;
    while let Search::NonCircular { start, .. } = s {
        s = start;
    }
    match s {
        Search::CircleGrid { x, z, .. } => {
            let lin = |(a, b, n): (f64, f64, u32)| -> Vec<f64> {
                if !a.is_finite() || !b.is_finite() || n == 0 {
                    return Vec::new();
                }
                if n == 1 {
                    return vec![a];
                }
                (0..n)
                    .map(|i| a + (b - a) * i as f64 / (n - 1) as f64)
                    .collect()
            };
            let (xs, zs) = (lin(*x), lin(*z));
            zs.iter()
                .flat_map(|z| xs.iter().map(move |x| (*x, *z)))
                .collect()
        }
        _ => Vec::new(),
    }
}

pub fn scene_bbox(model: &Model, result: Option<&MethodResult>) -> BBox {
    let mut b = BBox::EMPTY;
    for r in &model.regions {
        for p in model.region_polygon(r).unwrap_or_default() {
            b.include(p.0, p.1);
        }
    }
    if b.is_empty() {
        for p in &model.points {
            b.include(p.x, p.z);
        }
    }
    let side = into_slope(&ground_surface(model));
    for r in &model.reinforcements {
        match reinforcement_shape(r, side) {
            ReinforcementShape::Nail { head, end } => {
                b.include(head.0, head.1);
                b.include(end.0, end.1);
            }
            ReinforcementShape::Anchor { head, end, .. } => {
                b.include(head.0, head.1);
                b.include(end.0, end.1);
            }
            ReinforcementShape::Geosynthetic { a, b: e } => {
                b.include(a.0, a.1);
                b.include(e.0, e.1);
            }
            ReinforcementShape::Pile { top, bottom } => {
                b.include(top.0, top.1);
                b.include(bottom.0, bottom.1);
            }
        }
    }
    for (x, z) in grid_centres(model, result) {
        b.include(x, z);
    }
    if let Some(c) = result.and_then(|r| r.critical.as_ref()) {
        b.include(c.entry.0, c.entry.1);
        b.include(c.exit.0, c.exit.1);
        if let SurfaceGeometry::Circle { xc, zc, .. } = c.surface {
            b.include(xc, zc);
        }
    }
    b
}

pub fn view_margins(model: &Model, result: Option<&MethodResult>, opts: &ViewOptions) -> Margins {
    let loads = shown_situation(model, opts).is_some_and(|s| !s.loads.is_empty());
    let legend = opts.show_fs_map && result.is_some_and(|r| r.fs_map.is_some());
    Margins {
        left: 20,
        right: if legend { 76 } else { 20 },
        top: if loads { 30 + STRIP_ARROW as i32 } else { 26 },
        bottom: 34,
    }
}

pub fn view_transform(
    w: i32,
    h: i32,
    model: &Model,
    result: Option<&MethodResult>,
    opts: &ViewOptions,
) -> Transform {
    let mut b = scene_bbox(model, result);
    for (x, z) in opts.ghosts.iter().flatten() {
        b.include(*x, *z);
    }
    let t = fit(&b, w, h, view_margins(model, result, opts));
    zoom_transform(&t, w, h, opts.zoom, opts.pan)
}

pub fn zoom_transform(t: &Transform, w: i32, h: i32, zoom: f64, pan: (f64, f64)) -> Transform {
    let k = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    Transform {
        scale: t.scale * k,
        ox: cx + (t.ox - cx) * k + pan.0,
        oy: cy + (t.oy - cy) * k + pan.1,
    }
}

pub fn pan_for_zoom_at(
    w: i32,
    h: i32,
    at: (f64, f64),
    z0: f64,
    z1: f64,
    pan: (f64, f64),
) -> (f64, f64) {
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let r = z1 / z0;
    (
        at.0 - cx - (at.0 - cx - pan.0) * r,
        at.1 - cy - (at.1 - cy - pan.1) * r,
    )
}

pub fn region_colours(soil: Rgb, dimmed: bool) -> (Rgb, Rgb, Rgb) {
    if dimmed {
        (BG_TOP.mix(soil, 0.22), BG_TOP.mix(soil, 0.4), STEEL_DARK)
    } else {
        (BG_TOP.mix(soil, 0.35), BG_TOP.mix(soil, 0.7), TEXT_SOFT)
    }
}

fn to_art_all(t: &Transform, pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    pts.iter().map(|p| t.to_art(p.0, p.1)).collect()
}

pub fn fs_label_align(g: &SurfaceGeometry, t: &Transform, x: i32, text_w: i32) -> Align {
    match g {
        SurfaceGeometry::Circle { xc, zc, .. } => {
            if x + text_w <= t.to_pixel(*xc, *zc).0 {
                Align::Right
            } else {
                Align::Left
            }
        }
        SurfaceGeometry::Polyline { .. } => Align::Centre,
    }
}

fn line(
    l: &mut DisplayList,
    role: Role,
    pts: Vec<(f64, f64)>,
    colour: Rgb,
    dash: Option<(i32, i32)>,
) {
    l.push(
        role,
        Prim::Polyline {
            pts,
            colour,
            width: 1,
            dash,
        },
    );
}

fn marker(l: &mut DisplayList, role: Role, at: (f64, f64), m: Marker, colour: Rgb) {
    l.push(
        role,
        Prim::Marker {
            at,
            marker: m,
            colour,
        },
    );
}

pub fn section_list(
    w: i32,
    h: i32,
    model: &Model,
    result: Option<&MethodResult>,
    opts: &ViewOptions,
) -> (DisplayList, Scene) {
    let mut l = DisplayList::new(w, h);
    let (w, h) = (l.width, l.height);
    let lang = opts.lang;
    l.push(
        Role::Background,
        Prim::Background {
            top: BG_TOP,
            bottom: BG_BOTTOM,
            band: 4,
        },
    );
    let t = view_transform(w, h, model, result, opts);
    let ground = ground_surface(model);
    let situation = shown_situation(model, opts);
    let dimmed = result.is_some();
    let selected = |e: Entity| opts.selection.contains(&e);
    let required = result.map_or(1.5, |r| r.required);

    let map = result
        .and_then(|r| r.fs_map.as_ref())
        .filter(|_| opts.show_fs_map);
    if let Some(m) = map {
        for cell in fs_map_cells(m, &t) {
            if let Some(fs) = cell.fs {
                let (fill, dots) = map_cell_colours(fs_step(fs, required));
                for (colour, pattern) in [(fill, Pattern::Solid), (dots, Pattern::Hatch)] {
                    l.push(
                        Role::FsMap,
                        Prim::Rect {
                            x: cell.x,
                            y: cell.y,
                            w: cell.w,
                            h: cell.h,
                            colour,
                            pattern,
                        },
                    );
                }
            }
        }
    }

    let mut outlines: Vec<(Vec<(f64, f64)>, Rgb)> = Vec::new();
    for r in &model.regions {
        let Some(poly) = model.region_polygon(r) else {
            continue;
        };
        let soil: Rgb = model.soil(r.soil).map_or(MUTED, |s| s.color.into());
        let (fill, dots, outline) = region_colours(soil, dimmed);
        let art = to_art_all(&t, &poly);
        for (colour, pattern) in [(fill, Pattern::Solid), (dots, Pattern::Dots)] {
            l.push(
                Role::Region,
                Prim::Polygon {
                    pts: art.clone(),
                    colour,
                    pattern,
                },
            );
        }
        let mut closed = art;
        if let Some(first) = closed.first().copied() {
            closed.push(first);
        }
        let col = if selected(Entity::Region(r.id)) {
            YELLOW
        } else {
            outline
        };
        outlines.push((closed, col));
    }
    for (pts, col) in outlines.iter().filter(|o| o.1 != YELLOW) {
        line(&mut l, Role::RegionOutline, pts.clone(), *col, None);
    }

    for g in &opts.ghosts {
        let art = to_art_all(&t, g);
        l.push(
            Role::Ghost,
            Prim::Polygon {
                pts: art.clone(),
                colour: STEEL_DARK,
                pattern: Pattern::Dots,
            },
        );
        let mut closed = art;
        if let Some(first) = closed.first().copied() {
            closed.push(first);
        }
        line(&mut l, Role::Ghost, closed, MUTED, Some((2, 2)));
    }

    let grid = opts
        .pore_grid
        .or_else(|| situation.and_then(super::pore_grid::situation_grid))
        .and_then(|id| model.pore_grid(id));
    if let Some(g) = grid {
        let shape = super::pore_grid::grid_shape(g, model.gamma_w);
        let ramp = |u: f64| super::pore_grid::pressure_colour(u, shape.u_max);
        if opts.grid_fill {
            for (tri, u) in &shape.triangles {
                l.push(
                    Role::PoreGrid,
                    Prim::Polygon {
                        pts: to_art_all(&t, tri),
                        colour: ramp(*u),
                        pattern: Pattern::Solid,
                    },
                );
            }
        }
        for (a, b) in &shape.edges {
            line(
                &mut l,
                Role::PoreGrid,
                to_art_all(&t, &[*a, *b]),
                STEEL_DARK,
                Some((1, 2)),
            );
        }
        for (p, u) in &shape.points {
            marker(
                &mut l,
                Role::PoreGrid,
                t.to_art(p.0, p.1),
                Marker::Square { half: 1 },
                ramp(*u),
            );
        }
    }

    let (gx0, gx1) = match (ground.first(), ground.last()) {
        (Some(a), Some(b)) => (a.0, b.0),
        _ => (0.0, 0.0),
    };
    let mut markers = Vec::new();
    if let Some(s) = situation {
        for id in situation_water_lines(s) {
            let Some(wl) = model.water_line(id) else {
                continue;
            };
            let wline = water_polyline(&wl.points, gx0, gx1);
            for p in ponds(&wline, &ground) {
                l.push(
                    Role::Pond,
                    Prim::Polygon {
                        pts: to_art_all(&t, &p),
                        colour: BLUE_FILL,
                        pattern: Pattern::Hatch,
                    },
                );
            }
            let col = if selected(Entity::WaterLine(id)) {
                YELLOW
            } else {
                BLUE
            };
            line(&mut l, Role::WaterLine, to_art_all(&t, &wline), col, None);
            markers.extend(water_markers(&wline, &ground));
        }
    }

    let ground_col = if dimmed { STEEL } else { TEXT };
    line(
        &mut l,
        Role::Ground,
        to_art_all(&t, &ground),
        ground_col,
        None,
    );
    for (pts, col) in outlines.into_iter().filter(|o| o.1 == YELLOW) {
        line(&mut l, Role::RegionOutline, pts, col, None);
    }
    for m in markers {
        marker(
            &mut l,
            Role::WaterMarker,
            t.to_art(m.0, m.1),
            Marker::WaterTable,
            BLUE,
        );
    }

    if let Some(r) = result.filter(|_| opts.show_trials) {
        for trial in r.trials.iter().filter(|tr| tr.fs.is_some()) {
            let pts = match &trial.surface {
                SurfaceGeometry::Circle { xc, zc, r } => {
                    match circle_ground_ends(&ground, (*xc, *zc), *r) {
                        Some((a, b)) => surface_polyline(&trial.surface, a, b, &t),
                        None => continue,
                    }
                }
                SurfaceGeometry::Polyline { points } => points.clone(),
            };
            line(&mut l, Role::Trial, to_art_all(&t, &pts), STEEL_DARK, None);
        }
    }

    let side = into_slope(&ground);
    let rf = Role::Reinforcement;
    for r in &model.reinforcements {
        let active = situation.is_none_or(|s| !s.inactive_reinforcements.contains(&r.id()));
        let col = if selected(Entity::Reinforcement(r.id())) {
            YELLOW
        } else if active {
            PINK
        } else {
            STEEL_DARK
        };
        let art = |p: (f64, f64)| t.to_art(p.0, p.1);
        match reinforcement_shape(r, side) {
            ReinforcementShape::Nail { head, end } => {
                line(&mut l, rf, vec![art(head), art(end)], col, None);
                marker(&mut l, rf, art(head), Marker::Square { half: 1 }, col);
            }
            ReinforcementShape::Anchor {
                head,
                free_end,
                end,
            } => {
                line(&mut l, rf, vec![art(head), art(free_end)], col, None);
                l.push(
                    rf,
                    Prim::Polyline {
                        pts: vec![art(free_end), art(end)],
                        colour: col,
                        width: 3,
                        dash: None,
                    },
                );
                marker(&mut l, rf, art(head), Marker::Tick { half: 2 }, col);
            }
            ReinforcementShape::Geosynthetic { a, b } => {
                line(&mut l, rf, vec![art(a), art(b)], col, Some((3, 2)));
            }
            ReinforcementShape::Pile { top, bottom } => {
                let (a, b) = (art(top), art(bottom));
                for dx in [-1.0, 1.0] {
                    line(
                        &mut l,
                        rf,
                        vec![(a.0 + dx, a.1), (b.0 + dx, b.1)],
                        col,
                        None,
                    );
                }
                line(
                    &mut l,
                    rf,
                    vec![(a.0 - 1.0, a.1), (a.0 + 1.0, a.1)],
                    col,
                    None,
                );
            }
        }
    }

    for p in &model.points {
        let col = if selected(Entity::Point(p.id)) {
            YELLOW
        } else if dimmed {
            STEEL_DARK
        } else {
            TEXT_SOFT
        };
        marker(
            &mut l,
            Role::Point,
            t.to_art(p.x, p.z),
            Marker::Square { half: 1 },
            col,
        );
    }

    if opts.show_grid {
        let mapped: Vec<(f64, f64)> = map
            .map(|m| {
                let nx = m.xs.len();
                m.zs.iter()
                    .enumerate()
                    .flat_map(|(iz, z)| {
                        m.xs.iter()
                            .enumerate()
                            .filter(move |(ix, _)| {
                                m.fs.get(iz * nx + ix).copied().flatten().is_some()
                            })
                            .map(move |(_, x)| (*x, *z))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (x, z) in grid_centres(model, result) {
            if !mapped.contains(&(x, z)) {
                marker(
                    &mut l,
                    Role::Grid,
                    t.to_art(x, z),
                    Marker::Dot,
                    BORDER.mix(MUTED, 0.35),
                );
            }
        }
    }

    if opts.show_grid {
        if let Search::Block { base, .. } = &model.calculation.search {
            if base.len() >= 2 {
                line(
                    &mut l,
                    Role::Grid,
                    to_art_all(&t, base),
                    BORDER.mix(MUTED, 0.6),
                    Some((3, 3)),
                );
            }
        }
    }

    let mut fs_label = None;
    if let Some(crit) = result.and_then(|r| r.critical.as_ref()) {
        let slice_col = YELLOW.mix(BG_TOP, 0.45);
        if opts.show_slices {
            for (b, tp) in slice_edges(crit) {
                line(
                    &mut l,
                    Role::Slice,
                    vec![t.to_art(b.0, b.1), t.to_art(tp.0, tp.1)],
                    slice_col,
                    None,
                );
            }
        }
        let world = surface_polyline(&crit.surface, crit.entry, crit.exit, &t);
        let art = to_art_all(&t, &world);
        let centre = match crit.surface {
            SurfaceGeometry::Circle { xc, zc, .. } => {
                let cp = t.to_art(xc, zc);
                for end in [crit.entry, crit.exit] {
                    line(
                        &mut l,
                        Role::CriticalCentre,
                        vec![cp, t.to_art(end.0, end.1)],
                        slice_col,
                        Some((2, 2)),
                    );
                }
                marker(
                    &mut l,
                    Role::CriticalCentre,
                    cp,
                    Marker::Cross { half: 2 },
                    YELLOW,
                );
                Some(cp)
            }
            SurfaceGeometry::Polyline { .. } => None,
        };
        line(&mut l, Role::Critical, art.clone(), YELLOW, None);
        if let Some(c) = crack_of(crit) {
            let (b, tp) = (t.to_art(c.x, c.z_bottom), t.to_art(c.x, c.z_top));
            line(&mut l, Role::Crack, vec![b, tp], ORANGE, None);
            if let Some(wl) = opts.crack_water.filter(|z| *z > c.z_bottom) {
                let top = t.to_art(c.x, wl.min(c.z_top));
                for dx in [-1.0, 1.0] {
                    line(
                        &mut l,
                        Role::Crack,
                        vec![(b.0 + dx, b.1), (top.0 + dx, top.1)],
                        BLUE,
                        None,
                    );
                }
                marker(&mut l, Role::Crack, top, Marker::WaterTable, BLUE);
            }
        }
        if let Some((tail, tip)) = slide_arrow(&art, centre) {
            l.push(
                Role::SlideArrow,
                Prim::Arrow {
                    tail,
                    tip,
                    colour: YELLOW,
                },
            );
        }
        let text = trf(lang, Key::FsLabel, &[&format_number(crit.fs, lang)]);
        fs_label = Some((crit.surface.clone(), text));
    }

    for trc in &opts.traces {
        let art = to_art_all(&t, &trc.pts);
        if let Some(first) = art.first().copied() {
            line(&mut l, Role::Trace, art, trc.colour, trc.dash);
            if !trc.label.is_empty() {
                let (x, y) = (first.0.round() as i32, first.1.round() as i32 - 3);
                let (x, y) = clamp_label(x, y, text_width(&trc.label, 1), w, h);
                l.text(
                    Role::Trace,
                    (x, y),
                    &trc.label,
                    trc.colour,
                    Some(BG_TOP),
                    1,
                    Align::Left,
                );
            }
        }
    }

    let mut labels: Vec<((i32, i32), String, Rgb, Align)> = Vec::new();
    if let Some(s) = situation {
        let qmax = s
            .loads
            .iter()
            .filter_map(|ld| match ld {
                Load::Strip { q1, q2, .. } => Some(q1.abs().max(q2.abs())),
                Load::Line { .. } => None,
            })
            .fold(0.0, f64::max);
        for (i, ld) in s.loads.iter().enumerate() {
            let (shape, align) = match ld {
                Load::Strip { x1, x2, q1, q2, .. } => (
                    strip_load_shape((*x1, *x2, *q1, *q2), qmax, &ground, &t, lang),
                    Align::Centre,
                ),
                Load::Line { x, fx, fz, .. } => (
                    line_load_shape((*x, *fx, *fz), &ground, &t, lang),
                    line_load_align(*fx, *fz),
                ),
            };
            let Some(shape) = shape else { continue };
            let col = if selected(Entity::Load(i)) {
                YELLOW
            } else {
                PURPLE
            };
            for (tail, tip) in &shape.arrows {
                l.push(
                    Role::Load,
                    Prim::Arrow {
                        tail: *tail,
                        tip: *tip,
                        colour: col,
                    },
                );
            }
            line(&mut l, Role::Load, shape.top.clone(), col, None);
            labels.push((shape.label_at, shape.label, col, align));
        }
    }

    let title = title_text(model, situation, result, lang);
    let mut taken = vec![label_box(6, 14, text_width(&title, 1))];
    if map.is_some() {
        let (x, y) = legend_origin(w, required, lang);
        taken.push((x - 1, y - 16, w, y + 5 * LEGEND_PITCH + 3));
    }
    let outline = Some(BG_TOP);
    let asked: Vec<(i32, i32, i32)> = labels
        .iter()
        .map(|((x, y), text, _, _)| (*x, *y, text_width(text, 1)))
        .collect();
    let at = place_labels(&asked, &mut taken, (w, h));
    for ((_, text, col, align), (x, y)) in labels.into_iter().zip(at) {
        l.text(Role::LoadLabel, (x, y), &text, col, outline, 1, align);
    }
    if let Some((surface, text)) = fs_label {
        let tw = text_width(&text, 1);
        let (x, y) = fs_label_position(&surface, &t, tw, (w, h), &taken);
        let align = fs_label_align(&surface, &t, x, tw);
        l.text(Role::FsLabel, (x, y), &text, YELLOW, outline, 1, align);
    }
    if map.is_some() {
        let (x, mut y) = legend_origin(w, required, lang);
        let lg = Role::Legend;
        let heading = tr(lang, Key::FsLegend);
        l.text(lg, (x, y - 6), heading, TEXT_SOFT, outline, 1, Align::Left);
        for (col, text) in legend_entries(required, lang) {
            l.push(
                lg,
                Prim::Rect {
                    x,
                    y,
                    w: LEGEND_SWATCH,
                    h: LEGEND_SWATCH,
                    colour: col,
                    pattern: Pattern::Solid,
                },
            );
            l.text(
                lg,
                (x + 12, y + 8),
                &text,
                TEXT_SOFT,
                outline,
                1,
                Align::Left,
            );
            y += LEGEND_PITCH;
        }
    }
    if let Some(bar) = scale_bar(&t, w, h, lang) {
        let sb = Role::ScaleBar;
        l.pixel_line(sb, (bar.x0, bar.y), (bar.x1, bar.y), TEXT_SOFT);
        l.pixel_line(sb, (bar.x0, bar.y - 3), (bar.x0, bar.y), TEXT_SOFT);
        l.pixel_line(sb, (bar.x1, bar.y - 3), (bar.x1, bar.y), TEXT_SOFT);
        let xm = (bar.x0 + bar.x1) / 2;
        l.pixel_line(sb, (xm, bar.y - 1), (xm, bar.y), TEXT_SOFT);
        let lw = text_width(&bar.label, 1);
        let at = (xm - lw / 2, bar.y - 5);
        l.text(sb, at, &bar.label, TEXT_SOFT, outline, 1, Align::Centre);
    }
    let tri = triad(h);
    l.pixel_line(Role::Triad, tri.origin, tri.x_tip, ORANGE);
    l.pixel_line(Role::Triad, tri.origin, tri.z_tip, BLUE);
    let (ax, az) = (tr(lang, Key::AxisX), tr(lang, Key::AxisZ));
    l.text(Role::Triad, tri.x_label, ax, ORANGE, None, 1, Align::Left);
    l.text(Role::Triad, tri.z_label, az, BLUE, None, 1, Align::Left);
    if !title.is_empty() {
        l.text(
            Role::Title,
            (6, 14),
            &title,
            TEXT_SOFT,
            outline,
            1,
            Align::Left,
        );
    }
    (
        l,
        Scene {
            transform: t,
            ground,
        },
    )
}

pub fn line_load_align(fx: f64, fz: f64) -> Align {
    let m = (fx * fx + fz * fz).sqrt();
    let (dx, dy) = if m > 0.0 {
        (fx / m, fz / m)
    } else {
        (0.0, 1.0)
    };
    if dy > 0.3 {
        Align::Centre
    } else if dx >= 0.0 {
        Align::Right
    } else {
        Align::Left
    }
}

pub fn paint_section(
    c: &mut Canvas,
    model: &Model,
    result: Option<&MethodResult>,
    opts: &ViewOptions,
) -> Scene {
    let (list, scene) = section_list(c.width(), c.height(), model, result, opts);
    list.paint(c);
    scene
}

pub fn render_section(
    w: i32,
    h: i32,
    model: &Model,
    result: Option<&MethodResult>,
    opts: &ViewOptions,
) -> (Canvas, Scene) {
    let (list, scene) = section_list(w, h, model, result, opts);
    (list.render(), scene)
}
