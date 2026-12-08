use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::methods::Failure;
use crate::model::{Method, Model, Situation, Strength};
use crate::results::{Diagnostic, EntityKind, Level, Provenance};
use crate::section::{Conditions, Section};
use crate::{Hooks, Request};

pub const SLOPE3D_FILE_VERSION: u32 = 1;

fn slope3d_version() -> u32 {
    SLOPE3D_FILE_VERSION
}

pub const REFERENCES_3D: &[&str] = &[
    "Hungr O. (1987), An extension of Bishop's simplified method of slope stability analysis to three dimensions, Géotechnique 37(1)",
    "Hungr O., Salgado F.M., Byrne P.M. (1989), Evaluation of a three-dimensional method of slope stability analysis, Can. Geotech. J. 26(4)",
    "Baligh M.M., Azzouz A.S. (1975), End effects on stability of cohesive slopes, J. Geotech. Eng. Div. ASCE 101(GT11)",
    "Zhang X. (1988), Three-dimensional stability analysis of concave slopes in plan view, J. Geotech. Eng. 114(6)",
    "Whitman R.V., Bailey W.A. (1967), Use of computers for slope stability analysis, JSMFD ASCE 93(SM4)",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slope3d {
    #[serde(default = "slope3d_version")]
    pub version: u32,

    pub model: Model,

    #[serde(default)]
    pub extent: Extent,

    pub calculation: Calculation3d,
}

impl Slope3d {
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a 3-D problem always serialises")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Extent {
    #[serde(default)]
    pub y_min: Option<f64>,
    #[serde(default)]
    pub y_max: Option<f64>,
}

impl Extent {
    fn lo(&self) -> f64 {
        self.y_min.unwrap_or(f64::NEG_INFINITY)
    }
    fn hi(&self) -> f64 {
        self.y_max.unwrap_or(f64::INFINITY)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calculation3d {
    pub methods: Vec<Method>,
    pub search: Search3d,
    #[serde(default)]
    pub columns: Columns,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Columns {
    pub nx: u32,
    pub ny: u32,
}

impl Default for Columns {
    fn default() -> Self {
        Self { nx: 40, ny: 40 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Surface3d {
    Ellipsoid {
        xc: f64,
        yc: f64,
        zc: f64,
        ax: f64,
        ay: f64,
        az: f64,
    },

    Cylinder {
        xc: f64,
        zc: f64,
        r: f64,
        y1: f64,
        y2: f64,
        ends: CylinderEnds,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CylinderEnds {
    Ellipsoidal {
        length: f64,
    },

    Planar {
        #[serde(default)]
        resisting: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Search3d {
    Surface {
        surface: Surface3d,
    },

    EllipsoidGrid {
        x: (f64, f64, u32),
        z: (f64, f64, u32),
        r: (f64, f64, u32),
        ratio: (f64, f64, u32),
        #[serde(default)]
        yc: f64,
        #[serde(default)]
        refine: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report3d {
    pub situations: Vec<Situation3dResult>,
    pub diagnostics: Vec<Diagnostic>,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Situation3dResult {
    pub situation: u32,
    pub name: String,

    pub methods: Vec<Method3dResult>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Method3dResult {
    pub method: Method,

    pub fs: Option<f64>,
    pub required: f64,
    pub critical: Option<Surface3dResult>,

    pub trials: Vec<Trial3d>,
    pub n_valid: u32,
    pub n_failed: u32,
}

impl Method3dResult {
    pub fn ratio(&self) -> Option<f64> {
        self.fs.map(|f| f / self.required)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trial3d {
    pub surface: Surface3d,

    pub fs: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface3dResult {
    pub surface: Surface3d,

    pub fs: f64,
    pub fs_raw: f64,
    pub iterations: u32,

    pub direction: f64,

    pub seismic: (f64, f64),

    pub x_range: (f64, f64),
    pub y_range: (f64, f64),

    pub weight: f64,
    pub volume: f64,

    pub end_moment: f64,

    pub n_low_m: u32,
    pub columns: Vec<ColumnResult>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnResult {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,

    pub z_top: f64,
    pub z_base: f64,

    pub weight: f64,

    pub base_area: f64,

    pub alpha_x: f64,
    pub alpha_y: f64,

    pub u: f64,
    pub c: f64,
    pub phi: f64,
    pub soil: u32,

    pub normal: f64,
    pub shear: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid3d {
    NoMass,

    TooSmall,

    BaseOutsideSoil,

    Open,
}

impl Surface3d {
    pub fn axis(&self) -> (f64, f64) {
        match *self {
            Surface3d::Ellipsoid { xc, zc, .. } | Surface3d::Cylinder { xc, zc, .. } => (xc, zc),
        }
    }

    pub fn y_mid(&self) -> f64 {
        match *self {
            Surface3d::Ellipsoid { yc, .. } => yc,
            Surface3d::Cylinder { y1, y2, .. } => 0.5 * (y1 + y2),
        }
    }

    pub fn z(&self, x: f64, y: f64) -> Option<f64> {
        match *self {
            Surface3d::Ellipsoid {
                xc,
                yc,
                zc,
                ax,
                ay,
                az,
            } => {
                let s = 1.0 - ((x - xc) / ax).powi(2) - ((y - yc) / ay).powi(2);
                (s >= 0.0).then(|| zc - az * s.sqrt())
            }
            Surface3d::Cylinder {
                xc,
                zc,
                r,
                y1,
                y2,
                ends,
            } => {
                let e = (y1 - y).max(y - y2).max(0.0);
                match ends {
                    CylinderEnds::Ellipsoidal { length } => {
                        let s = 1.0 - ((x - xc) / r).powi(2) - (e / length).powi(2);
                        (s >= 0.0).then(|| zc - r * s.sqrt())
                    }
                    CylinderEnds::Planar { .. } => {
                        let s = r * r - (x - xc).powi(2);
                        (e == 0.0 && s >= 0.0).then(|| zc - s.sqrt())
                    }
                }
            }
        }
    }

    pub fn gradient(&self, x: f64, y: f64) -> (f64, f64) {
        match *self {
            Surface3d::Ellipsoid {
                xc, yc, ax, ay, az, ..
            } => {
                let (u, v) = ((x - xc) / ax, (y - yc) / ay);
                let s = (1.0 - u * u - v * v).max(1e-300).sqrt();
                (az * u / (ax * s), az * v / (ay * s))
            }
            Surface3d::Cylinder {
                xc,
                r,
                y1,
                y2,
                ends,
                ..
            } => match ends {
                CylinderEnds::Ellipsoidal { length } => {
                    let (e, sg) = if y < y1 {
                        (y1 - y, -1.0)
                    } else if y > y2 {
                        (y - y2, 1.0)
                    } else {
                        (0.0, 0.0)
                    };
                    let u = (x - xc) / r;
                    let s = (1.0 - u * u - (e / length).powi(2)).max(1e-300).sqrt();
                    (u / s, r * e * sg / (length * length * s))
                }
                CylinderEnds::Planar { .. } => {
                    let s = (r * r - (x - xc).powi(2)).max(1e-300).sqrt();
                    ((x - xc) / s, 0.0)
                }
            },
        }
    }

    fn y_interval(&self, x: f64, g: f64) -> Result<Option<(f64, f64)>, Invalid3d> {
        match *self {
            Surface3d::Ellipsoid {
                xc,
                yc,
                zc,
                ax,
                ay,
                az,
            } => {
                let t = 1.0 - ((x - xc) / ax).powi(2) - ((zc - g) / az).powi(2);
                if t <= 0.0 {
                    return Ok(None);
                }
                if g >= zc {
                    return Err(Invalid3d::Open);
                }
                let h = ay * t.sqrt();
                Ok(Some((yc - h, yc + h)))
            }
            Surface3d::Cylinder {
                xc,
                zc,
                r,
                y1,
                y2,
                ends,
            } => {
                let s = r * r - (x - xc).powi(2);
                if s <= 0.0 || zc - s.sqrt() >= g {
                    return Ok(None);
                }
                match ends {
                    CylinderEnds::Ellipsoidal { length } => {
                        if g >= zc {
                            return Err(Invalid3d::Open);
                        }
                        let t = 1.0 - ((x - xc) / r).powi(2) - ((zc - g) / r).powi(2);
                        let h = length * t.max(0.0).sqrt();
                        Ok(Some((y1 - h, y2 + h)))
                    }
                    CylinderEnds::Planar { .. } => Ok(Some((y1, y2))),
                }
            }
        }
    }
    fn finite(&self) -> bool {
        match *self {
            Surface3d::Ellipsoid {
                xc,
                yc,
                zc,
                ax,
                ay,
                az,
            } => {
                [xc, yc, zc, ax, ay, az].iter().all(|v| v.is_finite())
                    && ax > 0.0
                    && ay > 0.0
                    && az > 0.0
            }
            Surface3d::Cylinder {
                xc,
                zc,
                r,
                y1,
                y2,
                ends,
            } => {
                let ok_ends = match ends {
                    CylinderEnds::Ellipsoidal { length } => length.is_finite() && length > 0.0,
                    CylinderEnds::Planar { .. } => true,
                };
                [xc, zc, r, y1, y2].iter().all(|v| v.is_finite()) && r > 0.0 && y2 >= y1 && ok_ends
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Column {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub z_top: f64,
    pub z_base: f64,

    pub weight: f64,
    pub z_g: f64,
    pub p: f64,
    pub q: f64,
    pub area: f64,
    pub u: f64,
    pub c: f64,
    pub tan_phi: f64,
    pub undrained: bool,
    pub soil: u32,
}

#[derive(Clone, Debug)]
pub struct Columned {
    pub surface: Surface3d,
    pub columns: Vec<Column>,

    pub direction: f64,
    pub axis: (f64, f64),
    pub x_range: (f64, f64),
    pub y_range: (f64, f64),

    pub end_moment: f64,
}

pub struct Context3d<'a> {
    pub section: &'a Section,
    pub cond: Conditions,
    pub situation: &'a Situation,
    pub extent: Extent,
    pub columns: Columns,

    pub variants: Vec<(f64, f64)>,
}

impl<'a> Context3d<'a> {
    pub fn new(
        model: &Model,
        section: &'a Section,
        situation: &'a Situation,
        extent: Extent,
        columns: Columns,
    ) -> Context3d<'a> {
        let variants = match crate::seismic::effective(situation) {
            None => vec![(0.0, 0.0)],
            Some((kh, 0.0)) => vec![(kh, 0.0)],
            Some((kh, kv)) => vec![(kh, kv), (kh, -kv)],
        };
        Context3d {
            section,
            cond: Conditions::new(model, section, situation),
            situation,
            extent,
            columns,
            variants,
        }
    }

    fn strength(&self, soil: usize, z: f64) -> (f64, f64, bool) {
        let f = &self.situation.factors;
        match self.section.soils[soil].strength {
            Strength::MohrCoulomb { c, phi } => (c / f.gamma_c, phi.tan() / f.gamma_phi, false),
            Strength::Undrained {
                cu,
                gradient,
                z_ref,
            } => (
                (cu + gradient * (z_ref - z).max(0.0)) / f.gamma_cu,
                0.0,
                true,
            ),

            _ => (0.0, 0.0, false),
        }
    }

    fn mass_x(&self, s: &Surface3d, y: f64) -> Result<(f64, f64), Invalid3d> {
        let sec = self.section;
        let g = &sec.ground;
        if g.len() < 2 {
            return Err(Invalid3d::NoMass);
        }
        let (xc, _) = s.axis();
        let half = match *s {
            Surface3d::Ellipsoid { ax, .. } => ax,
            Surface3d::Cylinder { r, .. } => r,
        };
        let lo = (xc - half).max(g[0].0);
        let hi = (xc + half).min(g[g.len() - 1].0);
        let scale = sec.scale();
        if hi - lo <= 1e-9 * scale {
            return Err(Invalid3d::NoMass);
        }
        let ztol = 1e-9 * scale;
        let diff = |x: f64| -> Option<f64> { Some(s.z(x, y)? - sec.ground_z(x)?) };
        let mut xs: Vec<f64> = (0..=512)
            .map(|i| lo + (hi - lo) * f64::from(i) / 512.0)
            .collect();
        xs.extend(g.iter().map(|p| p.0).filter(|x| *x > lo && *x < hi));
        crate::geom::sort_dedup(&mut xs, 1e-12 * scale);
        let d: Vec<Option<f64>> = xs.iter().map(|&x| diff(x)).collect();
        let inside = |k: usize| d[k].is_some_and(|v| v < -ztol);

        let cross = |mut a: f64, mut b: f64| -> f64 {
            for _ in 0..100 {
                let m = 0.5 * (a + b);
                if diff(m).is_some_and(|v| v < -ztol) {
                    b = m;
                } else {
                    a = m;
                }
            }
            0.5 * (a + b)
        };
        let mut best: Option<(f64, f64, f64)> = None;
        let mut k = 0;
        while k < xs.len() {
            if !inside(k) {
                k += 1;
                continue;
            }
            let start = k;
            while k < xs.len() && inside(k) {
                k += 1;
            }
            let end = k - 1;

            if start == 0 || end == xs.len() - 1 {
                continue;
            }
            let xa = cross(xs[start - 1], xs[start]);
            let xb = cross(xs[end + 1], xs[end]);
            let mut area = 0.0;
            for i in start..end {
                area -= 0.5 * (d[i].unwrap_or(0.0) + d[i + 1].unwrap_or(0.0)) * (xs[i + 1] - xs[i]);
            }
            if best.is_none_or(|b| area > b.2) {
                best = Some((xa, xb, area));
            }
        }
        best.map(|(a, b, _)| (a, b)).ok_or(Invalid3d::NoMass)
    }

    pub fn columns(&self, s: &Surface3d) -> Result<Columned, Invalid3d> {
        let sec = self.section;
        let scale = sec.scale();
        let (ylo, yhi) = (self.extent.lo(), self.extent.hi());
        let y_star = s.y_mid().clamp(ylo, yhi);
        let (xa, xb) = self.mass_x(s, y_star)?;
        let nx = self.columns.nx.max(1) as usize;
        let ny = self.columns.ny.max(1) as usize;
        let dx = (xb - xa) / nx as f64;

        let mut strips: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(nx);
        for i in 0..nx {
            let x = xa + (i as f64 + 0.5) * dx;
            let g = sec.ground_z(x).ok_or(Invalid3d::NoMass)?;
            if let Some((a, b)) = s.y_interval(x, g)? {
                let (a, b) = (a.max(ylo), b.min(yhi));
                if b > a {
                    strips.push((x, g, a, b));
                }
            }
        }
        if strips.is_empty() {
            return Err(Invalid3d::NoMass);
        }
        let y0 = strips.iter().map(|s| s.2).fold(f64::INFINITY, f64::min);
        let y1 = strips.iter().map(|s| s.3).fold(f64::NEG_INFINITY, f64::max);
        let dy = (y1 - y0) / ny as f64;
        let (xc, zc) = s.axis();
        let gg = self.situation.factors.gamma_gamma;
        let eps = 1e-9 * scale;
        let mut cols = Vec::with_capacity(strips.len() * ny);
        let mut moment = 0.0;
        for &(x, g, a, b) in &strips {
            for j in 0..ny {
                let ya = (y0 + j as f64 * dy).max(a);
                let yb = (y0 + (j + 1) as f64 * dy).min(b);
                if yb - ya <= 1e-12 * scale {
                    continue;
                }
                let y = 0.5 * (ya + yb);
                let w_y = yb - ya;
                let Some(zb) = s.z(x, y) else { continue };
                if zb >= g {
                    continue;
                }
                let (p, q) = s.gradient(x, y);
                let region = sec
                    .region_at(x, zb + eps)
                    .or_else(|| sec.region_at(x, zb - eps))
                    .ok_or(Invalid3d::BaseOutsideSoil)?;
                let soil_idx = sec.regions[region].soil;
                let (wq, mq) = self.cond.column_weight(sec, x, zb);
                let weight = gg * wq * dx * w_y;
                let z_g = if wq > 0.0 { mq / wq } else { 0.5 * (g + zb) };
                let (c, tan_phi, undrained) = self.strength(soil_idx, zb);
                let u = if undrained {
                    0.0
                } else {
                    self.cond.pore_pressure(sec, soil_idx, x, zb)
                };
                moment += weight * (x - xc);
                cols.push(Column {
                    x,
                    y,
                    dx,
                    dy: w_y,
                    z_top: g,
                    z_base: zb,
                    weight,
                    z_g,
                    p,
                    q,
                    area: dx * w_y * (1.0 + p * p + q * q).sqrt(),
                    u,
                    c,
                    tan_phi,
                    undrained,
                    soil: sec.soils[soil_idx].id,
                });
            }
        }
        let volume: f64 = cols
            .iter()
            .map(|c| (c.z_top - c.z_base) * c.dx * c.dy)
            .sum();
        if cols.is_empty() || volume <= 1e-9 * scale.powi(3) {
            return Err(Invalid3d::TooSmall);
        }
        let direction = if moment > 0.0 { -1.0 } else { 1.0 };
        let end_moment = match *s {
            Surface3d::Cylinder {
                y1: e1,
                y2: e2,
                ends: CylinderEnds::Planar { resisting: true },
                ..
            } => {
                let faces = [e1, e2].iter().filter(|&&y| y > ylo && y < yhi).count();
                if faces > 0 {
                    faces as f64 * self.end_face_moment(s, xa, xb, (xc, zc))?
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        Ok(Columned {
            surface: *s,
            columns: cols,
            direction,
            axis: (xc, zc),
            x_range: (xa, xb),
            y_range: (y0, y1),
            end_moment,
        })
    }

    fn end_face_moment(
        &self,
        s: &Surface3d,
        xa: f64,
        xb: f64,
        axis: (f64, f64),
    ) -> Result<f64, Invalid3d> {
        const GX: [f64; 2] = [-0.577_350_269_189_625_8, 0.577_350_269_189_625_8];
        const GZ: [(f64, f64); 4] = [
            (-0.861_136_311_594_052_6, 0.347_854_845_137_453_9),
            (-0.339_981_043_584_856_3, 0.652_145_154_862_546_1),
            (0.339_981_043_584_856_3, 0.652_145_154_862_546_1),
            (0.861_136_311_594_052_6, 0.347_854_845_137_453_9),
        ];
        let sec = self.section;
        let y = s.y_mid();
        let n = 4 * self.columns.nx.max(1) as usize;
        let mut xs: Vec<f64> = (0..=n)
            .map(|i| xa + (xb - xa) * i as f64 / n as f64)
            .collect();
        xs.extend(
            sec.ground
                .iter()
                .map(|p| p.0)
                .filter(|x| *x > xa && *x < xb),
        );
        crate::geom::sort_dedup(&mut xs, 1e-12 * sec.scale());
        let mut total = 0.0;
        for w in xs.windows(2) {
            let (h, m) = (0.5 * (w[1] - w[0]), 0.5 * (w[0] + w[1]));
            for gx in GX {
                let x = m + gx * h;
                let (Some(zb), Some(g)) = (s.z(x, y), sec.ground_z(x)) else {
                    continue;
                };
                let mut line = 0.0;
                for piece in sec.column(x) {
                    let lo = piece.z_lo.max(zb);
                    let hi = piece.z_hi.min(g);
                    if hi <= lo {
                        continue;
                    }
                    let soil = sec.regions[piece.region].soil;
                    let mut cuts = vec![lo, hi];
                    if let Strength::Undrained { z_ref, .. } = sec.soils[soil].strength {
                        if z_ref > lo && z_ref < hi {
                            cuts.insert(1, z_ref);
                        }
                    }
                    for c in cuts.windows(2) {
                        let (hz, mz) = (0.5 * (c[1] - c[0]), 0.5 * (c[0] + c[1]));
                        for (gz, wz) in GZ {
                            let z = mz + gz * hz;
                            let rho = ((x - axis.0).powi(2) + (z - axis.1).powi(2)).sqrt();
                            line += wz * hz * self.strength(soil, z).0 * rho;
                        }
                    }
                }
                total += h * line;
            }
        }
        if !total.is_finite() {
            return Err(Invalid3d::BaseOutsideSoil);
        }
        Ok(total)
    }
}

struct Statics3d {
    a: f64,
    f: f64,
    cos_g: f64,
    sin_ax: f64,
    m3: f64,
}

fn statics(col: &Columned) -> Vec<Statics3d> {
    let (xc, zc) = col.axis;
    let d = col.direction;
    col.columns
        .iter()
        .map(|c| {
            let m2 = (1.0 + c.p * c.p).sqrt();
            let (sin_ax, cos_ax) = (c.p / m2, 1.0 / m2);
            let m3 = (1.0 + c.p * c.p + c.q * c.q).sqrt();
            let (rx, rz) = (c.x - xc, c.z_base - zc);
            Statics3d {
                a: rx * sin_ax - rz * cos_ax,
                f: d * (rx + rz * c.p) / m3,
                cos_g: 1.0 / m3,
                sin_ax,
                m3,
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Solution3d {
    pub fs: f64,
    pub iterations: u32,
    pub normal: Vec<f64>,
    pub n_low_m: u32,
}

fn drive(col: &Columned, k: usize, kh: f64, kv: f64) -> f64 {
    let c = &col.columns[k];
    let (xc, zc) = col.axis;
    -col.direction * c.weight * (1.0 + kv) * (c.x - xc) + kh * c.weight * (zc - c.z_g)
}

fn resistance(c: &Column, n: f64) -> f64 {
    if c.undrained {
        c.c * c.area
    } else {
        c.c * c.area + (n - c.u * c.area) * c.tan_phi
    }
}

pub fn fellenius(col: &Columned, kh: f64, kv: f64) -> Result<Solution3d, Failure> {
    let st = statics(col);
    let d = col.direction;
    let mut num = col.end_moment;
    let mut den = 0.0;
    let mut normal = Vec::with_capacity(st.len());
    for (k, (c, q)) in col.columns.iter().zip(&st).enumerate() {
        let n = (c.weight * (1.0 + kv) + d * kh * c.weight * c.p) / q.m3;
        num += resistance(c, n) * q.a;
        den += drive(col, k, kh, kv) + n * q.f;
        normal.push(n);
    }
    if den.is_nan() || den <= 0.0 {
        return Err(Failure::NoDriving);
    }
    let fs = num / den;
    if !(fs.is_finite() && fs > 0.0) {
        return Err(Failure::NonPhysical);
    }
    Ok(Solution3d {
        fs,
        iterations: 0,
        normal,
        n_low_m: 0,
    })
}

pub fn bishop(col: &Columned, kh: f64, kv: f64) -> Result<Solution3d, Failure> {
    const TOL: f64 = 1e-9;
    const MAX_ITER: u32 = 200;
    let st = statics(col);
    let d = col.direction;
    let drives: Vec<f64> = (0..st.len()).map(|k| drive(col, k, kh, kv)).collect();
    let normals = |f: f64, out: &mut Vec<f64>| -> (f64, u32) {
        out.clear();
        let mut m_min = f64::INFINITY;
        let mut low = 0;
        for (c, q) in col.columns.iter().zip(&st) {
            let v = c.weight * (1.0 + kv);
            let n = if c.undrained {
                (v + d * q.sin_ax * c.c * c.area / f) / q.cos_g
            } else {
                let m = q.cos_g - d * q.sin_ax * c.tan_phi / f;
                if c.tan_phi > 0.0 {
                    m_min = m_min.min(m);
                    if m < crate::methods::bishop::M_ALPHA_MIN {
                        low += 1;
                    }
                }
                (v + d * q.sin_ax * (c.c * c.area - c.u * c.area * c.tan_phi) / f) / m
            };
            out.push(n);
        }
        (m_min, low)
    };
    let ratio = |normal: &[f64]| -> (f64, f64) {
        let mut num = col.end_moment;
        let mut den = 0.0;
        for ((c, q), (n, m)) in col.columns.iter().zip(&st).zip(normal.iter().zip(&drives)) {
            num += resistance(c, *n) * q.a;
            den += m + n * q.f;
        }
        (num, den)
    };
    let seed = fellenius(col, kh, kv).map(|s| s.fs).unwrap_or(1.0);
    let mut f = if seed.is_finite() && seed > 0.0 {
        seed
    } else {
        1.0
    };
    let mut normal = Vec::with_capacity(st.len());
    let mut iterations = 0;
    let mut converged = false;
    for it in 1..=MAX_ITER {
        iterations = it;
        normals(f, &mut normal);
        let (num, den) = ratio(&normal);
        if den.is_nan() || den <= 0.0 {
            return Err(Failure::NoDriving);
        }
        let next = num / den;
        if !(next.is_finite() && next > 0.0) {
            return Err(Failure::NonPhysical);
        }
        let done = (next - f).abs() <= TOL * next;
        f = next;
        if done {
            converged = true;
            break;
        }
    }
    if !converged {
        return Err(Failure::NotConverged);
    }
    let (m_min, low) = normals(f, &mut normal);
    if m_min <= 0.0 {
        return Err(Failure::Inadmissible);
    }
    Ok(Solution3d {
        fs: f,
        iterations,
        normal,
        n_low_m: low,
    })
}

pub fn solve(
    ctx: &Context3d,
    col: &Columned,
    method: Method,
) -> Result<(Solution3d, (f64, f64)), Failure> {
    let mut best: Option<(Solution3d, (f64, f64))> = None;
    for &(kh, kv) in &ctx.variants {
        let s = match method {
            Method::Fellenius => fellenius(col, kh, kv)?,
            Method::Bishop => bishop(col, kh, kv)?,

            _ => return Err(Failure::NonPhysical),
        };
        if best.as_ref().is_none_or(|b| s.fs < b.0.fs) {
            best = Some((s, (kh, kv)));
        }
    }
    best.ok_or(Failure::NonPhysical)
}

type Outcome = Option<Option<f64>>;

fn evaluate(ctx: &Context3d, s: &Surface3d, methods: &[Method]) -> Vec<Outcome> {
    match ctx.columns(s) {
        Err(_) => vec![None; methods.len()],
        Ok(col) => methods
            .iter()
            .map(|m| {
                Some(
                    solve(ctx, &col, *m)
                        .ok()
                        .map(|(sol, _)| sol.fs / ctx.situation.factors.gamma_r),
                )
            })
            .collect(),
    }
}

fn full(ctx: &Context3d, s: &Surface3d, method: Method) -> Option<Surface3dResult> {
    let col = ctx.columns(s).ok()?;
    let (sol, variant) = solve(ctx, &col, method).ok()?;
    let fs = sol.fs;
    let columns = col
        .columns
        .iter()
        .zip(&sol.normal)
        .map(|(c, n)| ColumnResult {
            x: c.x,
            y: c.y,
            dx: c.dx,
            dy: c.dy,
            z_top: c.z_top,
            z_base: c.z_base,
            weight: c.weight,
            base_area: c.area,
            alpha_x: c.p.atan(),
            alpha_y: c.q.atan(),
            u: c.u,
            c: c.c,
            phi: c.tan_phi.atan(),
            soil: c.soil,
            normal: *n,
            shear: resistance(c, *n) / fs,
        })
        .collect();
    Some(Surface3dResult {
        surface: *s,
        fs: fs / ctx.situation.factors.gamma_r,
        fs_raw: fs,
        iterations: sol.iterations,
        direction: col.direction,
        seismic: variant,
        x_range: col.x_range,
        y_range: col.y_range,
        weight: col.columns.iter().map(|c| c.weight).sum(),
        volume: col
            .columns
            .iter()
            .map(|c| (c.z_top - c.z_base) * c.dx * c.dy)
            .sum(),
        end_moment: col.end_moment,
        n_low_m: sol.n_low_m,
        columns,
    })
}

fn axis_values(a: (f64, f64, u32)) -> Vec<f64> {
    if a.2 <= 1 {
        return vec![a.0];
    }
    (0..a.2)
        .map(|i| a.0 + (a.1 - a.0) * f64::from(i) / f64::from(a.2 - 1))
        .collect()
}

fn step_of(a: (f64, f64, u32), default: f64) -> f64 {
    if a.2 <= 1 || a.1 == a.0 {
        default
    } else {
        (a.1 - a.0) / f64::from(a.2 - 1)
    }
}

fn better(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => x < y,
        (Some(_), None) => true,
        _ => false,
    }
}

struct MethodAcc {
    trials: Vec<Trial3d>,
    best: Option<(f64, Surface3d)>,
    n_valid: u32,
    n_failed: u32,
}

impl MethodAcc {
    fn record(&mut self, s: Surface3d, o: Outcome) {
        let fs = o.flatten();
        self.trials.push(Trial3d { surface: s, fs });
        if let Some(r) = o {
            self.n_valid += 1;
            match r {
                None => self.n_failed += 1,
                Some(f) => {
                    if self.best.is_none_or(|b| f < b.0) {
                        self.best = Some((f, s));
                    }
                }
            }
        }
    }
}

fn ellipsoid(yc: f64, v: [f64; 4]) -> Surface3d {
    Surface3d::Ellipsoid {
        xc: v[0],
        yc,
        zc: v[1],
        ax: v[2],
        ay: v[3] * v[2],
        az: v[2],
    }
}

fn run_search(
    ctx: &Context3d,
    search: &Search3d,
    methods: &[Method],
    threads: Option<usize>,
    hooks: &Hooks,
    progress: (f64, f64),
) -> Result<Vec<MethodAcc>, Error> {
    let cancelled = || hooks.cancel.is_some_and(|c| c.load(Ordering::Relaxed));
    let report = |frac: f64| {
        if let Some(p) = hooks.progress {
            p(progress.0 + progress.1 * frac.clamp(0.0, 1.0));
        }
    };
    let mut accs: Vec<MethodAcc> = methods
        .iter()
        .map(|_| MethodAcc {
            trials: Vec::new(),
            best: None,
            n_valid: 0,
            n_failed: 0,
        })
        .collect();
    match search {
        Search3d::Surface { surface } => {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            let out = evaluate(ctx, surface, methods);
            for (acc, o) in accs.iter_mut().zip(out) {
                acc.record(*surface, o);
            }
            report(1.0);
        }
        Search3d::EllipsoidGrid {
            x,
            z,
            r,
            ratio,
            yc,
            refine,
        } => {
            let mut cands = Vec::new();
            for zc in axis_values(*z) {
                for xc in axis_values(*x) {
                    for rr in axis_values(*r) {
                        for k in axis_values(*ratio) {
                            cands.push(ellipsoid(*yc, [xc, zc, rr, k]));
                        }
                    }
                }
            }
            let done = AtomicUsize::new(0);
            let total = cands.len().max(1) as f64;
            let span = if *refine { 0.7 } else { 1.0 };
            let work = |s: &Surface3d| -> Option<Vec<Outcome>> {
                if cancelled() {
                    return None;
                }
                let o = evaluate(ctx, s, methods);
                let k = done.fetch_add(1, Ordering::Relaxed) + 1;
                report(span * k as f64 / total);
                Some(o)
            };
            let out: Vec<Option<Vec<Outcome>>> = match threads {
                None => cands.iter().map(work).collect(),
                Some(n) => {
                    let pool = rayon::ThreadPoolBuilder::new()
                        .num_threads(n)
                        .build()
                        .map_err(|e| Error::Request(format!("thread pool: {e}")))?;
                    pool.install(|| cands.par_iter().map(work).collect())
                }
            };
            if cancelled() || out.iter().any(Option::is_none) {
                return Err(Error::Cancelled);
            }
            for (s, o) in cands.iter().zip(out.into_iter().flatten()) {
                for (acc, oo) in accs.iter_mut().zip(o) {
                    acc.record(*s, oo);
                }
            }
            if *refine {
                let scale = ctx.section.scale();
                for (mi, m) in methods.iter().enumerate() {
                    let Some((f0, Surface3d::Ellipsoid { xc, zc, ax, ay, .. })) = accs[mi].best
                    else {
                        continue;
                    };
                    let mut cur = [xc, zc, ax, ay / ax];
                    let mut cur_fs = Some(f0);
                    let mut steps = [
                        step_of(*x, 0.1 * ax),
                        step_of(*z, 0.1 * ax),
                        step_of(*r, 0.05 * ax),
                        step_of(*ratio, 0.25 * cur[3]),
                    ];
                    let mut evals = 0;
                    while evals < 400 {
                        if cancelled() {
                            return Err(Error::Cancelled);
                        }
                        if steps[..3].iter().all(|s| *s < 1e-4 * scale) && steps[3] < 1e-4 {
                            break;
                        }
                        let mut best_move: Option<([f64; 4], Option<f64>)> = None;
                        for axis in 0..4 {
                            for sign in [1.0, -1.0] {
                                let mut v = cur;
                                v[axis] += sign * steps[axis];
                                if v[2] <= 0.0 || v[3] <= 0.0 {
                                    continue;
                                }
                                let s = ellipsoid(*yc, v);
                                let o = evaluate(ctx, &s, std::slice::from_ref(m))[0];
                                evals += 1;
                                accs[mi].record(s, o);
                                let f = o.flatten();
                                if better(f, cur_fs)
                                    && best_move.as_ref().is_none_or(|b| better(f, b.1))
                                {
                                    best_move = Some((v, f));
                                }
                            }
                        }
                        match best_move {
                            Some((v, f)) => {
                                cur = v;
                                cur_fs = f;
                            }
                            None => steps.iter_mut().for_each(|s| *s *= 0.5),
                        }
                    }
                    report(0.7 + 0.3 * (mi + 1) as f64 / methods.len() as f64);
                }
            }
        }
    }
    Ok(accs)
}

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

fn grid_axis_ok(a: (f64, f64, u32)) -> bool {
    a.0.is_finite() && a.1.is_finite() && a.2 >= 1 && a.1 >= a.0
}

fn situation_rules(m: &Model, sit: &Situation, section: &Section) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let at = Some(sit.id);
    let e = vec![(EntityKind::Situation, sit.id)];
    if !sit.loads.is_empty() {
        out.push(diag(
            Level::Error,
            "three_d.loads_unsupported",
            format!("situation {}: loads are not supported in 3-D", sit.id),
            e.clone(),
            at,
        ));
    }
    for r in &m.reinforcements {
        if !sit.inactive_reinforcements.contains(&r.id()) {
            out.push(diag(
                Level::Error,
                "three_d.reinforcements_unsupported",
                format!(
                    "situation {}: reinforcement {} is active; reinforcements are not supported in 3-D",
                    sit.id,
                    r.id()
                ),
                vec![(EntityKind::Reinforcement, r.id()), (EntityKind::Situation, sit.id)],
                at,
            ));
        }
    }
    if sit.water.drawdown.is_some() {
        out.push(diag(
            Level::Error,
            "three_d.drawdown_unsupported",
            format!(
                "situation {}: rapid drawdown is not supported in 3-D",
                sit.id
            ),
            e.clone(),
            at,
        ));
    }
    if sit.newmark.is_some() {
        out.push(diag(
            Level::Warning,
            "three_d.newmark_ignored",
            format!(
                "situation {}: the Newmark analysis is not computed in 3-D",
                sit.id
            ),
            e.clone(),
            at,
        ));
    }

    if let Some(id) = sit.water.phreatic {
        if let Some(line) = m.water_line(id) {
            let mut xs: Vec<f64> = section.ground.iter().map(|p| p.0).collect();
            xs.extend(line.points.iter().map(|p| p.0));
            let tol = 1e-9 * section.scale();
            let ponded = xs.iter().any(|&x| {
                match (
                    crate::geom::head_at(&line.points, x),
                    section.ground_z_side(x, false),
                    section.ground_z_side(x, true),
                ) {
                    (Some(h), Some(a), Some(b)) => h > a.min(b) + tol,
                    _ => false,
                }
            });
            if ponded {
                out.push(diag(
                    Level::Error,
                    "three_d.ponded_water_unsupported",
                    format!(
                        "situation {}: the phreatic line rises above the ground (free water is not supported in 3-D)",
                        sit.id
                    ),
                    vec![(EntityKind::WaterLine, id), (EntityKind::Situation, sit.id)],
                    at,
                ));
            }
        }
    }
    out
}

pub fn validate_3d(p: &Slope3d) -> Vec<Diagnostic> {
    let ids: Vec<u32> = p.model.situations.iter().map(|s| s.id).collect();
    checks(p, &ids)
}

fn checks(p: &Slope3d, situations: &[u32]) -> Vec<Diagnostic> {
    let m = &p.model;
    let mut out = crate::validate::entities(m);
    let calc = &p.calculation;
    if calc.methods.is_empty() {
        out.push(diag(
            Level::Error,
            "three_d.no_method",
            "no method requested".into(),
            vec![],
            None,
        ));
    }
    for meth in &calc.methods {
        if !matches!(meth, Method::Fellenius | Method::Bishop) {
            out.push(diag(
                Level::Error,
                "three_d.method_unsupported",
                format!("{meth:?} is not available in 3-D (Fellenius and Bishop only)"),
                vec![],
                None,
            ));
        }
    }
    if calc.columns.nx < 4 || calc.columns.ny < 4 {
        out.push(diag(
            Level::Error,
            "three_d.columns_too_few",
            format!(
                "{} × {} columns: at least 4 along x and y",
                calc.columns.nx, calc.columns.ny
            ),
            vec![],
            None,
        ));
    }
    let ex = p.extent;
    let finite = |v: Option<f64>| v.is_none_or(f64::is_finite);
    if !finite(ex.y_min) || !finite(ex.y_max) || ex.lo() >= ex.hi() {
        out.push(diag(
            Level::Error,
            "three_d.extent_invalid",
            "lateral planes must be finite with y_min < y_max".into(),
            vec![],
            None,
        ));
    }
    let surface_ok = match &calc.search {
        Search3d::Surface { surface } => surface.finite(),
        Search3d::EllipsoidGrid {
            x, z, r, ratio, yc, ..
        } => {
            grid_axis_ok(*x)
                && grid_axis_ok(*z)
                && grid_axis_ok(*r)
                && grid_axis_ok(*ratio)
                && r.0 > 0.0
                && ratio.0 > 0.0
                && yc.is_finite()
        }
    };
    if !surface_ok {
        out.push(diag(
            Level::Error,
            "three_d.surface_invalid",
            "the 3-D surface or grid is not usable (non-finite value, non-positive size, y2 < y1, zero count or reversed range)".into(),
            vec![],
            None,
        ));
    }
    let used: Vec<u32> = m.regions.iter().map(|r| r.soil).collect();
    let mut frictional = false;
    for s in m.soils.iter().filter(|s| used.contains(&s.id)) {
        match s.strength {
            Strength::MohrCoulomb { phi, .. } => frictional |= phi > 0.0,
            Strength::Undrained { .. } => {}
            _ => out.push(diag(
                Level::Error,
                "three_d.strength_unsupported",
                format!(
                    "soil {}: nonlinear and anisotropic strengths are not supported in 3-D",
                    s.id
                ),
                vec![(EntityKind::Soil, s.id)],
                None,
            )),
        }
    }
    let resisting_ends = matches!(
        calc.search,
        Search3d::Surface {
            surface: Surface3d::Cylinder {
                ends: CylinderEnds::Planar { resisting: true },
                ..
            }
        }
    );
    if resisting_ends && frictional {
        out.push(diag(
            Level::Info,
            "three_d.end_friction_neglected",
            "resisting planar ends: the friction on the end faces is neglected (cohesion only)"
                .into(),
            vec![],
            None,
        ));
    }
    if m.tension_crack.is_some() {
        out.push(diag(
            Level::Error,
            "three_d.tension_crack_unsupported",
            "tension cracks are not supported in 3-D".into(),
            vec![],
            None,
        ));
    }
    let section = Section::new(m);
    for id in situations {
        if let Some(sit) = m.situation(*id) {
            out.extend(situation_rules(m, sit, &section));
        }
    }
    out
}

fn note(level: Level, code: &str, message: String, situation: u32) -> Diagnostic {
    diag(level, code, message, vec![], Some(situation))
}

pub fn analyze_3d(problem: &Slope3d, request: &Request, hooks: &Hooks) -> Result<Report3d, Error> {
    if request.calculation.is_some() {
        return Err(Error::Request(
            "the 3-D analysis takes its calculation from the problem: leave `calculation` unset"
                .into(),
        ));
    }
    if request.threads == Some(0) {
        return Err(Error::Request("threads must be at least 1".into()));
    }
    let model = &problem.model;
    let ids: Vec<u32> = match &request.situations {
        Some(v) => v.clone(),
        None => model.situations.iter().map(|s| s.id).collect(),
    };
    for id in &ids {
        if model.situation(*id).is_none() {
            return Err(Error::Request(format!("unknown situation {id}")));
        }
    }
    let mut diags = checks(problem, &ids);
    let errors: Vec<Diagnostic> = diags
        .iter()
        .filter(|d| d.level == Level::Error)
        .cloned()
        .collect();
    if !errors.is_empty() {
        return Err(Error::Invalid(errors));
    }
    let section = Section::new(model);
    let calc = &problem.calculation;
    let n = ids.len().max(1) as f64;
    let mut situations = Vec::with_capacity(ids.len());
    for (i, id) in ids.iter().enumerate() {
        let sit = model.situation(*id).expect("checked");
        let ctx = Context3d::new(model, &section, sit, problem.extent, calc.columns);
        let accs = run_search(
            &ctx,
            &calc.search,
            &calc.methods,
            request.threads,
            hooks,
            (i as f64 / n, 1.0 / n),
        )?;
        let mut methods = Vec::with_capacity(accs.len());
        for (m, acc) in calc.methods.iter().zip(accs) {
            let critical = acc.best.and_then(|(_, s)| full(&ctx, &s, *m));
            if acc.n_valid == 0 {
                diags.push(note(
                    Level::Warning,
                    "analysis.no_valid_surface",
                    format!("{m:?}: no 3-D surface tried cuts the ground into a valid mass"),
                    sit.id,
                ));
            } else if critical.is_none() {
                diags.push(note(
                    Level::Warning,
                    "analysis.no_admissible_surface",
                    format!("{m:?}: the method failed on every valid 3-D surface"),
                    sit.id,
                ));
            }
            if acc.n_failed > 0 {
                diags.push(note(
                    Level::Info,
                    "analysis.failed_surfaces",
                    format!(
                        "{m:?}: {} of {} valid 3-D surfaces not admissible or not converged",
                        acc.n_failed, acc.n_valid
                    ),
                    sit.id,
                ));
            }
            if let Some(c) = &critical {
                if c.n_low_m > 0 {
                    diags.push(note(
                        Level::Info,
                        "three_d.low_m_alpha",
                        format!(
                            "{m:?}: {} of {} columns of the critical surface have 0 < m_α < 0.2",
                            c.n_low_m,
                            c.columns.len()
                        ),
                        sit.id,
                    ));
                }
            }
            methods.push(Method3dResult {
                method: *m,
                fs: critical.as_ref().map(|c| c.fs),
                required: sit.factors.required,
                critical,
                trials: acc.trials,
                n_valid: acc.n_valid,
                n_failed: acc.n_failed,
            });
        }
        situations.push(Situation3dResult {
            situation: sit.id,
            name: sit.name.clone(),
            methods,
        });
    }
    let mut provenance = crate::provenance();
    provenance.references = REFERENCES_3D.iter().map(|s| (*s).to_string()).collect();
    Ok(Report3d {
        situations,
        diagnostics: diags,
        provenance,
    })
}
