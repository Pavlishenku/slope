use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::geom::{self, P2};
use crate::model::{Factors, Load, LoadNature, Method, Model, Search, Situation, Strength};
use crate::results::*;
use crate::section::{Conditions, Section};
use crate::{Hooks, Request};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YieldDesign {
    pub mechanisms: Vec<Mechanism>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mechanism {
    LogSpiral {
        #[serde(deserialize_with = "axis")]
        x: (f64, f64, u32),
        #[serde(deserialize_with = "axis")]
        z: (f64, f64, u32),
        #[serde(deserialize_with = "axis")]
        exit: (f64, f64, u32),
        #[serde(default = "yes")]
        refine: bool,
    },

    MultiWedge {
        start: Search,
        #[serde(default = "spencer")]
        method: Method,
        #[serde(default = "default_vertices")]
        vertices: u32,
        #[serde(default)]
        interfaces: Option<Vec<f64>>,
        #[serde(default = "yes")]
        optimise: bool,
    },
}

fn yes() -> bool {
    true
}
fn spencer() -> Method {
    Method::Spencer
}
fn default_vertices() -> u32 {
    4
}

fn axis<'de, D>(d: D) -> Result<(f64, f64, u32), D::Error>
where
    D: serde::Deserializer<'de>,
{
    let (a, b, n) = <(Option<f64>, Option<f64>, u32)>::deserialize(d)?;
    Ok((a.unwrap_or(f64::NAN), b.unwrap_or(f64::NAN), n))
}

pub const MAX_INTERFACE_ANGLE: f64 = 85.0 * std::f64::consts::PI / 180.0;

pub const SPIRAL_STEP: f64 = std::f64::consts::PI / 360.0;

fn diag(
    level: Level,
    code: &str,
    message: String,
    entities: Vec<(EntityKind, u32)>,
    situation: Option<u32>,
) -> Diagnostic {
    Diagnostic {
        level,
        code: code.into(),
        message,
        entities,
        situation,
    }
}

fn range_ok(r: (f64, f64, u32)) -> bool {
    r.2 >= 1 && ((r.0.is_nan() && r.1.is_nan()) || (r.0.is_finite() && r.1.is_finite()))
}

pub fn check(model: &Model, settings: &YieldDesign, situations: &[&Situation]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if settings.mechanisms.is_empty() {
        out.push(diag(
            Level::Error,
            "yield_design.invalid",
            "yield design without mechanism".into(),
            vec![],
            None,
        ));
    }
    for (k, m) in settings.mechanisms.iter().enumerate() {
        let problem = match m {
            Mechanism::LogSpiral { x, z, exit, .. } => {
                if !(range_ok(*x) && range_ok(*z) && range_ok(*exit)) {
                    Some("a grid or exit range with a zero count, a non-finite bound, or one NaN bound".to_string())
                } else {
                    None
                }
            }
            Mechanism::MultiWedge {
                start,
                vertices,
                interfaces,
                ..
            } => {
                if *vertices < 2 {
                    Some("fewer than 2 base vertices".into())
                } else if interfaces.as_ref().is_some_and(|v| {
                    v.iter()
                        .any(|a| !(a.is_finite() && a.abs() <= MAX_INTERFACE_ANGLE))
                }) {
                    Some("an interface angle not finite or beyond 85° from the vertical".into())
                } else if matches!(start, Search::Polyline { points } if points.len() < 2) {
                    Some("a start polyline with fewer than 2 points".into())
                } else {
                    None
                }
            }
        };
        if let Some(p) = problem {
            out.push(diag(
                Level::Error,
                "yield_design.invalid",
                format!("mechanism {}: {p}", k + 1),
                vec![],
                None,
            ));
        }
    }
    for s in &model.soils {
        if !model.regions.iter().any(|r| r.soil == s.id) {
            continue;
        }
        if !matches!(
            s.strength,
            Strength::MohrCoulomb { .. } | Strength::Undrained { .. }
        ) {
            out.push(diag(
                Level::Error,
                "yield_design.soil_unsupported",
                format!(
                    "soil {}: yield design supports Mohr-Coulomb (c′, φ′) and undrained (c_u) soils only",
                    s.id
                ),
                vec![(EntityKind::Soil, s.id)],
                None,
            ));
        }
    }
    if model.tension_crack.is_some() {
        out.push(diag(
            Level::Error,
            "yield_design.tension_crack_unsupported",
            "yield design does not model tension cracks: remove the model's tension crack".into(),
            vec![],
            None,
        ));
    }
    for sit in situations {
        if sit.water.drawdown.is_some() {
            out.push(diag(
                Level::Error,
                "yield_design.drawdown_unsupported",
                format!(
                    "situation {}: yield design does not model rapid drawdown",
                    sit.id
                ),
                vec![(EntityKind::Situation, sit.id)],
                Some(sit.id),
            ));
        }
        for r in &model.reinforcements {
            if !sit.inactive_reinforcements.contains(&r.id()) {
                out.push(diag(
                    Level::Error,
                    "yield_design.reinforcement_unsupported",
                    format!(
                        "reinforcement {} active in situation {}: yield design does not model reinforcements (list it in the situation's inactive reinforcements)",
                        r.id(),
                        sit.id
                    ),
                    vec![(EntityKind::Reinforcement, r.id())],
                    Some(sit.id),
                ));
            }
        }
    }
    out
}

pub fn mirrored(model: &Model) -> Model {
    let mut m = model.clone();
    for p in &mut m.points {
        p.x = -p.x;
    }
    for w in &mut m.water_lines {
        w.points = w.points.iter().rev().map(|p| (-p.0, p.1)).collect();
    }
    for g in &mut m.pore_grids {
        for p in &mut g.points {
            p.0 = -p.0;
        }
    }
    for s in &mut m.situations {
        for l in &mut s.loads {
            match l {
                Load::Strip { x1, x2, q1, q2, .. } => {
                    (*x1, *x2) = (-*x2, -*x1);
                    (*q1, *q2) = (*q2, *q1);
                }
                Load::Line { x, fx, .. } => {
                    *x = -*x;
                    *fx = -*fx;
                }
            }
        }
    }
    m
}

fn mirror_range(r: (f64, f64, u32)) -> (f64, f64, u32) {
    (-r.1, -r.0, r.2)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sys {
    fx: f64,
    fz: f64,
    k: f64,
}

impl Sys {
    fn add_force(&mut self, p: P2, f: P2) {
        self.fx += f.0;
        self.fz += f.1;
        self.k += p.0 * f.1 - p.1 * f.0;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Velocity {
    Translation(P2),

    Rotation(P2),
}

impl Velocity {
    fn power(&self, s: &Sys) -> f64 {
        match *self {
            Velocity::Translation(v) => s.fx * v.0 + s.fz * v.1,

            Velocity::Rotation(c) => s.k + c.1 * s.fx - c.0 * s.fz,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Mass {
    w: f64,
    mx: f64,
    mz: f64,
    area: f64,
}

impl Mass {
    fn systems(&self, kh: f64, kv: f64) -> (Sys, Sys) {
        let wz = -(1.0 + kv);
        (
            Sys {
                fx: 0.0,
                fz: wz * self.w,
                k: wz * self.mx,
            },
            Sys {
                fx: kh * self.w,
                fz: 0.0,
                k: -kh * self.mz,
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Ground,
    Slip,
}

#[derive(Clone, Debug)]
struct Block {
    ring: Vec<P2>,
    sides: Vec<Side>,
}

#[derive(Clone, Debug)]
struct BlockData {
    mass: Mass,
    water: Sys,

    loads: Vec<Sys>,
}

struct Env<'a> {
    section: &'a Section,
    cond: Conditions,
    factors: Factors,
    loads: Vec<Load>,
    variants: Vec<(f64, f64)>,

    lines_ext: Vec<Vec<P2>>,

    line_xs: Vec<f64>,
    scale: f64,
}

fn design_strength(strength: &Strength, z: f64, f: &Factors) -> Option<(f64, f64, bool)> {
    match *strength {
        Strength::MohrCoulomb { c, phi } => Some((c / f.gamma_c, phi.tan() / f.gamma_phi, false)),
        Strength::Undrained {
            cu,
            gradient,
            z_ref,
        } => Some((
            (cu + gradient * (z_ref - z).max(0.0)) / f.gamma_cu,
            0.0,
            true,
        )),
        _ => None,
    }
}

const G2: f64 = 0.577_350_269_189_625_8;

impl<'a> Env<'a> {
    fn new(model: &'a Model, section: &'a Section, sit: &Situation) -> Env<'a> {
        let cond = Conditions::new(model, section, sit);
        let scale = section.scale();
        let pad = 10.0 * scale;
        let lines_ext: Vec<Vec<P2>> = cond
            .lines
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| {
                let mut v = vec![(section.x_min - pad, l[0].1)];
                v.extend_from_slice(l);
                v.push((section.x_max + pad, l[l.len() - 1].1));
                v
            })
            .collect();
        let mut line_xs: Vec<f64> = cond.lines.iter().flatten().map(|p| p.0).collect();

        for l in &lines_ext {
            for w in l.windows(2) {
                for e in &section.edges {
                    if let Some((_, _, p)) = geom::segment_intersection(w[0], w[1], e.a, e.b) {
                        line_xs.push(p.0);
                    }
                }
            }
        }
        geom::sort_dedup(&mut line_xs, 1e-12 * scale);
        let variants = match crate::seismic::effective(sit) {
            None => vec![(0.0, 0.0)],
            Some((kh, 0.0)) => vec![(kh, 0.0)],
            Some((kh, kv)) => vec![(kh, kv), (kh, -kv)],
        };
        Env {
            section,
            cond,
            factors: sit.factors.clone(),
            loads: sit.loads.clone(),
            variants,
            lines_ext,
            line_xs,
            scale,
        }
    }

    fn ground(&self, x: f64) -> Option<f64> {
        self.section.ground_z(x)
    }

    fn soil_at(&self, p: P2) -> Option<usize> {
        self.section
            .region_at(p.0, p.1)
            .map(|r| self.section.regions[r].soil)
    }

    fn strength(&self, soil: usize, z: f64) -> Option<(f64, f64, bool)> {
        design_strength(&self.section.soils[soil].strength, z, &self.factors)
    }

    fn x_breaks(&self, a: P2, b: P2) -> Vec<f64> {
        let (lo, hi) = if a.0 < b.0 { (a.0, b.0) } else { (b.0, a.0) };
        let tol = 1e-12 * self.scale;
        let mut xs = vec![lo, hi];
        for &x in self.section.vertex_xs.iter().chain(&self.line_xs) {
            if x > lo + tol && x < hi - tol {
                xs.push(x);
            }
        }
        geom::sort_dedup(&mut xs, tol);
        let ze = |x: f64| a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0);
        let mut extra = Vec::new();
        for w in xs.windows(2) {
            let (x0, x1) = (w[0], w[1]);
            let mut cross = |d0: f64, d1: f64| {
                if d0 * d1 < 0.0 {
                    extra.push(x0 + (x1 - x0) * d0 / (d0 - d1));
                }
            };
            for line in &self.cond.lines {
                if let (Some(h0), Some(h1)) = (geom::head_at(line, x0), geom::head_at(line, x1)) {
                    cross(ze(x0) - h0, ze(x1) - h1);
                }
            }
            for e in &self.section.edges {
                if e.b.0 > e.a.0 && e.a.0 <= x0 + tol && e.b.0 >= x1 - tol {
                    cross(ze(x0) - e.z_at(x0), ze(x1) - e.z_at(x1));
                }
            }
        }
        xs.extend(extra);
        geom::sort_dedup(&mut xs, tol);
        xs
    }

    fn tau_breaks(&self, a: P2, b: P2) -> Vec<f64> {
        let mut ts = vec![0.0, 1.0];
        if a.0 != b.0 {
            for &x in self.section.vertex_xs.iter().chain(&self.line_xs) {
                let t = (x - a.0) / (b.0 - a.0);
                if t > 0.0 && t < 1.0 {
                    ts.push(t);
                }
            }
        }
        for e in &self.section.edges {
            if let Some((t, _, _)) = geom::segment_intersection(a, b, e.a, e.b) {
                ts.push(t);
            }
        }
        for line in &self.lines_ext {
            for w in line.windows(2) {
                if let Some((t, _, _)) = geom::segment_intersection(a, b, w[0], w[1]) {
                    ts.push(t);
                }
            }
        }
        geom::sort_dedup(&mut ts, 1e-12);
        ts
    }

    fn mass(&self, b: &Block) -> Mass {
        let n = b.ring.len();
        let (mut w, mut mx, mut mz) = (0.0, 0.0, 0.0);
        for i in 0..n {
            if b.sides[i] == Side::Ground {
                continue;
            }
            let (p, q) = (b.ring[i], b.ring[(i + 1) % n]);
            if p.0 == q.0 {
                continue;
            }
            let sign = if q.0 > p.0 { 1.0 } else { -1.0 };
            let xs = self.x_breaks(p, q);
            for s in xs.windows(2) {
                let hh = 0.5 * (s[1] - s[0]);
                let m = 0.5 * (s[0] + s[1]);
                for x in [m - hh * G2, m + hh * G2] {
                    let z = p.1 + (q.1 - p.1) * (x - p.0) / (q.0 - p.0);
                    let (cw, cm) = self.cond.column_weight(self.section, x, z);
                    w += sign * hh * cw;
                    mx += sign * hh * cw * x;
                    mz += sign * hh * cm;
                }
            }
        }
        let gg = self.factors.gamma_gamma;
        Mass {
            w: gg * w,
            mx: gg * mx,
            mz: gg * mz,
            area: geom::signed_area(&b.ring),
        }
    }

    fn pressure(&self, p: P2, side: Side, inward: P2) -> f64 {
        match side {
            Side::Ground => match self.cond.phreatic_head(p.0) {
                Some(h) => self.cond.gamma_w * (h - p.1).max(0.0),
                None => 0.0,
            },
            Side::Slip => {
                let eps = 1e-9 * self.scale;
                let q = (p.0 + eps * inward.0, p.1 + eps * inward.1);
                let Some(soil) = self.soil_at(q).or_else(|| self.soil_at(p)) else {
                    return 0.0;
                };
                if matches!(
                    self.section.soils[soil].strength,
                    Strength::Undrained { .. }
                ) {
                    return 0.0;
                }
                self.cond.pore_pressure(self.section, soil, p.0, p.1)
            }
        }
    }

    fn water(&self, b: &Block) -> Sys {
        let n = b.ring.len();
        let mut s = Sys::default();
        for i in 0..n {
            let (p, q) = (b.ring[i], b.ring[(i + 1) % n]);
            let d = (q.0 - p.0, q.1 - p.1);
            let l = d.0.hypot(d.1);
            if l == 0.0 {
                continue;
            }
            let t = (d.0 / l, d.1 / l);
            let n_out = (t.1, -t.0);
            let inward = (-n_out.0, -n_out.1);
            let ts = self.tau_breaks(p, q);
            for w in ts.windows(2) {
                let hh = 0.5 * (w[1] - w[0]);
                let m = 0.5 * (w[0] + w[1]);
                for tq in [m - hh * G2, m + hh * G2] {
                    let pt = (p.0 + tq * d.0, p.1 + tq * d.1);
                    let pr = self.pressure(pt, b.sides[i], inward);
                    if pr != 0.0 {
                        let mag = pr * l * hh;
                        s.add_force(pt, (inward.0 * mag, inward.1 * mag));
                    }
                }
            }
        }
        s
    }

    fn load_systems(&self, b: &Block, last: bool) -> Vec<Sys> {
        let n = b.ring.len();
        let mut out = vec![Sys::default(); self.loads.len()];
        for i in 0..n {
            if b.sides[i] != Side::Ground {
                continue;
            }
            let (p, q) = (b.ring[i], b.ring[(i + 1) % n]);
            if p.0 == q.0 {
                continue;
            }
            let (lo, hi) = if p.0 < q.0 { (p.0, q.0) } else { (q.0, p.0) };
            let ze = |x: f64| p.1 + (q.1 - p.1) * (x - p.0) / (q.0 - p.0);
            for (k, load) in self.loads.iter().enumerate() {
                match *load {
                    Load::Strip { x1, x2, q1, q2, .. } => {
                        let (a, c) = (lo.max(x1), hi.min(x2));
                        if c <= a || x2 <= x1 {
                            continue;
                        }
                        let hh = 0.5 * (c - a);
                        let m = 0.5 * (a + c);
                        for x in [m - hh * G2, m + hh * G2] {
                            let qx = q1 + (q2 - q1) * (x - x1) / (x2 - x1);
                            out[k].add_force((x, ze(x)), (0.0, -qx * hh));
                        }
                    }
                    Load::Line { x, fx, fz, .. } => {
                        let inside = x >= lo && (x < hi || (last && x == hi));
                        if inside && out[k] == Sys::default() {
                            out[k].add_force((x, ze(x)), (fx, -fz));
                        }
                    }
                }
            }
        }
        out
    }

    fn block_data(&self, b: &Block, last: bool) -> BlockData {
        BlockData {
            mass: self.mass(b),
            water: self.water(b),
            loads: self.load_systems(b, last),
        }
    }

    fn external(&self, blocks: &[(&BlockData, Velocity)], kh: f64, kv: f64) -> Work {
        let mut w = Work::default();
        for (d, v) in blocks {
            let (gw, gs) = d.mass.systems(kh, kv);
            w.weight += v.power(&gw);
            w.seismic += v.power(&gs);
            w.water += v.power(&d.water);
        }
        for (k, load) in self.loads.iter().enumerate() {
            let p: f64 = blocks.iter().map(|(d, v)| v.power(&d.loads[k])).sum();
            if p == 0.0 {
                continue;
            }
            let nature = match load {
                Load::Strip { nature, .. } | Load::Line { nature, .. } => *nature,
            };
            let factor = match (nature, p < 0.0) {
                (LoadNature::Permanent, false) => self.factors.gamma_g,
                (LoadNature::Permanent, true) => 1.0,
                (LoadNature::Variable, false) => self.factors.gamma_q,
                (LoadNature::Variable, true) => 0.0,
            };
            w.loads += factor * p;
        }
        w
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Work {
    weight: f64,
    seismic: f64,
    loads: f64,
    water: f64,
}

impl Work {
    fn total(&self) -> f64 {
        self.weight + self.seismic + self.loads + self.water
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Balance {
    d_base: f64,
    d_interfaces: f64,
    work: Work,
}

impl Balance {
    fn g(&self) -> Option<f64> {
        let d = self.d_base + self.d_interfaces;
        let p = self.work.total();
        let den = d.abs() + p.abs();
        if !(den > 0.0 && den.is_finite()) {
            return None;
        }
        Some((d - p) / den)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Root {
    Invalid,

    Failed,
    Found(f64),
}

const F_MIN: f64 = 1e-4;
const F_MAX: f64 = 1e4;

fn critical_f(g: impl Fn(f64) -> Option<f64>, seed: f64) -> Root {
    let seed = if seed.is_finite() && seed > 0.0 {
        seed
    } else {
        1.0
    };
    let mut start = g(seed).map(|v| (seed, v));
    if start.is_none() {
        'outer: for j in 1..=8 {
            for f in [seed * 2f64.powi(j), seed / 2f64.powi(j)] {
                if let Some(v) = g(f) {
                    start = Some((f, v));
                    break 'outer;
                }
            }
        }
    }
    let Some((mut fa, mut ga)) = start else {
        return Root::Invalid;
    };
    if ga == 0.0 {
        return Root::Found(fa);
    }
    let factor = if ga > 0.0 {
        std::f64::consts::SQRT_2
    } else {
        std::f64::consts::FRAC_1_SQRT_2
    };
    loop {
        let fb = fa * factor;
        if !(F_MIN..=F_MAX).contains(&fb) {
            return Root::Failed;
        }
        let Some(gb) = g(fb) else {
            return Root::Failed;
        };
        if gb == 0.0 {
            return Root::Found(fb);
        }
        if (gb > 0.0) != (ga > 0.0) {
            let tol = 1e-10 * fa.max(fb);
            return match crate::methods::brent(&g, fa, fb, ga, gb, tol, 200) {
                Some((f, _)) if f.is_finite() && f > 0.0 => Root::Found(f),
                _ => Root::Failed,
            };
        }
        fa = fb;
        ga = gb;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    theta_a: f64,
    theta_b: f64,
    r_a: f64,

    t: f64,
    soil: usize,
}

impl Piece {
    fn r_at(&self, theta: f64) -> f64 {
        self.r_a * (self.t * (theta - self.theta_a)).exp()
    }
}

#[derive(Clone, Debug)]
struct Spiral {
    centre: P2,
    points: Vec<P2>,
    pieces: Vec<Piece>,
    block: Block,
}

fn polar(c: P2, r: f64, th: f64) -> P2 {
    (c.0 + r * th.cos(), c.1 + r * th.sin())
}

impl Env<'_> {
    fn ground_between_desc(&self, x_lo: f64, x_hi: f64) -> Vec<P2> {
        let tol = 1e-12 * self.scale;
        self.section
            .ground
            .iter()
            .rev()
            .filter(|p| p.0 > x_lo + tol && p.0 < x_hi - tol)
            .copied()
            .collect()
    }

    fn spiral(&self, c: P2, xx: f64, f: f64) -> Option<Spiral> {
        let s = self.section;
        let zx = self.ground(xx)?;
        let x_pt = (xx, zx);
        let r_x = (x_pt.0 - c.0).hypot(x_pt.1 - c.1);
        if r_x < 1e-6 * self.scale {
            return None;
        }
        let tiny = 1e-9 * self.scale;

        let soil_behind =
            |th: f64, r: f64| -> Option<usize> { self.soil_at(polar(c, r, th - tiny / r)) };
        let theta_x = (x_pt.1 - c.1).atan2(x_pt.0 - c.0);
        let mut soil =
            soil_behind(theta_x, r_x).or_else(|| self.soil_at((x_pt.0, x_pt.1 - tiny)))?;
        let tan_of =
            |soil: usize, z: f64| -> Option<f64> { self.strength(soil, z).map(|x| x.1 / f) };

        let mut points = vec![x_pt];
        let mut back: Vec<(f64, f64, f64, f64, usize)> = Vec::new();
        let (mut th_h, mut r_h) = (theta_x, r_x);
        let mut first = true;
        let gap = |p: P2| -> Option<f64> { self.ground(p.0).map(|g| p.1 - g) };
        loop {
            let t = tan_of(soil, points[points.len() - 1].1)?;
            let r_of = |th: f64| r_h * (t * (th - th_h)).exp();
            let mut th_l = th_h - SPIRAL_STEP;
            let pl = polar(c, r_of(th_l), th_l);
            let prev = points[points.len() - 1];
            if pl.0 >= prev.0 || pl.0 < s.x_min || pl.0 > s.x_max || pl.1 < s.z_min {
                return None;
            }
            let gl = gap(pl)?;
            if first && gl >= 0.0 {
                return None;
            }
            first = false;
            let entering = gl >= 0.0;
            if entering {
                let (mut lo, mut hi) = (th_l, th_h);
                for _ in 0..80 {
                    let mid = 0.5 * (lo + hi);
                    let pm = polar(c, r_of(mid), mid);
                    match gap(pm) {
                        Some(v) if v < 0.0 => hi = mid,
                        Some(_) => lo = mid,
                        None => return None,
                    }
                }
                th_l = lo;
            }

            let pe = polar(c, r_of(th_l + tiny / r_h), th_l + tiny / r_h);
            let soil_end = self.soil_at(pe);
            let mut changed = None;
            if soil_end != Some(soil) {
                let (mut lo, mut hi) = (th_l, th_h);
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    if self.soil_at(polar(c, r_of(mid), mid)) == Some(soil) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                changed = Some(lo);
            }
            match changed {
                Some(th_c) if th_c > th_l + 1e-12 => {
                    let r_c = r_of(th_c);
                    let pc = polar(c, r_c, th_c);
                    if pc.0 >= prev.0 {
                        return None;
                    }
                    back.push((th_c, th_h, r_h, t, soil));
                    points.push(pc);
                    soil = soil_behind(th_c, r_c)?;
                    th_h = th_c;
                    r_h = r_c;
                }
                _ => {
                    let r_l = r_of(th_l);
                    let pl = polar(c, r_l, th_l);
                    if pl.0 >= prev.0 {
                        return None;
                    }
                    back.push((th_l, th_h, r_h, t, soil));
                    if entering {
                        let g = self.ground(pl.0)?;
                        points.push((pl.0, g));
                        break;
                    }
                    soil_end?;
                    points.push(pl);
                    th_h = th_l;
                    r_h = r_l;
                }
            }
            if theta_x - th_h > 1.5 * std::f64::consts::PI {
                return None;
            }
        }
        points.reverse();
        let pieces: Vec<Piece> = back
            .iter()
            .rev()
            .map(|&(lo, hi, r_hi, t, soil)| Piece {
                theta_a: lo,
                theta_b: hi,
                r_a: r_hi * (t * (lo - hi)).exp(),
                t,
                soil,
            })
            .collect();
        let e = points[0];
        let x = points[points.len() - 1];
        let mut ring = points.clone();
        let mut sides = vec![Side::Slip; points.len() - 1];
        let top = self.ground_between_desc(e.0, x.0);
        ring.extend(top.iter().copied());
        sides.extend(std::iter::repeat_n(Side::Ground, top.len() + 1));
        if geom::signed_area(&ring) <= 1e-12 * self.scale * self.scale {
            return None;
        }
        Some(Spiral {
            centre: c,
            points,
            pieces,
            block: Block { ring, sides },
        })
    }

    fn spiral_dissipation(&self, sp: &Spiral, f: f64) -> Option<f64> {
        let mut d = 0.0;
        for p in &sp.pieces {
            let dth = p.theta_b - p.theta_a;
            let soil = &self.section.soils[p.soil];
            let integral = match soil.strength {
                Strength::Undrained { gradient, .. } if gradient != 0.0 => {
                    let nodes = [
                        (-0.774_596_669_241_483_4, 5.0 / 9.0),
                        (0.0, 8.0 / 9.0),
                        (0.774_596_669_241_483_4, 5.0 / 9.0),
                    ];
                    let mut s = 0.0;
                    for (xi, wt) in nodes {
                        let th = p.theta_a + 0.5 * dth * (1.0 + xi);
                        let r = p.r_at(th);
                        let z = sp.centre.1 + r * th.sin();
                        let (c, _, _) = self.strength(p.soil, z)?;
                        s += 0.5 * dth * wt * c * r * r;
                    }
                    s
                }
                _ => {
                    let z = sp.centre.1 + p.r_a * p.theta_a.sin();
                    let (c, _, _) = self.strength(p.soil, z)?;
                    let x = 2.0 * p.t * dth;
                    let fac = if x.abs() < 1e-12 {
                        dth
                    } else {
                        x.exp_m1() / (2.0 * p.t)
                    };
                    c * p.r_a * p.r_a * fac
                }
            };
            d += integral / f;
        }
        Some(d)
    }

    fn spiral_balance(
        &self,
        c: P2,
        xx: f64,
        f: f64,
        kh: f64,
        kv: f64,
    ) -> Option<(Balance, Spiral, BlockData)> {
        let sp = self.spiral(c, xx, f)?;
        let d = self.spiral_dissipation(&sp, f)?;
        let data = self.block_data(&sp.block, true);
        let work = self.external(&[(&data, Velocity::Rotation(c))], kh, kv);
        Some((
            Balance {
                d_base: d,
                d_interfaces: 0.0,
                work,
            },
            sp,
            data,
        ))
    }

    fn spiral_factor(&self, c: P2, xx: f64, seed: f64) -> (Root, usize) {
        let mut best = (Root::Invalid, 0);
        for (i, &(kh, kv)) in self.variants.iter().enumerate() {
            let r = critical_f(
                |f| self.spiral_balance(c, xx, f, kh, kv).and_then(|b| b.0.g()),
                seed,
            );
            best = merge(best, (r, i));
        }
        best
    }
}

fn merge(a: (Root, usize), b: (Root, usize)) -> (Root, usize) {
    match (a.0, b.0) {
        (Root::Found(x), Root::Found(y)) => {
            if y < x {
                b
            } else {
                a
            }
        }
        (Root::Found(_), _) => a,
        (_, Root::Found(_)) => b,
        (Root::Failed, _) => a,
        (_, Root::Failed) => b,
        _ => a,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Portion {
    c_int: f64,

    tan_phi: f64,
}

#[derive(Clone, Debug)]
struct Wedges {
    base: Vec<P2>,
    tops: Vec<P2>,
    angles: Vec<f64>,
    blocks: Vec<BlockData>,
    base_parts: Vec<Vec<Portion>>,
    iface_parts: Vec<Vec<Portion>>,
}

fn unit(a: P2, b: P2) -> Option<P2> {
    let d = (b.0 - a.0, b.1 - a.1);
    let l = d.0.hypot(d.1);
    (l > 0.0).then(|| (d.0 / l, d.1 / l))
}

fn segment_psi(parts: &[Portion], f: f64) -> Option<f64> {
    let psi = parts
        .iter()
        .map(|p| (p.tan_phi / f).atan())
        .fold(0.0f64, f64::max);
    if psi > 0.0 && parts.iter().any(|p| p.tan_phi == 0.0 && p.c_int > 0.0) {
        return None;
    }
    Some(psi)
}

fn segment_dissipation(parts: &[Portion], j: f64, psi: f64, f: f64) -> f64 {
    parts
        .iter()
        .map(|p| {
            if p.tan_phi > 0.0 {
                p.c_int / p.tan_phi * j * psi.sin()
            } else {
                p.c_int / f * j
            }
        })
        .sum()
}

fn solve2(d: P2, j: P2, v: P2) -> Option<(f64, f64)> {
    let det = d.0 * (-j.1) - (-j.0) * d.1;
    if det.abs() < 1e-14 {
        return None;
    }
    let a = (v.0 * (-j.1) - (-j.0) * v.1) / det;
    let b = (d.0 * v.1 - d.1 * v.0) / det;
    Some((a, b))
}

type Hodograph = (Vec<P2>, Vec<P2>, Vec<f64>, Vec<f64>);

fn hodograph(w: &Wedges, f: f64) -> Option<Hodograph> {
    let n = w.base.len() - 1;
    let mut psis_b = Vec::with_capacity(n);
    let mut dirs = Vec::with_capacity(n);
    for i in 0..n {
        let e = unit(w.base[i], w.base[i + 1])?;
        let nn = (-e.1, e.0);
        let psi = segment_psi(&w.base_parts[i], f)?;
        psis_b.push(psi);
        dirs.push((
            psi.cos() * e.0 + psi.sin() * nn.0,
            psi.cos() * e.1 + psi.sin() * nn.1,
        ));
    }
    let mut v = vec![dirs[0]];
    let mut jumps = Vec::with_capacity(n.saturating_sub(1));
    let mut psis_i = Vec::with_capacity(n.saturating_sub(1));
    for j in 0..n - 1 {
        let t = unit(w.base[j + 1], w.tops[j + 1])?;
        let m = (t.1, -t.0);
        let psi = segment_psi(&w.iface_parts[j], f)?;
        let mut best: Option<(f64, f64, P2)> = None;
        for sg in [1.0, -1.0] {
            let jd = (
                sg * psi.cos() * t.0 + psi.sin() * m.0,
                sg * psi.cos() * t.1 + psi.sin() * m.1,
            );
            if let Some((a, b)) = solve2(dirs[j + 1], jd, v[j]) {
                let tol = 1e-12 * (v[j].0.hypot(v[j].1));
                if a > tol && b >= -tol && best.is_none_or(|bb| b.max(0.0) < bb.1) {
                    best = Some((a, b.max(0.0), jd));
                }
            }
        }
        let (a, b, jd) = best?;
        v.push((a * dirs[j + 1].0, a * dirs[j + 1].1));

        jumps.push((b * jd.0, b * jd.1));
        psis_i.push(psi);
    }
    Some((v, jumps, psis_b, psis_i))
}

impl Env<'_> {
    fn portions(&self, a: P2, b: P2, inward: Option<P2>) -> Option<Vec<Portion>> {
        let d = (b.0 - a.0, b.1 - a.1);
        let l = d.0.hypot(d.1);
        let mut ts = vec![0.0, 1.0];
        for e in &self.section.edges {
            if let Some((t, _, _)) = geom::segment_intersection(a, b, e.a, e.b) {
                ts.push(t);
            }
        }
        geom::sort_dedup(&mut ts, 1e-12);
        let eps = 1e-9 * self.scale;
        let mut out: Vec<(usize, Portion)> = Vec::new();
        for w in ts.windows(2) {
            if w[1] - w[0] <= 1e-12 {
                continue;
            }
            let m = 0.5 * (w[0] + w[1]);
            let pm = (a.0 + m * d.0, a.1 + m * d.1);
            let q = match inward {
                Some(n) => (pm.0 + eps * n.0, pm.1 + eps * n.1),
                None => pm,
            };
            let soil = self.soil_at(q).or_else(|| self.soil_at(pm))?;
            let len = l * (w[1] - w[0]);
            let mut c_int = 0.0;
            let mut tan_phi = 0.0;
            let nodes = [
                (-0.774_596_669_241_483_4, 5.0 / 9.0),
                (0.0, 8.0 / 9.0),
                (0.774_596_669_241_483_4, 5.0 / 9.0),
            ];
            for (xi, wt) in nodes {
                let tq = m + 0.5 * (w[1] - w[0]) * xi;
                let z = a.1 + tq * d.1;
                let (c, tp, _) = self.strength(soil, z)?;
                c_int += 0.5 * len * wt * c;
                tan_phi = tp;
            }
            match out.last_mut() {
                Some((s, p)) if *s == soil => p.c_int += c_int,
                _ => out.push((soil, Portion { c_int, tan_phi })),
            }
        }
        Some(out.into_iter().map(|x| x.1).collect())
    }

    fn interface_top(&self, b: P2, delta: f64) -> Option<P2> {
        let dir = (delta.sin(), delta.cos());
        let far = (
            b.0 + 4.0 * self.scale * dir.0,
            b.1 + 4.0 * self.scale * dir.1,
        );
        let g = &self.section.ground;
        let mut best: Option<(f64, P2)> = None;
        for w in g.windows(2) {
            if let Some((t, _, p)) = geom::segment_intersection(b, far, w[0], w[1]) {
                if t > 1e-12 && best.is_none_or(|bb| t < bb.0) {
                    best = Some((t, p));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn wedges(&self, base: &[P2], angles: &[f64]) -> Option<Wedges> {
        let n = base.len() - 1;
        if n < 1 || angles.len() != n - 1 {
            return None;
        }
        let s = self.section;
        let tol = 1e-9 * self.scale;
        let mut base = base.to_vec();
        for i in [0, n] {
            base[i].1 = self.ground(base[i].0)?;
        }
        for w in base.windows(2) {
            if w[1].0 <= w[0].0 + tol {
                return None;
            }
        }
        if base[0].0 < s.x_min || base[n].0 > s.x_max {
            return None;
        }
        for p in &base[1..n] {
            if p.1 >= self.ground(p.0)? - tol || p.1 <= s.z_min {
                return None;
            }
        }
        let mut tops = vec![base[0]];
        for j in 1..n {
            if angles[j - 1].abs() > MAX_INTERFACE_ANGLE {
                return None;
            }
            tops.push(self.interface_top(base[j], angles[j - 1])?);
        }
        tops.push(base[n]);
        for w in tops.windows(2) {
            if w[1].0 <= w[0].0 + tol {
                return None;
            }
        }

        for j in 1..n {
            for i in 0..n {
                if i + 1 == j || i == j {
                    continue;
                }
                if geom::segments_cross_properly(base[j], tops[j], base[i], base[i + 1]) {
                    return None;
                }
            }
            for k in j + 1..n {
                if geom::segments_cross_properly(base[j], tops[j], base[k], tops[k]) {
                    return None;
                }
            }
        }
        let mut blocks = Vec::with_capacity(n);
        for i in 0..n {
            let mut ring = vec![base[i], base[i + 1]];
            let mut sides = vec![Side::Slip];
            if i + 1 < n {
                ring.push(tops[i + 1]);
                sides.push(Side::Slip);
            }
            let top = self.ground_between_desc(tops[i].0, tops[i + 1].0);
            ring.extend(top.iter().copied());
            sides.extend(std::iter::repeat_n(Side::Ground, top.len()));
            if i > 0 {
                ring.push(tops[i]);
                sides.push(Side::Ground);
            }
            sides.push(if i > 0 { Side::Slip } else { Side::Ground });
            if geom::signed_area(&ring) <= 1e-12 * self.scale * self.scale {
                return None;
            }
            blocks.push(Block { ring, sides });
        }
        let mut base_parts = Vec::with_capacity(n);
        for i in 0..n {
            let e = unit(base[i], base[i + 1])?;
            base_parts.push(self.portions(base[i], base[i + 1], Some((-e.1, e.0)))?);
        }
        let mut iface_parts = Vec::with_capacity(n - 1);
        for j in 1..n {
            iface_parts.push(self.portions(base[j], tops[j], None)?);
        }
        let blocks = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| self.block_data(b, i + 1 == n))
            .collect();
        Some(Wedges {
            base,
            tops,
            angles: angles.to_vec(),
            blocks,
            base_parts,
            iface_parts,
        })
    }

    fn wedge_balance(
        &self,
        w: &Wedges,
        f: f64,
        kh: f64,
        kv: f64,
    ) -> Option<(Balance, Vec<P2>, Vec<P2>)> {
        let (v, jumps, psis_b, psis_i) = hodograph(w, f)?;
        let mut d_base = 0.0;
        for (i, vi) in v.iter().enumerate() {
            d_base += segment_dissipation(&w.base_parts[i], vi.0.hypot(vi.1), psis_b[i], f);
        }
        let mut d_if = 0.0;
        for (j, jj) in jumps.iter().enumerate() {
            d_if += segment_dissipation(&w.iface_parts[j], jj.0.hypot(jj.1), psis_i[j], f);
        }
        let blocks: Vec<(&BlockData, Velocity)> = w
            .blocks
            .iter()
            .zip(&v)
            .map(|(b, vi)| (b, Velocity::Translation(*vi)))
            .collect();
        let work = self.external(&blocks, kh, kv);
        Some((
            Balance {
                d_base,
                d_interfaces: d_if,
                work,
            },
            v,
            jumps,
        ))
    }

    fn wedge_factor(&self, w: &Wedges, seed: f64) -> (Root, usize) {
        let mut best = (Root::Invalid, 0);
        for (i, &(kh, kv)) in self.variants.iter().enumerate() {
            let r = critical_f(
                |f| self.wedge_balance(w, f, kh, kv).and_then(|b| b.0.g()),
                seed,
            );
            best = merge(best, (r, i));
        }
        best
    }
}

fn compass(
    mut x: Vec<f64>,
    mut fx: f64,
    mut steps: Vec<f64>,
    floors: &[f64],
    max_evals: u32,
    mut f: impl FnMut(&[f64], f64) -> Option<f64>,
) -> (Vec<f64>, f64, u32) {
    let mut evals = 0u32;
    loop {
        let mut improved = false;
        for k in 0..x.len() {
            for sg in [1.0, -1.0] {
                if evals >= max_evals {
                    return (x, fx, evals);
                }
                let mut c = x.clone();
                c[k] += sg * steps[k];
                evals += 1;
                if let Some(v) = f(&c, fx) {
                    if v < fx {
                        x = c;
                        fx = v;
                        improved = true;
                        break;
                    }
                }
            }
        }
        if !improved {
            for s in &mut steps {
                *s *= 0.5;
            }
            if steps.iter().zip(floors).all(|(s, fl)| s < fl) {
                return (x, fx, evals);
            }
        }
    }
}

fn nelder_mead(
    x: Vec<f64>,
    fx: f64,
    size: &[f64],
    floors: &[f64],
    max_evals: u32,
    mut f: impl FnMut(&[f64], f64) -> Option<f64>,
) -> (Vec<f64>, f64, u32) {
    let n = x.len();
    let mut evals = 0u32;
    let mut best = fx;
    let mut eval = |p: &[f64], best: &mut f64, evals: &mut u32| -> f64 {
        *evals += 1;
        match f(p, *best) {
            Some(v) if v.is_finite() => {
                if v < *best {
                    *best = v;
                }
                v
            }
            _ => f64::INFINITY,
        }
    };
    let mut simplex: Vec<(Vec<f64>, f64, u32)> = vec![(x.clone(), fx, 0)];
    let mut age = 1u32;
    for k in 0..n {
        if evals >= max_evals {
            break;
        }
        let mut p = x.clone();
        p[k] += size[k];
        let v = eval(&p, &mut best, &mut evals);
        simplex.push((p, v, age));
        age += 1;
    }
    if simplex.len() < n + 1 {
        return (x, fx, evals);
    }
    let point = |c: &[f64], w: &[f64], a: f64| -> Vec<f64> {
        c.iter().zip(w).map(|(ci, wi)| ci + a * (wi - ci)).collect()
    };
    while evals < max_evals {
        simplex.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)));
        let small = (0..n).all(|k| {
            let lo = simplex.iter().map(|s| s.0[k]).fold(f64::INFINITY, f64::min);
            let hi = simplex
                .iter()
                .map(|s| s.0[k])
                .fold(f64::NEG_INFINITY, f64::max);
            hi - lo < floors[k]
        });
        let flat = simplex[n].1 - simplex[0].1 <= 1e-12 * simplex[0].1.abs();
        if small && flat {
            break;
        }
        let mut c = vec![0.0; n];
        for s in &simplex[..n] {
            for (ck, sk) in c.iter_mut().zip(&s.0) {
                *ck += sk / n as f64;
            }
        }
        let worst = simplex[n].clone();
        let r = point(&c, &worst.0, -1.0);
        let fr = eval(&r, &mut best, &mut evals);
        if fr < simplex[0].1 {
            let e = point(&c, &worst.0, -2.0);
            let fe = eval(&e, &mut best, &mut evals);
            simplex[n] = if fe < fr { (e, fe, age) } else { (r, fr, age) };
            age += 1;
        } else if fr < simplex[n - 1].1 {
            simplex[n] = (r, fr, age);
            age += 1;
        } else {
            let k = point(&c, &worst.0, 0.5);
            let fk = eval(&k, &mut best, &mut evals);
            if fk < worst.1 {
                simplex[n] = (k, fk, age);
                age += 1;
            } else {
                let b = simplex[0].0.clone();
                for s in simplex.iter_mut().skip(1) {
                    if evals >= max_evals {
                        break;
                    }
                    let p = point(&b, &s.0, 0.5);
                    let v = eval(&p, &mut best, &mut evals);
                    *s = (p, v, age);
                    age += 1;
                }
            }
        }
    }
    simplex.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.cmp(&b.2)));
    if simplex[0].1 < fx {
        (simplex[0].0.clone(), simplex[0].1, evals)
    } else {
        (x, fx, evals)
    }
}

pub fn analyze_yield_design(
    model: &Model,
    request: &Request,
    hooks: &Hooks,
) -> Result<YieldDesignReport, Error> {
    let settings = model
        .yield_design
        .as_ref()
        .ok_or_else(|| Error::Request("the model has no yield-design settings".into()))?;
    if request.calculation.is_some() {
        return Err(Error::Request(
            "a yield-design analysis takes its settings from the model: leave `calculation` unset"
                .into(),
        ));
    }
    if request.threads == Some(0) {
        return Err(Error::Request("threads must be at least 1".into()));
    }
    let ids: Vec<u32> = match &request.situations {
        Some(v) => v.clone(),
        None => model.situations.iter().map(|s| s.id).collect(),
    };
    let mut sits = Vec::with_capacity(ids.len());
    for id in &ids {
        sits.push(
            model
                .situation(*id)
                .ok_or_else(|| Error::Request(format!("unknown situation {id}")))?,
        );
    }
    let mut diags = crate::validate::entities(model);
    diags.extend(check(model, settings, &sits));
    for m in &settings.mechanisms {
        if let Mechanism::MultiWedge { start, method, .. } = m {
            if !matches!(start, Search::Polyline { .. } | Search::Circle { .. }) {
                diags.extend(crate::validate::calculation(&crate::model::Calculation {
                    methods: vec![*method],
                    search: start.clone(),
                    slices: model.calculation.slices.clone(),
                }));
            }
        }
    }
    let errors: Vec<Diagnostic> = diags
        .iter()
        .filter(|d| d.level == Level::Error)
        .cloned()
        .collect();
    if !errors.is_empty() {
        return Err(Error::Invalid(errors));
    }
    diags.push(diag(
        Level::Info,
        "yield_design.associated_flow",
        "yield design (upper bound): associated flow assumed for every soil (dilatancy angle = φ′); for soils with a lower dilatancy the result is not a bound of the real soil".into(),
        vec![],
        None,
    ));

    let section0 = Section::new(model);
    let mirror = crate::slicing::into_slope(&section0) > 0.0;
    let frame = if mirror {
        mirrored(model)
    } else {
        model.clone()
    };
    let section = Section::new(&frame);
    let pool = match request.threads {
        Some(n) => Some(
            rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .build()
                .map_err(|e| Error::Request(format!("thread pool: {e}")))?,
        ),
        None => None,
    };
    let total = (sits.len() * settings.mechanisms.len()).max(1) as f64;
    let mut done = 0usize;
    let mut situations = Vec::with_capacity(sits.len());
    for sit0 in &sits {
        let sit = frame.situation(sit0.id).expect("same situations");
        let env = Env::new(&frame, &section, sit);
        let mut results = Vec::with_capacity(settings.mechanisms.len());
        for (k, mech) in settings.mechanisms.iter().enumerate() {
            if hooks.cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(Error::Cancelled);
            }
            let label = format!("mechanism {}", k + 1);
            let r = match mech {
                Mechanism::LogSpiral { x, z, exit, refine } => {
                    let (x, exit) = if mirror {
                        (mirror_range(*x), mirror_range(*exit))
                    } else {
                        (*x, *exit)
                    };
                    spiral_search(&env, x, *z, exit, *refine, pool.as_ref(), hooks)?
                }
                Mechanism::MultiWedge {
                    start,
                    method,
                    vertices,
                    interfaces,
                    optimise,
                } => {
                    let base = start_base(model, &section0, sit0, start, *method, *vertices);
                    match base {
                        Err(msg) => {
                            diags.push(diag(
                                Level::Warning,
                                "yield_design.start_failed",
                                format!("{label}: {msg}"),
                                vec![],
                                Some(sit0.id),
                            ));
                            empty(MechanismKind::MultiWedge, &env)
                        }
                        Ok(base) => {
                            let base: Vec<P2> = if mirror {
                                base.iter().map(|p| (-p.0, p.1)).collect()
                            } else {
                                base
                            };
                            let n_inner = base.len().saturating_sub(2);
                            let angles = match interfaces {
                                Some(a) if a.len() != n_inner => {
                                    return Err(Error::Invalid(vec![diag(
                                        Level::Error,
                                        "yield_design.invalid",
                                        format!(
                                            "{label}: {} interface angles for {n_inner} inner base vertices",
                                            a.len()
                                        ),
                                        vec![],
                                        Some(sit0.id),
                                    )]));
                                }
                                Some(a) => a.clone(),
                                None => vec![0.0; n_inner],
                            };
                            wedge_search(&env, base, angles, *optimise)
                        }
                    }
                }
            };
            let r = if mirror { mirror_result(r) } else { r };
            if r.n_valid == 0 {
                diags.push(diag(
                    Level::Warning,
                    "yield_design.no_valid_mechanism",
                    format!("{label}: no mechanism tried forms a valid rigid block"),
                    vec![],
                    Some(sit0.id),
                ));
            } else if r.fs.is_none() {
                diags.push(diag(
                    Level::Warning,
                    "yield_design.no_factor",
                    format!("{label}: no valid mechanism has a factor (no driving work, or the geometry fails before D = P)"),
                    vec![],
                    Some(sit0.id),
                ));
            }
            if r.n_failed > 0 {
                diags.push(diag(
                    Level::Info,
                    "yield_design.failed_mechanisms",
                    format!(
                        "{label}: {} of {} valid mechanisms without a factor",
                        r.n_failed, r.n_valid
                    ),
                    vec![],
                    Some(sit0.id),
                ));
            }
            results.push(r);
            done += 1;
            if let Some(p) = hooks.progress {
                p(done as f64 / total);
            }
        }
        situations.push(YieldSituationResult {
            situation: sit0.id,
            name: sit0.name.clone(),
            mechanisms: results,
        });
    }
    Ok(YieldDesignReport {
        situations,
        diagnostics: diags,
        provenance: provenance(),
    })
}

fn provenance() -> Provenance {
    let mut p = crate::provenance();
    p.references
        .extend(REFERENCES.iter().map(|s| (*s).to_string()));
    p
}

pub const REFERENCES: &[&str] = &[
    "Chen W.F. (1975), Limit Analysis and Soil Plasticity, Elsevier",
    "Chen W.F., Giger M.W., Fang H.Y. (1969), On the limit analysis of stability of slopes, Soils and Foundations 9(4)",
    "Michalowski R.L. (1995), Slope stability analysis: a kinematical approach, Géotechnique 45(2)",
    "Michalowski R.L. (2002), Stability charts for uniform slopes, J. Geotech. Geoenviron. Eng. 128(4)",
    "Donald I.B., Chen Z. (1997), Slope stability analysis by the upper bound approach: fundamentals and methods, Can. Geotech. J. 34(6)",
];

fn empty(kind: MechanismKind, env: &Env) -> MechanismResult {
    MechanismResult {
        kind,
        fs: None,
        required: env.factors.required,
        critical: None,
        n_tried: 0,
        n_valid: 0,
        n_failed: 0,
    }
}

fn start_base(
    model: &Model,
    section: &Section,
    sit: &Situation,
    start: &Search,
    method: Method,
    vertices: u32,
) -> Result<Vec<P2>, String> {
    use crate::slicing::Surface;
    let from_surface = |s: &Surface| -> Result<Vec<P2>, String> {
        let (xa, xb) = crate::slicing::mass(section, s)
            .map_err(|e| format!("the start surface: {}", e.message()))?;
        let pts: Vec<P2> = match s {
            Surface::Polyline(p) => {
                let mut v = vec![(xa, section.ground_z(xa).unwrap_or(f64::NAN))];
                v.extend(p.iter().copied().filter(|q| q.0 > xa && q.0 < xb));
                v.push((xb, section.ground_z(xb).unwrap_or(f64::NAN)));
                v
            }
            Surface::Circle { .. } => geom::linspace(xa, xb, vertices.max(2))
                .into_iter()
                .enumerate()
                .map(|(i, x)| {
                    if i == 0 || i + 1 == vertices.max(2) as usize {
                        (x, section.ground_z(x).unwrap_or(f64::NAN))
                    } else {
                        (x, s.z(x).unwrap_or(f64::NAN))
                    }
                })
                .collect(),
        };
        if pts.iter().any(|p| !p.1.is_finite()) {
            return Err("the start surface leaves the section".into());
        }
        Ok(pts)
    };
    let pts = match start {
        Search::Polyline { points } => from_surface(&Surface::Polyline(points.clone()))?,
        Search::Circle { xc, zc, r } => from_surface(&Surface::Circle {
            xc: *xc,
            zc: *zc,
            r: *r,
        })?,
        other => {
            let calc = crate::model::Calculation {
                methods: vec![method],
                search: other.clone(),
                slices: model.calculation.slices.clone(),
            };
            let mut ev = crate::search::Evaluator::new(model, section, sit, calc.slices.count);
            ev.function = calc.slices.function;
            let hooks = Hooks::default();
            let progress = crate::search::Progress {
                hooks: &hooks,
                start: 0.0,
                span: 1.0,
            };
            let (res, _) = crate::search::run(&ev, other, &[method], None, &progress)
                .map_err(|e| format!("the start search: {e}"))?;
            let crit = res[0]
                .critical
                .as_ref()
                .ok_or_else(|| format!("the start search ({method:?}) found no surface"))?;
            let s = match &crit.surface {
                SurfaceGeometry::Circle { xc, zc, r } => Surface::Circle {
                    xc: *xc,
                    zc: *zc,
                    r: *r,
                },
                SurfaceGeometry::Polyline { points } => Surface::Polyline(points.clone()),
            };
            from_surface(&s)?
        }
    };

    let upslope_right = crate::slicing::into_slope(section) > 0.0;
    Ok(if upslope_right {
        pts.into_iter().rev().collect()
    } else {
        pts
    })
}

fn spiral_search(
    env: &Env,
    x: (f64, f64, u32),
    z: (f64, f64, u32),
    exit: (f64, f64, u32),
    refine: bool,
    pool: Option<&rayon::ThreadPool>,
    hooks: &Hooks,
) -> Result<MechanismResult, Error> {
    let s = env.section;
    let (xs, zs) = crate::search::grid_axes(s, x, z);
    let exits = if exit.0.is_nan() || exit.1.is_nan() {
        let (lo, hi) = (s.ground[0].0, s.ground[s.ground.len() - 1].0);
        let n = exit.2;
        let mut v: Vec<f64> = (1..=n)
            .map(|i| lo + (hi - lo) * f64::from(i) / f64::from(n + 1))
            .collect();
        v.extend(s.ground[1..s.ground.len() - 1].iter().map(|p| p.0));
        geom::sort_dedup(&mut v, 1e-9 * s.scale());
        v
    } else {
        geom::linspace(exit.0, exit.1, exit.2)
    };
    let mut jobs = Vec::with_capacity(xs.len() * zs.len() * exits.len());
    for &zc in &zs {
        for &xc in &xs {
            for &xx in &exits {
                jobs.push((xc, zc, xx));
            }
        }
    }
    let counter = AtomicUsize::new(0);
    let work = |j: &(f64, f64, f64)| -> Option<(Root, usize)> {
        if hooks.cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return None;
        }
        let r = env.spiral_factor((j.0, j.1), j.2, 1.0);
        counter.fetch_add(1, Ordering::Relaxed);
        Some(r)
    };
    let outcomes: Vec<Option<(Root, usize)>> = match pool {
        None => jobs.iter().map(work).collect(),
        Some(p) => p.install(|| jobs.par_iter().map(work).collect()),
    };
    if outcomes.iter().any(Option::is_none) {
        return Err(Error::Cancelled);
    }
    let mut n_valid = 0u32;
    let mut n_failed = 0u32;
    let mut best: Option<(f64, usize, (f64, f64, f64))> = None;
    for (i, (o, j)) in outcomes.iter().flatten().zip(&jobs).enumerate() {
        match o.0 {
            Root::Invalid => {}
            Root::Failed => {
                n_valid += 1;
                n_failed += 1;
            }
            Root::Found(f) => {
                n_valid += 1;
                if best.is_none_or(|b| f < b.0) {
                    best = Some((f, i, *j));
                }
            }
        }
    }
    let mut n_tried = jobs.len() as u32;
    if let (true, Some((f0, _, p0))) = (refine, best) {
        let step = |v: &[f64], d: f64| {
            if v.len() > 1 {
                (v[1] - v[0]).abs()
            } else {
                d
            }
        };
        let h = 0.1 * s.scale();
        let steps = vec![step(&xs, h), step(&zs, h), step(&exits, h)];
        let floor = 1e-4 * s.scale();
        let mut extra_valid = 0u32;
        let mut extra_failed = 0u32;
        let (p, f, evals) = compass(
            vec![p0.0, p0.1, p0.2],
            f0,
            steps,
            &[floor; 3],
            600,
            |c, cur| match env.spiral_factor((c[0], c[1]), c[2], cur).0 {
                Root::Found(f) => {
                    extra_valid += 1;
                    Some(f)
                }
                Root::Failed => {
                    extra_valid += 1;
                    extra_failed += 1;
                    None
                }
                Root::Invalid => None,
            },
        );
        let size = vec![0.02 * s.scale(); 3];
        let (p, f, evals2) = nelder_mead(p, f, &size, &[floor; 3], 600, |c, cur| {
            match env.spiral_factor((c[0], c[1]), c[2], cur).0 {
                Root::Found(f) => {
                    extra_valid += 1;
                    Some(f)
                }
                Root::Failed => {
                    extra_valid += 1;
                    extra_failed += 1;
                    None
                }
                Root::Invalid => None,
            }
        });
        n_tried += evals + evals2;
        n_valid += extra_valid;
        n_failed += extra_failed;
        best = Some((f, 0, (p[0], p[1], p[2])));
    }
    let critical = best.and_then(|(_, _, p)| spiral_critical(env, (p.0, p.1), p.2));
    Ok(MechanismResult {
        kind: MechanismKind::LogSpiral,
        fs: critical.as_ref().map(|c| c.fs),
        required: env.factors.required,
        critical,
        n_tried,
        n_valid,
        n_failed,
    })
}

fn work_rates(b: &Balance) -> WorkRates {
    WorkRates {
        weight: b.work.weight,
        seismic: b.work.seismic,
        loads: b.work.loads,
        water: b.work.water,
        external: b.work.total(),
        dissipation_base: b.d_base,
        dissipation_interfaces: b.d_interfaces,
        dissipation: b.d_base + b.d_interfaces,
    }
}

fn spiral_critical(env: &Env, c: P2, xx: f64) -> Option<CriticalMechanism> {
    let (root, var) = env.spiral_factor(c, xx, 1.0);
    let Root::Found(f) = root else {
        return None;
    };
    let (kh, kv) = env.variants[var];
    let (bal, sp, data) = env.spiral_balance(c, xx, f, kh, kv)?;
    let pieces = sp
        .pieces
        .iter()
        .map(|p| SpiralPiece {
            theta_start: p.theta_a,
            theta_end: p.theta_b,
            r_start: p.r_a,
            r_end: p.r_at(p.theta_b),
            tan_phi: p.t,
            soil: env.section.soils[p.soil].id,
        })
        .collect();
    Some(CriticalMechanism {
        fs: f / env.factors.gamma_r,
        fs_raw: f,
        kh,
        kv,
        entry: sp.points[0],
        exit: sp.points[sp.points.len() - 1],
        weight: data.mass.w,
        area: data.mass.area,
        geometry: MechanismGeometry::LogSpiral {
            xc: c.0,
            zc: c.1,
            clockwise: false,
            points: sp.points.clone(),
            pieces,
        },
        work: work_rates(&bal),
    })
}

fn wedge_search(env: &Env, base: Vec<P2>, angles: Vec<f64>, optimise: bool) -> MechanismResult {
    let n = base.len() - 1;
    let eval = |base: &[P2], angles: &[f64], seed: f64| -> (Root, Option<Wedges>) {
        match env.wedges(base, angles) {
            None => (Root::Invalid, None),
            Some(w) => (env.wedge_factor(&w, seed).0, Some(w)),
        }
    };
    let (r0, _) = eval(&base, &angles, 1.0);
    let mut n_tried = 1u32;
    let (mut n_valid, mut n_failed) = match r0 {
        Root::Invalid => (0, 0),
        Root::Failed => (1, 1),
        Root::Found(_) => (1, 0),
    };
    let mut best = match r0 {
        Root::Found(f) => Some((f, base.clone(), angles.clone())),
        _ => None,
    };
    if let (true, Some((f0, b0, a0))) = (optimise, best.clone()) {
        let chord = (b0[n].0 - b0[0].0).hypot(b0[n].1 - b0[0].1);

        let mut p = vec![b0[0].0, b0[n].0];
        for q in &b0[1..n] {
            p.push(q.0);
            p.push(q.1);
        }
        p.extend(a0.iter().copied());
        let n_pos = 2 + 2 * (n - 1);
        let mut steps = vec![0.05 * chord; n_pos];
        steps.extend(std::iter::repeat_n(5f64.to_radians(), n - 1));
        let mut floors = vec![1e-3 * chord; n_pos];
        floors.extend(std::iter::repeat_n(0.05f64.to_radians(), n - 1));
        let unpack = |p: &[f64]| -> (Vec<P2>, Vec<f64>) {
            let mut b = vec![(p[0], 0.0)];
            for i in 0..n - 1 {
                b.push((p[2 + 2 * i], p[3 + 2 * i]));
            }
            b.push((p[1], 0.0));
            (b, p[n_pos..].to_vec())
        };
        let (mut ev, mut fl) = (0u32, 0u32);
        let (p, f, evals) = compass(p, f0, steps, &floors, 3000, |c, cur| {
            let (b, a) = unpack(c);
            match eval(&b, &a, cur).0 {
                Root::Found(f) => {
                    ev += 1;
                    Some(f)
                }
                Root::Failed => {
                    ev += 1;
                    fl += 1;
                    None
                }
                Root::Invalid => None,
            }
        });
        let mut size = vec![0.01 * chord; n_pos];
        size.extend(std::iter::repeat_n(1f64.to_radians(), n - 1));
        let (p, f, evals2) = nelder_mead(p, f, &size, &floors, 1500, |c, cur| {
            let (b, a) = unpack(c);
            match eval(&b, &a, cur).0 {
                Root::Found(f) => {
                    ev += 1;
                    Some(f)
                }
                Root::Failed => {
                    ev += 1;
                    fl += 1;
                    None
                }
                Root::Invalid => None,
            }
        });
        n_tried += evals + evals2;
        n_valid += ev;
        n_failed += fl;
        let (b, a) = unpack(&p);
        best = Some((f, b, a));
    }
    let critical = best.and_then(|(_, b, a)| {
        let w = env.wedges(&b, &a)?;
        let (root, var) = env.wedge_factor(&w, 1.0);
        let Root::Found(f) = root else {
            return None;
        };
        let (kh, kv) = env.variants[var];
        let (bal, v, jumps) = env.wedge_balance(&w, f, kh, kv)?;
        Some(CriticalMechanism {
            fs: f / env.factors.gamma_r,
            fs_raw: f,
            kh,
            kv,
            entry: w.base[0],
            exit: w.base[n],
            weight: w.blocks.iter().map(|b| b.mass.w).sum(),
            area: w.blocks.iter().map(|b| b.mass.area).sum(),
            geometry: MechanismGeometry::MultiWedge {
                base: w.base.clone(),
                interfaces: (1..n).map(|j| (w.base[j], w.tops[j])).collect(),
                angles: w.angles.clone(),
                velocities: v,
                jumps,
            },
            work: work_rates(&bal),
        })
    });
    MechanismResult {
        kind: MechanismKind::MultiWedge,
        fs: critical.as_ref().map(|c| c.fs),
        required: env.factors.required,
        critical,
        n_tried,
        n_valid,
        n_failed,
    }
}

fn mirror_result(mut r: MechanismResult) -> MechanismResult {
    let m = |p: P2| (-p.0, p.1);
    if let Some(c) = &mut r.critical {
        c.entry = m(c.entry);
        c.exit = m(c.exit);
        match &mut c.geometry {
            MechanismGeometry::LogSpiral {
                xc,
                clockwise,
                points,
                pieces,
                ..
            } => {
                *xc = -*xc;
                *clockwise = !*clockwise;
                for p in points.iter_mut() {
                    *p = m(*p);
                }
                let flip = |th: f64| {
                    let a = std::f64::consts::PI - th;
                    if a > std::f64::consts::PI {
                        a - 2.0 * std::f64::consts::PI
                    } else {
                        a
                    }
                };
                for p in pieces.iter_mut() {
                    p.theta_start = flip(p.theta_start);
                    p.theta_end = flip(p.theta_end);
                }
            }
            MechanismGeometry::MultiWedge {
                base,
                interfaces,
                velocities,
                jumps,
                ..
            } => {
                for p in base.iter_mut() {
                    *p = m(*p);
                }
                for (a, b) in interfaces.iter_mut() {
                    *a = m(*a);
                    *b = m(*b);
                }
                for v in velocities.iter_mut().chain(jumps.iter_mut()) {
                    v.0 = -v.0;
                }
            }
        }
    }
    r
}
