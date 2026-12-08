use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::model::*;
use crate::results::*;
use crate::search::{self, Evaluator, Rng};
use crate::section::Section;
use crate::slicing::Surface;
use crate::{Hooks, Request};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probabilistic {
    pub situation: u32,

    pub variables: Vec<RandomVariable>,

    #[serde(default)]
    pub correlations: Vec<Correlation>,

    pub method: ProbabilisticMethod,

    #[serde(default = "default_bins")]
    pub bins: u32,
}

fn default_bins() -> u32 {
    20
}
fn default_seed() -> u64 {
    1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RandomVariable {
    pub target: RandomTarget,
    #[serde(default)]
    pub distribution: Distribution,
    pub mean: f64,
    pub std_dev: f64,

    #[serde(default)]
    pub min: Option<f64>,

    #[serde(default)]
    pub max: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RandomTarget {
    Cohesion { soil: u32 },

    FrictionAngle { soil: u32 },

    TanFriction { soil: u32 },

    UnitWeight { soil: u32 },

    SaturatedUnitWeight { soil: u32 },

    UndrainedStrength { soil: u32 },

    PoreRatio { soil: u32 },

    WaterLevel { line: u32 },

    LoadFactor { load: u32 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    #[default]
    Normal,
    Lognormal,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Correlation {
    pub first: u32,
    pub second: u32,
    pub rho: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProbabilisticMethod {
    MonteCarlo {
        samples: u32,
        #[serde(default = "default_seed")]
        seed: u64,
        #[serde(default)]
        research: bool,
    },

    Fosm,

    PointEstimate,
}

pub const MAX_DRAWS: u32 = 1000;

pub const MAX_PEM_VARIABLES: usize = 10;

const Z95: f64 = 1.959_963_984_540_054;

pub fn erfc(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x < 0.0 {
        return 2.0 - erfc(-x);
    }
    let pref = (-x * x).exp() / std::f64::consts::PI.sqrt();
    if x < 2.5 {
        let (mut term, mut sum) = (x, x);
        let mut n = 0.0;
        while term > 1e-17 * sum {
            n += 1.0;
            term *= 2.0 * x * x / (2.0 * n + 1.0);
            sum += term;
        }
        return 1.0 - 2.0 * pref * sum;
    }

    let tiny = 1e-300;
    let (mut f, mut c, mut d) = (x, x, 0.0);
    for j in 1..2000 {
        let a = j as f64 / 2.0;
        d = x + a * d;
        if d.abs() < tiny {
            d = tiny;
        }
        d = 1.0 / d;
        c = x + a / c;
        if c.abs() < tiny {
            c = tiny;
        }
        let delta = c * d;
        f *= delta;
        if (delta - 1.0).abs() < 1e-16 {
            break;
        }
    }
    pref / f
}

pub fn normal_cdf(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

pub fn normal_quantile(p: f64) -> f64 {
    if p <= 0.0 {
        return f64::NEG_INFINITY;
    }
    if p >= 1.0 {
        return f64::INFINITY;
    }
    const A: [f64; 6] = [
        -3.969_683_028_665_376e1,
        2.209_460_984_245_205e2,
        -2.759_285_104_469_687e2,
        1.383_577_518_672_69e2,
        -3.066_479_806_614_716e1,
        2.506_628_277_459_239,
    ];
    const B: [f64; 5] = [
        -5.447_609_879_822_406e1,
        1.615_858_368_580_409e2,
        -1.556_989_798_598_866e2,
        6.680_131_188_771_972e1,
        -1.328_068_155_288_572e1,
    ];
    const C: [f64; 6] = [
        -7.784_894_002_430_293e-3,
        -3.223_964_580_411_365e-1,
        -2.400_758_277_161_838,
        -2.549_732_539_343_734,
        4.374_664_141_464_968,
        2.938_163_982_698_783,
    ];
    const D: [f64; 4] = [
        7.784_695_709_041_462e-3,
        3.224_671_290_700_398e-1,
        2.445_134_137_142_996,
        3.754_408_661_907_416,
    ];
    let plow = 0.02425;
    let mut x = if p < plow {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= 1.0 - plow {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    };
    for _ in 0..2 {
        let e = if x > 0.0 {
            (1.0 - p) - normal_cdf(-x)
        } else {
            normal_cdf(x) - p
        };
        let u = e * (2.0 * std::f64::consts::PI).sqrt() * (x * x / 2.0).exp();
        x -= u / (1.0 + x * u / 2.0);
    }
    x
}

impl RandomVariable {
    fn lognormal(&self) -> (f64, f64) {
        let v = self.std_dev / self.mean;
        let zeta2 = (1.0 + v * v).ln();
        (zeta2.sqrt(), self.mean.ln() - zeta2 / 2.0)
    }

    pub fn value(&self, y: f64) -> f64 {
        match self.distribution {
            Distribution::Normal => self.mean + self.std_dev * y,
            Distribution::Lognormal => {
                let (zeta, lambda) = self.lognormal();
                (lambda + zeta * y).exp()
            }
        }
    }

    pub fn in_bounds(&self, x: f64) -> bool {
        self.min.is_none_or(|a| x >= a) && self.max.is_none_or(|b| x <= b)
    }
}

impl RandomTarget {
    pub fn in_domain(&self, x: f64) -> bool {
        if !x.is_finite() {
            return false;
        }
        match self {
            RandomTarget::Cohesion { .. }
            | RandomTarget::TanFriction { .. }
            | RandomTarget::UndrainedStrength { .. }
            | RandomTarget::LoadFactor { .. } => x >= 0.0,
            RandomTarget::FrictionAngle { .. } => (0.0..std::f64::consts::FRAC_PI_2).contains(&x),
            RandomTarget::UnitWeight { .. } | RandomTarget::SaturatedUnitWeight { .. } => x > 0.0,
            RandomTarget::PoreRatio { .. } => (0.0..1.0).contains(&x),
            RandomTarget::WaterLevel { .. } => true,
        }
    }
}

pub fn apply(model: &Model, situation: u32, vars: &[RandomVariable], x: &[f64]) -> Model {
    let mut m = model.clone();
    m.phasing = None;
    m.probabilistic = None;
    for (v, &x) in vars.iter().zip(x) {
        let soil =
            |m: &mut Model, id: u32| -> Option<usize> { m.soils.iter().position(|s| s.id == id) };
        match v.target {
            RandomTarget::Cohesion { soil: id } => {
                if let Some(k) = soil(&mut m, id) {
                    if let Strength::MohrCoulomb { c, .. } = &mut m.soils[k].strength {
                        *c = x;
                    }
                }
            }
            RandomTarget::FrictionAngle { soil: id } | RandomTarget::TanFriction { soil: id } => {
                let phi_new = if matches!(v.target, RandomTarget::TanFriction { .. }) {
                    x.atan()
                } else {
                    x
                };
                if let Some(k) = soil(&mut m, id) {
                    if let Strength::MohrCoulomb { phi, .. } = &mut m.soils[k].strength {
                        *phi = phi_new;
                    }
                }
            }
            RandomTarget::UnitWeight { soil: id } => {
                if let Some(k) = soil(&mut m, id) {
                    m.soils[k].gamma = x;
                }
            }
            RandomTarget::SaturatedUnitWeight { soil: id } => {
                if let Some(k) = soil(&mut m, id) {
                    m.soils[k].gamma_sat = Some(x);
                }
            }
            RandomTarget::UndrainedStrength { soil: id } => {
                if let Some(k) = soil(&mut m, id) {
                    if let Strength::Undrained { cu, .. } = &mut m.soils[k].strength {
                        *cu = x;
                    }
                }
            }
            RandomTarget::PoreRatio { soil: id } => {
                if let Some(s) = m.situations.iter_mut().find(|s| s.id == situation) {
                    for o in s.water.soils.iter_mut().filter(|o| o.soil == id) {
                        if let PoreCondition::Ru { ru } = &mut o.condition {
                            *ru = x;
                        }
                    }
                }
            }
            RandomTarget::WaterLevel { line } => {
                if let Some(w) = m.water_lines.iter_mut().find(|w| w.id == line) {
                    for p in &mut w.points {
                        p.1 += x;
                    }
                }
            }
            RandomTarget::LoadFactor { load } => {
                if let Some(s) = m.situations.iter_mut().find(|s| s.id == situation) {
                    if let Some(l) = s.loads.get_mut((load as usize).wrapping_sub(1)) {
                        match l {
                            Load::Strip { q1, q2, .. } => {
                                *q1 *= x;
                                *q2 *= x;
                            }
                            Load::Line { fx, fz, .. } => {
                                *fx *= x;
                                *fz *= x;
                            }
                        }
                    }
                }
            }
        }
    }
    m
}

pub fn correlation_matrix(p: &Probabilistic) -> Vec<f64> {
    let n = p.variables.len();
    let mut r = vec![0.0; n * n];
    for i in 0..n {
        r[i * n + i] = 1.0;
    }
    for c in &p.correlations {
        let (i, j) = (c.first as usize, c.second as usize);
        if (1..=n).contains(&i) && (1..=n).contains(&j) && i != j {
            r[(i - 1) * n + (j - 1)] = c.rho;
            r[(j - 1) * n + (i - 1)] = c.rho;
        }
    }
    r
}

pub fn normal_correlation_matrix(p: &Probabilistic) -> Vec<f64> {
    let n = p.variables.len();
    let mut r = correlation_matrix(p);
    for i in 0..n {
        for j in 0..n {
            if i == j || r[i * n + j] == 0.0 {
                continue;
            }
            let (a, b) = (&p.variables[i], &p.variables[j]);
            let rho = r[i * n + j];
            let zeta = |v: &RandomVariable| v.lognormal().0;
            let vv = |v: &RandomVariable| v.std_dev / v.mean;
            r[i * n + j] = match (a.distribution, b.distribution) {
                (Distribution::Normal, Distribution::Normal) => rho,
                (Distribution::Normal, Distribution::Lognormal) => {
                    if zeta(b) > 0.0 {
                        rho * vv(b) / zeta(b)
                    } else {
                        0.0
                    }
                }
                (Distribution::Lognormal, Distribution::Normal) => {
                    if zeta(a) > 0.0 {
                        rho * vv(a) / zeta(a)
                    } else {
                        0.0
                    }
                }
                (Distribution::Lognormal, Distribution::Lognormal) => {
                    if zeta(a) > 0.0 && zeta(b) > 0.0 {
                        (1.0 + rho * vv(a) * vv(b)).ln() / (zeta(a) * zeta(b))
                    } else {
                        0.0
                    }
                }
            };
        }
    }
    r
}

pub fn cholesky(a: &[f64], n: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i * n + j];
            for k in 0..j {
                s -= l[i * n + k] * l[j * n + k];
            }
            if i == j {
                if s <= 1e-12 {
                    return None;
                }
                l[i * n + i] = s.sqrt();
            } else {
                l[i * n + j] = s / l[j * n + j];
            }
        }
    }
    Some(l)
}

pub fn reliability_indices(mean: f64, std_dev: f64) -> (Option<f64>, Option<f64>) {
    if !(std_dev > 0.0 && mean.is_finite()) {
        return (None, None);
    }
    let beta = (mean - 1.0) / std_dev;
    let beta_ln = if mean > 0.0 {
        let v = std_dev / mean;
        let z2 = (1.0 + v * v).ln();
        Some((mean / (1.0 + v * v).sqrt()).ln() / z2.sqrt())
    } else {
        None
    };
    (Some(beta), beta_ln)
}

pub fn wilson_interval(k: u32, n: u32) -> (f64, f64) {
    let n = n as f64;
    let p = k as f64 / n;
    let z2 = Z95 * Z95;
    let den = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / den;
    let half = Z95 / den * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt();
    ((centre - half).max(0.0), (centre + half).min(1.0))
}

fn empty_result(
    method: Method,
    surface: Option<SurfaceGeometry>,
    fs: Option<f64>,
) -> ReliabilityResult {
    ReliabilityResult {
        method,
        surface,
        fs_mean_values: fs,
        mean: None,
        std_dev: None,
        beta_normal: None,
        beta_lognormal: None,
        pf_normal: None,
        pf_lognormal: None,
        pf: None,
        pf_interval: None,
        n_evaluations: 0,
        n_valid: 0,
        n_failed: 0,
        n_below_one: 0,
        histogram: None,
        values: Vec::new(),
        variance_shares: Vec::new(),
    }
}

fn set_moments(r: &mut ReliabilityResult, mean: f64, std_dev: f64) {
    r.mean = Some(mean);
    r.std_dev = Some(std_dev);
    let (b, bl) = reliability_indices(mean, std_dev);
    r.beta_normal = b;
    r.beta_lognormal = bl;
    r.pf_normal = b.map(|b| normal_cdf(-b));
    r.pf_lognormal = bl.map(|b| normal_cdf(-b));
}

fn monte_carlo_stats(r: &mut ReliabilityResult, values: Vec<Option<f64>>, bins: u32) {
    let ok: Vec<f64> = values.iter().flatten().copied().collect();
    r.n_evaluations = values.len() as u32;
    r.n_valid = ok.len() as u32;
    r.n_failed = r.n_evaluations - r.n_valid;
    r.values = values;
    if ok.is_empty() {
        return;
    }
    let n = ok.len() as f64;
    let mean = ok.iter().sum::<f64>() / n;
    let var = if ok.len() > 1 {
        ok.iter().map(|f| (f - mean) * (f - mean)).sum::<f64>() / (n - 1.0)
    } else {
        0.0
    };
    set_moments(r, mean, var.sqrt());
    let below = ok.iter().filter(|f| **f < 1.0).count() as u32;
    r.n_below_one = below;
    r.pf = Some(below as f64 / n);
    r.pf_interval = Some(wilson_interval(below, r.n_valid));
    let lo = ok.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = ok.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let nb = bins.max(1) as usize;
    let mut counts = vec![0u32; nb];
    for f in &ok {
        let k = if hi > lo {
            (((f - lo) / (hi - lo)) * nb as f64).floor() as usize
        } else {
            0
        };
        counts[k.min(nb - 1)] += 1;
    }
    r.histogram = Some(Histogram {
        lower: lo,
        upper: hi,
        counts,
    });
}

fn surface_of(g: &SurfaceGeometry) -> Surface {
    match g {
        SurfaceGeometry::Circle { xc, zc, r } => Surface::Circle {
            xc: *xc,
            zc: *zc,
            r: *r,
        },
        SurfaceGeometry::Polyline { points } => Surface::Polyline(points.clone()),
    }
}

fn note(level: Level, code: &str, message: String, situation: u32) -> Diagnostic {
    Diagnostic {
        level,
        code: code.into(),
        message,
        entities: Vec::new(),
        situation: Some(situation),
    }
}

fn evaluate_point(
    model: &Model,
    p: &Probabilistic,
    calc: &Calculation,
    surfaces: &[Option<Surface>],
    research: bool,
    x: &[f64],
) -> Result<Vec<Option<f64>>, Error> {
    let m = apply(model, p.situation, &p.variables, x);
    let section = Section::new(&m);
    let sit = m
        .situation(p.situation)
        .ok_or_else(|| Error::Request(format!("unknown situation {}", p.situation)))?;
    let mut ev = Evaluator::new(&m, &section, sit, calc.slices.count);
    ev.function = calc.slices.function;
    if research {
        let silent = Hooks::default();
        let progress = search::Progress {
            hooks: &silent,
            start: 0.0,
            span: 1.0,
        };
        let (res, _) = search::run(&ev, &calc.search, &calc.methods, None, &progress)?;
        return Ok(res.iter().map(|r| r.fs).collect());
    }
    Ok(calc
        .methods
        .iter()
        .zip(surfaces)
        .map(|(meth, s)| {
            s.as_ref()
                .and_then(|s| ev.evaluate(s, &[*meth]).pop().flatten().flatten())
        })
        .collect())
}

pub fn draw_sample(
    p: &Probabilistic,
    cholesky_factor: &[f64],
    seed: u64,
    k: u64,
) -> (Option<Vec<f64>>, u32, u32) {
    let n = p.variables.len();
    let mut rng = Rng::new(seed, k);
    let (mut rb, mut rd) = (0u32, 0u32);
    while rb + rd < MAX_DRAWS {
        let z: Vec<f64> = (0..n)
            .map(|_| {
                let u = ((rng.next_u64() >> 11) as f64 + 0.5) * (1.0 / (1u64 << 53) as f64);
                normal_quantile(u)
            })
            .collect();
        let x: Vec<f64> = (0..n)
            .map(|i| {
                let y: f64 = (0..=i).map(|j| cholesky_factor[i * n + j] * z[j]).sum();
                p.variables[i].value(y)
            })
            .collect();
        if p.variables.iter().zip(&x).any(|(v, x)| !v.in_bounds(*x)) {
            rb += 1;
            continue;
        }
        if p.variables
            .iter()
            .zip(&x)
            .any(|(v, x)| !v.target.in_domain(*x))
        {
            rd += 1;
            continue;
        }
        return (Some(x), rb, rd);
    }
    (None, rb, rd)
}

pub fn analyze_probabilistic(
    model: &Model,
    request: &Request,
    hooks: &Hooks,
) -> Result<ProbabilisticReport, Error> {
    let p = model
        .probabilistic
        .as_ref()
        .ok_or_else(|| Error::Request("the model has no probabilistic settings".into()))?;
    if request.situations.is_some() {
        return Err(Error::Request(
            "a probabilistic analysis analyses the situation of its settings: leave `situations` unset"
                .into(),
        ));
    }
    if request.threads == Some(0) {
        return Err(Error::Request("threads must be at least 1".into()));
    }
    let calc = request
        .calculation
        .clone()
        .unwrap_or_else(|| model.calculation.clone());
    let mut diags = crate::validate::probabilistic(model, p);
    diags.extend(crate::validate::calculation(&calc));
    let errors: Vec<Diagnostic> = diags
        .iter()
        .filter(|d| d.level == Level::Error)
        .cloned()
        .collect();
    if !errors.is_empty() {
        return Err(Error::Invalid(errors));
    }
    let sid = p.situation;
    let means: Vec<f64> = p.variables.iter().map(|v| v.mean).collect();
    let mean_model = apply(model, sid, &p.variables, &means);
    let research = matches!(
        p.method,
        ProbabilisticMethod::MonteCarlo { research: true, .. }
    );

    let det_share = 0.1;
    let map = |f: f64| {
        if let Some(pr) = hooks.progress {
            pr(det_share * f);
        }
    };
    let sub = Hooks {
        cancel: hooks.cancel,
        progress: Some(&map),
    };
    let det = crate::analyze(
        &mean_model,
        &Request {
            situations: Some(vec![sid]),
            calculation: Some(calc.clone()),
            threads: request.threads,
        },
        &sub,
    )?;
    diags.extend(det.diagnostics.iter().cloned());
    let deterministic = det
        .situations
        .into_iter()
        .next()
        .ok_or_else(|| Error::Request(format!("situation {sid} was not analysed")))?;
    let geoms: Vec<Option<SurfaceGeometry>> = deterministic
        .methods
        .iter()
        .map(|r| r.critical.as_ref().map(|c| c.surface.clone()))
        .collect();
    let surfaces: Vec<Option<Surface>> = geoms.iter().map(|g| g.as_ref().map(surface_of)).collect();
    let mut results: Vec<ReliabilityResult> = calc
        .methods
        .iter()
        .zip(&deterministic.methods)
        .zip(&geoms)
        .map(|((m, d), g)| empty_result(*m, if research { None } else { g.clone() }, d.fs))
        .collect();
    if !research {
        for r in &results {
            if r.surface.is_none() {
                diags.push(note(
                    Level::Warning,
                    "probabilistic.no_critical_surface",
                    format!(
                        "{:?}: no critical surface at the mean values: no reliability result",
                        r.method
                    ),
                    sid,
                ));
            }
        }
    }

    let n = p.variables.len();
    let points: Vec<Vec<f64>>;
    let (mut n_rb, mut n_rd) = (0u32, 0u32);
    let approach;
    match p.method {
        ProbabilisticMethod::MonteCarlo { samples, seed, .. } => {
            approach = ReliabilityApproach::MonteCarlo;
            let l = cholesky(&normal_correlation_matrix(p), n)
                .ok_or_else(|| Error::Request("correlation matrix not positive definite".into()))?;
            let mut pts = Vec::with_capacity(samples as usize);
            for k in 0..samples as u64 {
                let (x, rb, rd) = draw_sample(p, &l, seed, k);
                n_rb += rb;
                n_rd += rd;
                pts.push(x.ok_or_else(|| {
                    Error::Request(format!(
                        "sample {k}: no draw inside the bounds and the domain in {MAX_DRAWS} attempts"
                    ))
                })?);
            }
            points = pts;
        }
        ProbabilisticMethod::Fosm => {
            approach = ReliabilityApproach::Fosm;
            let mut pts = vec![means.clone()];
            for i in 0..n {
                for s in [-1.0, 1.0] {
                    let mut x = means.clone();
                    x[i] += s * p.variables[i].std_dev;
                    pts.push(x);
                }
            }
            points = pts;
        }
        ProbabilisticMethod::PointEstimate => {
            approach = ReliabilityApproach::PointEstimate;
            points = (0..1usize << n)
                .map(|s| {
                    (0..n)
                        .map(|i| {
                            let sign = if s >> (n - 1 - i) & 1 == 1 { 1.0 } else { -1.0 };
                            means[i] + sign * p.variables[i].std_dev
                        })
                        .collect()
                })
                .collect();
        }
    }

    let done = AtomicUsize::new(0);
    let total = points.len().max(1);
    let cancelled = || hooks.cancel.is_some_and(|c| c.load(Ordering::Relaxed));
    let work = |x: &Vec<f64>| -> Option<Result<Vec<Option<f64>>, Error>> {
        if cancelled() {
            return None;
        }
        let r = evaluate_point(model, p, &calc, &surfaces, research, x);
        let k = done.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(pr) = hooks.progress {
            pr(det_share + (1.0 - det_share) * k as f64 / total as f64);
        }
        Some(r)
    };
    let out: Vec<Option<Result<Vec<Option<f64>>, Error>>> = match request.threads {
        None => points.iter().map(work).collect(),
        Some(t) => {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(t)
                .build()
                .map_err(|e| Error::Request(format!("thread pool: {e}")))?;
            pool.install(|| points.par_iter().map(work).collect())
        }
    };
    if cancelled() || out.iter().any(Option::is_none) {
        return Err(Error::Cancelled);
    }
    let mut evals: Vec<Vec<Option<f64>>> = Vec::with_capacity(out.len());
    for r in out.into_iter().flatten() {
        evals.push(r?);
    }

    let rho = correlation_matrix(p);
    for (k, r) in results.iter_mut().enumerate() {
        if !research && r.surface.is_none() {
            continue;
        }
        let values: Vec<Option<f64>> = evals.iter().map(|e| e[k]).collect();
        match p.method {
            ProbabilisticMethod::MonteCarlo { .. } => {
                monte_carlo_stats(r, values, p.bins);
                if r.n_failed > 0 {
                    diags.push(note(
                        Level::Warning,
                        "probabilistic.failed_samples",
                        format!(
                            "{:?}: {} of {} samples without a factor of safety (invalid surface or method failure), left out of the statistics",
                            r.method, r.n_failed, r.n_evaluations
                        ),
                        sid,
                    ));
                }
            }
            ProbabilisticMethod::Fosm | ProbabilisticMethod::PointEstimate => {
                r.n_evaluations = values.len() as u32;
                r.n_valid = values.iter().flatten().count() as u32;
                r.n_failed = r.n_evaluations - r.n_valid;
                if r.n_failed > 0 {
                    diags.push(note(
                        Level::Warning,
                        "probabilistic.point_failed",
                        format!(
                            "{:?}: the method fails at {} of {} points: no reliability result",
                            r.method, r.n_failed, r.n_evaluations
                        ),
                        sid,
                    ));
                    r.values = values;
                    continue;
                }
                let f: Vec<f64> = values.iter().flatten().copied().collect();
                if matches!(p.method, ProbabilisticMethod::Fosm) {
                    let d: Vec<f64> = (0..n)
                        .map(|i| (f[2 + 2 * i] - f[1 + 2 * i]) / 2.0)
                        .collect();
                    let mut var = 0.0;
                    for i in 0..n {
                        for j in 0..n {
                            var += rho[i * n + j] * d[i] * d[j];
                        }
                    }
                    let ss: f64 = d.iter().map(|x| x * x).sum();
                    r.variance_shares = d
                        .iter()
                        .map(|x| if ss > 0.0 { x * x / ss } else { 0.0 })
                        .collect();
                    set_moments(r, f[0], var.max(0.0).sqrt());
                } else {
                    let scale = 1.0 / (1usize << n) as f64;
                    let (mut m1, mut m2) = (0.0, 0.0);
                    for (s, fs) in f.iter().enumerate() {
                        let sign = |i: usize| if s >> (n - 1 - i) & 1 == 1 { 1.0 } else { -1.0 };
                        let mut w = 1.0;
                        for i in 0..n {
                            for j in i + 1..n {
                                w += sign(i) * sign(j) * rho[i * n + j];
                            }
                        }
                        w *= scale;
                        m1 += w * fs;
                        m2 += w * fs * fs;
                    }
                    set_moments(r, m1, (m2 - m1 * m1).max(0.0).sqrt());
                }
                r.n_below_one = f.iter().filter(|x| **x < 1.0).count() as u32;
                r.values = values;
            }
        }
    }
    if n_rd > 0 {
        diags.push(note(
            Level::Warning,
            "probabilistic.domain_rejections",
            format!(
                "{n_rd} draws outside the physical domain rejected and drawn again (the distributions are truncated at the domain)"
            ),
            sid,
        ));
    }
    if n_rb > 0 {
        diags.push(note(
            Level::Info,
            "probabilistic.bounds_rejections",
            format!("{n_rb} draws outside the truncation bounds rejected and drawn again"),
            sid,
        ));
    }
    Ok(ProbabilisticReport {
        situation: sid,
        approach,
        deterministic,
        methods: results,
        n_rejected_bounds: n_rb,
        n_rejected_domain: n_rd,
        diagnostics: diags,
        provenance: crate::provenance(),
    })
}
