use std::fmt::Write as _;

use slope::{Load, MethodResult, Model, Situation, SurfaceGeometry};

use super::format::{format_number, format_quantity, Unit};
use super::i18n::{trf, Key, Lang};
use super::pick::point_in_polygon;
use super::view::{
    circle_arc_world, ground_surface, into_slope, method_name, polyline_z, reinforcement_shape,
    slice_edges, water_polyline, ReinforcementShape,
};

pub const LAYERS: [(&str, u8); 7] = [
    ("REGIONS", 8),
    ("NAPPES", 5),
    ("CHARGES", 6),
    ("RENFORCEMENTS", 211),
    ("SURFACE_CRITIQUE", 2),
    ("TRANCHES", 51),
    ("ETIQUETTES", 7),
];

#[derive(Default)]
struct Dxf(String);

impl Dxf {
    fn pair(&mut self, code: i32, value: &str) {
        let _ = writeln!(self.0, "{code:>3}\n{value}");
    }
    fn real(&mut self, code: i32, v: f64) {
        let v = if v == 0.0 { 0.0 } else { v };
        self.pair(code, &format!("{v:.6}"));
    }
    fn entity(&mut self, kind: &str, layer: &str) {
        self.pair(0, kind);
        self.pair(8, layer);
    }
    fn line(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) {
        self.entity("LINE", layer);
        self.real(10, a.0);
        self.real(20, a.1);
        self.real(30, 0.0);
        self.real(11, b.0);
        self.real(21, b.1);
        self.real(31, 0.0);
    }
    fn polyline(&mut self, layer: &str, pts: &[(f64, f64)], closed: bool) {
        if pts.len() < 2 {
            return;
        }
        self.entity("POLYLINE", layer);
        self.pair(66, "1");
        self.real(10, 0.0);
        self.real(20, 0.0);
        self.real(30, 0.0);
        self.pair(70, if closed { "1" } else { "0" });
        for p in pts {
            self.entity("VERTEX", layer);
            self.real(10, p.0);
            self.real(20, p.1);
            self.real(30, 0.0);
        }
        self.entity("SEQEND", layer);
    }

    fn text(&mut self, layer: &str, at: (f64, f64), h: f64, text: &str) {
        self.entity("TEXT", layer);
        self.real(10, at.0);
        self.real(20, at.1);
        self.real(30, 0.0);
        self.real(40, h);
        self.pair(1, &dxf_text(text));
        self.pair(72, "1");
        self.real(11, at.0);
        self.real(21, at.1);
        self.real(31, 0.0);
        self.pair(73, "2");
    }
}

pub fn dxf_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii() && !c.is_ascii_control() {
            out.push(c);
        } else if (c as u32) <= 0xFFFF {
            let _ = write!(out, "\\U+{:04X}", c as u32);
        } else {
            out.push('?');
        }
    }
    out
}

pub fn label_point(poly: &[(f64, f64)]) -> Option<(f64, f64)> {
    let (zmin, zmax) = poly
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p.1), b.max(p.1))
        });

    if zmin.partial_cmp(&zmax) != Some(std::cmp::Ordering::Less) {
        return None;
    }
    let z = 0.5 * (zmin + zmax);
    let n = poly.len();
    let mut xs: Vec<f64> = (0..n)
        .filter_map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            ((a.1 > z) != (b.1 > z)).then(|| a.0 + (z - a.1) * (b.0 - a.0) / (b.1 - a.1))
        })
        .collect();
    xs.sort_by(f64::total_cmp);
    let best = xs
        .chunks_exact(2)
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))?;
    let p = (0.5 * (best[0] + best[1]), z);
    point_in_polygon(poly, p).then_some(p)
}

pub fn section_dxf(
    model: &Model,
    situation: Option<&Situation>,
    result: Option<&MethodResult>,
    lang: Lang,
) -> String {
    let ground = ground_surface(model);
    let (x0, x1) = match (ground.first(), ground.last()) {
        (Some(a), Some(b)) => (a.0, b.0),
        _ => (0.0, 1.0),
    };
    let (mut zmin, mut zmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in &model.points {
        zmin = zmin.min(p.z);
        zmax = zmax.max(p.z);
    }
    if !zmin.is_finite() {
        (zmin, zmax) = (0.0, 1.0);
    }
    let width = (x1 - x0).max(1.0);
    let th = (width / 80.0).max(0.1);
    let mut d = Dxf::default();

    d.pair(0, "SECTION");
    d.pair(2, "HEADER");
    d.pair(9, "$ACADVER");
    d.pair(1, "AC1009");
    d.pair(9, "$EXTMIN");
    d.real(10, x0);
    d.real(20, zmin);
    d.pair(9, "$EXTMAX");
    d.real(10, x1);
    d.real(20, zmax);
    d.pair(0, "ENDSEC");

    d.pair(0, "SECTION");
    d.pair(2, "TABLES");
    d.pair(0, "TABLE");
    d.pair(2, "LTYPE");
    d.pair(70, "1");
    d.pair(0, "LTYPE");
    d.pair(2, "CONTINUOUS");
    d.pair(70, "0");
    d.pair(3, "Solid line");
    d.pair(72, "65");
    d.pair(73, "0");
    d.real(40, 0.0);
    d.pair(0, "ENDTAB");
    d.pair(0, "TABLE");
    d.pair(2, "LAYER");
    d.pair(70, &LAYERS.len().to_string());
    for (name, colour) in LAYERS {
        d.pair(0, "LAYER");
        d.pair(2, name);
        d.pair(70, "0");
        d.pair(62, &colour.to_string());
        d.pair(6, "CONTINUOUS");
    }
    d.pair(0, "ENDTAB");
    d.pair(0, "ENDSEC");

    d.pair(0, "SECTION");
    d.pair(2, "ENTITIES");
    for r in &model.regions {
        let Some(poly) = model.region_polygon(r) else {
            continue;
        };
        d.polyline("REGIONS", &poly, true);
        if let (Some(s), Some(at)) = (model.soil(r.soil), label_point(&poly)) {
            d.text("ETIQUETTES", at, th, &s.name);
        }
    }
    for w in &model.water_lines {
        let pts = water_polyline(&w.points, x0, x1);
        d.polyline("NAPPES", &pts, false);
        if let Some(p) = pts.get(pts.len() / 2) {
            d.text("ETIQUETTES", (p.0, p.1 + th), th, &w.name);
        }
    }
    if let Some(s) = situation {
        loads(&mut d, s, &ground, (width, th), lang);
    }
    let side = into_slope(&ground);
    for r in &model.reinforcements {
        match reinforcement_shape(r, side) {
            ReinforcementShape::Nail { head, end } => d.line("RENFORCEMENTS", head, end),
            ReinforcementShape::Anchor {
                head,
                free_end,
                end,
            } => {
                d.line("RENFORCEMENTS", head, free_end);
                d.line("RENFORCEMENTS", free_end, end);
            }
            ReinforcementShape::Geosynthetic { a, b } => d.line("RENFORCEMENTS", a, b),
            ReinforcementShape::Pile { top, bottom } => d.line("RENFORCEMENTS", top, bottom),
        }
    }
    if let Some((r, c)) = result.and_then(|r| r.critical.as_ref().map(|c| (r, c))) {
        let pts = match &c.surface {
            SurfaceGeometry::Circle { xc, zc, r } => {
                let a0 = (c.entry.1 - zc).atan2(c.entry.0 - xc);
                let a1 = (c.exit.1 - zc).atan2(c.exit.0 - xc);
                let n = ((a1 - a0).abs().to_degrees().ceil() as usize).clamp(16, 720);
                circle_arc_world((*xc, *zc), *r, c.entry, c.exit, n)
            }
            SurfaceGeometry::Polyline { points } => points.clone(),
        };
        d.polyline("SURFACE_CRITIQUE", &pts, false);
        let label_at = match c.surface {
            SurfaceGeometry::Circle { xc, zc, .. } => {
                let k = th;
                d.line("SURFACE_CRITIQUE", (xc - k, zc), (xc + k, zc));
                d.line("SURFACE_CRITIQUE", (xc, zc - k), (xc, zc + k));
                (xc, zc + 2.0 * th)
            }
            SurfaceGeometry::Polyline { ref points } => points
                .iter()
                .copied()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or((0.0, 0.0), |p| (p.0, p.1 - 2.0 * th)),
        };
        for (b, t) in slice_edges(c) {
            d.line("TRANCHES", b, t);
        }
        let text = format!(
            "{} ({})",
            trf(lang, Key::FsLabel, &[&format_number(c.fs, lang)]),
            method_name(r.method, lang)
        );
        d.text("ETIQUETTES", label_at, th, &text);
    }
    d.pair(0, "ENDSEC");
    d.pair(0, "EOF");
    d.0
}

fn loads(d: &mut Dxf, s: &Situation, ground: &[(f64, f64)], size: (f64, f64), lang: Lang) {
    let (width, th) = size;
    let hmax = width / 20.0;
    let qmax = s
        .loads
        .iter()
        .filter_map(|l| match l {
            Load::Strip { q1, q2, .. } => Some(q1.abs().max(q2.abs())),
            Load::Line { .. } => None,
        })
        .fold(0.0, f64::max);
    let h = |q: f64| if qmax > 0.0 { hmax * q / qmax } else { 0.0 };
    for l in &s.loads {
        match *l {
            Load::Strip { x1, x2, q1, q2, .. } => {
                let (Some(g1), Some(g2)) = (polyline_z(ground, x1), polyline_z(ground, x2)) else {
                    continue;
                };
                let pts = [(x1, g1), (x1, g1 + h(q1)), (x2, g2 + h(q2)), (x2, g2)];
                d.polyline("CHARGES", &pts, false);
                let label = if q1 == q2 {
                    format_quantity(q1, Unit::Pressure, lang)
                } else {
                    trf(
                        lang,
                        Key::LoadRange,
                        &[
                            &format_number(Unit::Pressure.to_display(q1), lang),
                            &format_quantity(q2, Unit::Pressure, lang),
                        ],
                    )
                };
                let top = (g1 + h(q1)).max(g2 + h(q2));
                d.text("ETIQUETTES", (0.5 * (x1 + x2), top + th), th, &label);
            }
            Load::Line { x, fx, fz, .. } => {
                let Some(g) = polyline_z(ground, x) else {
                    continue;
                };
                let m = fx.hypot(fz);
                let (ux, uz) = if m > 0.0 {
                    (fx / m, -fz / m)
                } else {
                    (0.0, -1.0)
                };
                let tip = (x, g);
                let tail = (x - hmax * ux, g - hmax * uz);
                d.line("CHARGES", tail, tip);
                let c = std::f64::consts::FRAC_1_SQRT_2;
                for sgn in [-1.0, 1.0] {
                    let (bx, bz) = (-ux * c - sgn * uz * c, -uz * c + sgn * ux * c);
                    d.line(
                        "CHARGES",
                        tip,
                        (tip.0 + 0.3 * hmax * bx, tip.1 + 0.3 * hmax * bz),
                    );
                }
                let label = format_quantity(m, Unit::LineForce, lang);
                d.text("ETIQUETTES", (tail.0, tail.1 + th), th, &label);
            }
        }
    }
}
