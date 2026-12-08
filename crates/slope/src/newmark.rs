use crate::error::Error;
use crate::methods;
use crate::model::{Calculation, GroundMotion, Model, Newmark, Search, Situation};
use crate::results::{Level, NewmarkResult, SlidingHistory, SurfaceGeometry};
use crate::search::{self, Evaluator, Notes, Progress};
use crate::section::Section;
use crate::seismic::G;
use crate::slicing::Surface;
use crate::Hooks;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RatioFormula {
    pub constant: f64,
    pub a: f64,
    pub b: f64,
    pub c_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AriasFormula {
    pub c_ia: f64,
    pub c_k: f64,
    pub constant: f64,
}

pub const AMBRASEYS_MENU_1988: RatioFormula = RatioFormula {
    constant: 0.90,
    a: 2.53,
    b: -1.09,
    c_m: 0.0,
};

pub const JIBSON_2007_EQ6: RatioFormula = RatioFormula {
    constant: 0.215,
    a: 2.341,
    b: -1.438,
    c_m: 0.0,
};

pub const JIBSON_2007_EQ7: RatioFormula = RatioFormula {
    constant: -2.710,
    a: 2.335,
    b: -1.478,
    c_m: 0.424,
};

pub const JIBSON_2007_EQ9: AriasFormula = AriasFormula {
    c_ia: 2.401,
    c_k: -3.481,
    constant: -3.230,
};

pub const JIBSON_2007_EQ10: AriasFormula = AriasFormula {
    c_ia: 0.561,
    c_k: -3.833,
    constant: -1.474,
};

pub const JIBSON_AC_RANGE: (f64, f64) = (0.05, 0.40);

pub const JIBSON_M_RANGE: (f64, f64) = (5.3, 7.6);

impl RatioFormula {
    pub fn displacement(&self, ratio: f64, m: f64) -> f64 {
        if ratio >= 1.0 {
            return 0.0;
        }
        let log = self.constant
            + ((1.0 - ratio).powf(self.a) * ratio.powf(self.b)).log10()
            + self.c_m * m;
        10f64.powf(log) / 100.0
    }
}

impl AriasFormula {
    pub fn displacement(&self, ia: f64, k: f64) -> f64 {
        10f64.powf(self.c_ia * ia.log10() + self.c_k * k.log10() + self.constant) / 100.0
    }
}

pub fn empirical(motion: &GroundMotion, ky: f64) -> Option<(f64, Option<f64>, Vec<String>)> {
    let mut warn = Vec::new();
    let in_ac = |w: &mut Vec<String>| {
        if ky < JIBSON_AC_RANGE.0 || ky > JIBSON_AC_RANGE.1 {
            w.push(format!(
                "k_y = {ky:.4} outside the critical accelerations 0.05 g to 0.40 g of Jibson's (2007) data"
            ));
        }
    };
    let out = match *motion {
        GroundMotion::Accelerogram { .. } => return None,
        GroundMotion::AmbraseysMenu1988 { a_max } => (
            AMBRASEYS_MENU_1988.displacement(ky * G / a_max, 0.0),
            Some(a_max),
        ),
        GroundMotion::Jibson2007 { a_max } => {
            in_ac(&mut warn);
            (
                JIBSON_2007_EQ6.displacement(ky * G / a_max, 0.0),
                Some(a_max),
            )
        }
        GroundMotion::Jibson2007Magnitude { a_max, magnitude } => {
            in_ac(&mut warn);
            if magnitude < JIBSON_M_RANGE.0 || magnitude > JIBSON_M_RANGE.1 {
                warn.push(format!(
                    "M = {magnitude:.2} outside the magnitudes 5.3 to 7.6 of Jibson's (2007) data"
                ));
            }
            (
                JIBSON_2007_EQ7.displacement(ky * G / a_max, magnitude),
                Some(a_max),
            )
        }
        GroundMotion::Jibson2007Arias { arias } => {
            in_ac(&mut warn);
            (JIBSON_2007_EQ9.displacement(arias, ky), None)
        }
        GroundMotion::Jibson2007AriasRatio { a_max, arias } => {
            in_ac(&mut warn);
            (
                JIBSON_2007_EQ10.displacement(arias, ky * G / a_max),
                Some(a_max),
            )
        }
    };
    Some((out.0, out.1, warn))
}

fn stop_time(v: f64, r: f64, m: f64, rem: f64) -> Option<f64> {
    let mut roots: Vec<f64> = Vec::with_capacity(2);
    if m == 0.0 {
        if r < 0.0 {
            roots.push(-v / r);
        }
    } else if v == 0.0 {
        roots.push(-2.0 * r / m);
    } else {
        let disc = r * r - 2.0 * m * v;
        if disc >= 0.0 {
            let q = -0.5 * (r + r.signum() * disc.sqrt());
            if q != 0.0 {
                roots.push(q / (0.5 * m));
                roots.push(v / q);
            } else {
                roots.push((2.0 * v / -m).max(0.0).sqrt());
            }
        }
    }
    roots
        .into_iter()
        .filter(|d| d.is_finite() && *d > 0.0 && *d <= rem)
        .fold(None, |a: Option<f64>, d| Some(a.map_or(d, |b| b.min(d))))
}

fn max_velocity(v: f64, r: f64, m: f64, len: f64) -> f64 {
    let f = |d: f64| v + r * d + 0.5 * m * d * d;
    let mut best = f(0.0).max(f(len));
    if m != 0.0 {
        let d = -r / m;
        if d > 0.0 && d < len {
            best = best.max(f(d));
        }
    }
    best
}

pub fn sliding_block(dt: f64, acc: &[f64], a_yield: f64) -> SlidingHistory {
    let mut a: Vec<f64> = acc.to_vec();
    if a.last().is_some_and(|x| *x != 0.0) {
        a.push(0.0);
    }
    let (mut v, mut d) = (0.0f64, 0.0f64);
    let mut sliding = false;
    let mut vmax = 0.0f64;
    let mut episodes = 0u32;
    let mut first: Option<f64> = None;
    let mut time = 0.0;
    let mut displacements = Vec::with_capacity(acc.len() + 1);
    if !acc.is_empty() {
        displacements.push(0.0);
    }
    for i in 0..a.len().saturating_sub(1) {
        let (a0, a1) = (a[i], a[i + 1]);
        let m = (a1 - a0) / dt;
        let t0 = i as f64 * dt;
        let mut tau = 0.0;
        loop {
            if !sliding {
                let r = a0 + m * tau - a_yield;
                let start = if r > 0.0 {
                    tau
                } else if m > 0.0 {
                    let tc = (a_yield - a0) / m;
                    if tc < dt {
                        tc.max(tau)
                    } else {
                        break;
                    }
                } else {
                    break;
                };
                sliding = true;
                episodes += 1;
                first.get_or_insert(t0 + start);
                tau = start;
                v = 0.0;
            }
            let r = a0 + m * tau - a_yield;
            let rem = dt - tau;
            match stop_time(v, r, m, rem) {
                None => {
                    d += v * rem + 0.5 * r * rem * rem + m * rem.powi(3) / 6.0;
                    vmax = vmax.max(max_velocity(v, r, m, rem));
                    v = (v + r * rem + 0.5 * m * rem * rem).max(0.0);
                    time += rem;
                    break;
                }
                Some(s) => {
                    d += v * s + 0.5 * r * s * s + m * s.powi(3) / 6.0;
                    vmax = vmax.max(max_velocity(v, r, m, s));
                    time += s;
                    v = 0.0;
                    sliding = false;
                    tau += s;
                    if tau >= dt {
                        break;
                    }
                }
            }
        }
        if i + 1 < acc.len() {
            displacements.push(d);
        }
    }
    if sliding && v > 0.0 {
        d += v * v / (2.0 * a_yield);
        time += v / a_yield;
    }
    displacements.push(d);
    let arias = std::f64::consts::PI / (2.0 * G)
        * acc
            .windows(2)
            .map(|w| dt * (w[0] * w[0] + w[0] * w[1] + w[1] * w[1]) / 3.0)
            .sum::<f64>();
    SlidingHistory {
        dt,
        a_yield,
        displacement: d,
        max_velocity: vmax,
        episodes,
        first_slide: first,
        sliding_time: time,
        arias,
        displacements,
    }
}

struct Yield<'a> {
    ev: Evaluator<'a>,
    method: crate::model::Method,
    surface: Option<Surface>,
    search: Search,
    threads: Option<usize>,
}

impl Yield<'_> {
    fn fs(
        &mut self,
        k: f64,
        hooks: &Hooks,
    ) -> Result<Option<(f64, Option<SurfaceGeometry>)>, Error> {
        self.ev.variants = vec![(k, 0.0)];
        let g = self.ev.ctx.factors.gamma_r;
        if let Some(s) = &self.surface {
            let Ok(sl) = self.ev.slice(s) else {
                return Ok(None);
            };
            return Ok(self
                .ev
                .solve(&sl, self.method)
                .ok()
                .map(|sol| (sol.fs / g, Some(s.geometry()))));
        }
        let progress = Progress {
            hooks,
            start: 1.0,
            span: 0.0,
        };
        let (r, _) = search::run(
            &self.ev,
            &self.search,
            &[self.method],
            self.threads,
            &progress,
        )?;
        Ok(r[0]
            .critical
            .as_ref()
            .map(|c| (c.fs, Some(c.surface.clone()))))
    }
}

#[allow(clippy::type_complexity)]
pub fn yield_acceleration(
    model: &Model,
    section: &Section,
    situation: &Situation,
    newmark: &Newmark,
    calc: &Calculation,
    threads: Option<usize>,
    hooks: &Hooks,
) -> Result<(Option<f64>, Option<f64>, Option<SurfaceGeometry>, Notes), Error> {
    let mut notes = Notes::new();
    let mut ev = Evaluator::new(model, section, situation, calc.slices.count);
    ev.function = calc.slices.function;
    let surface = match &newmark.surface {
        Some(Search::Circle { xc, zc, r }) => Some(Surface::Circle {
            xc: *xc,
            zc: *zc,
            r: *r,
        }),
        Some(Search::Polyline { points }) => Some(Surface::Polyline(points.clone())),
        _ => None,
    };
    let mut y = Yield {
        ev,
        method: newmark.method,
        surface,
        search: calc.search.clone(),
        threads,
    };
    let m = newmark.method;
    let fail = |notes: &mut Notes, k: f64| {
        notes.push((
            Level::Warning,
            "newmark.method_failed",
            format!("{m:?}: no factor of safety at k_h = {k:.6}: yield acceleration not found"),
        ));
    };
    let Some((f0, s0)) = y.fs(0.0, hooks)? else {
        fail(&mut notes, 0.0);
        return Ok((None, None, None, notes));
    };
    if f0 <= 1.0 {
        notes.push((
            Level::Warning,
            "newmark.statically_unstable",
            format!(
                "{m:?}: static factor of safety {f0:.4} ≤ 1: k_y = 0, no displacement computed"
            ),
        ));
        return Ok((Some(0.0), Some(f0), s0, notes));
    }
    let seq = [0.025, 0.05, 0.1, 0.2, 0.4, 0.8, 1.0];
    let (mut lo, mut flo) = (0.0, f0 - 1.0);
    let mut hi = None;
    for &k in &seq {
        let Some((f, _)) = y.fs(k, hooks)? else {
            fail(&mut notes, k);
            return Ok((None, Some(f0), None, notes));
        };
        if f <= 1.0 {
            hi = Some((k, f - 1.0));
            break;
        }
        (lo, flo) = (k, f - 1.0);
    }
    let Some((hi, fhi)) = hi else {
        notes.push((
            Level::Warning,
            "newmark.no_yield",
            format!("{m:?}: factor of safety above 1 up to k_h = 1: no sliding"),
        ));
        return Ok((None, Some(f0), None, notes));
    };
    let mut err: Option<Error> = None;
    let mut failed_at: Option<f64> = None;
    let root = methods::brent(
        |k| match y.fs(k, hooks) {
            Ok(Some((f, _))) => Some(f - 1.0),
            Ok(None) => {
                failed_at = Some(k);
                None
            }
            Err(e) => {
                err = Some(e);
                None
            }
        },
        lo,
        hi,
        flo,
        fhi,
        1e-8,
        200,
    );
    if let Some(e) = err {
        return Err(e);
    }
    let Some((ky, _)) = root else {
        fail(&mut notes, failed_at.unwrap_or(hi));
        return Ok((None, Some(f0), None, notes));
    };
    let surface = y.fs(ky, hooks)?.and_then(|x| x.1);
    Ok((Some(ky), Some(f0), surface, notes))
}

pub fn analyze(
    model: &Model,
    section: &Section,
    situation: &Situation,
    newmark: &Newmark,
    calc: &Calculation,
    threads: Option<usize>,
    hooks: &Hooks,
) -> Result<(NewmarkResult, Notes), Error> {
    let (ky, fs_static, surface, mut notes) =
        yield_acceleration(model, section, situation, newmark, calc, threads, hooks)?;
    let mut res = NewmarkResult {
        method: newmark.method,
        fs_static,
        ky,
        surface,
        displacement: None,
        a_max: None,
        history: None,
    };
    if let GroundMotion::Accelerogram { acc, .. } = &newmark.motion {
        res.a_max = Some(acc.iter().fold(0.0f64, |a, x| a.max(x.abs())));
    }
    match (ky, fs_static) {
        (Some(k), _) if k > 0.0 => match &newmark.motion {
            GroundMotion::Accelerogram { dt, acc } => {
                let h = sliding_block(*dt, acc, k * G);
                res.displacement = Some(h.displacement);
                res.history = Some(h);
            }
            motion => {
                if let Some((d, a_max, warn)) = empirical(motion, k) {
                    res.displacement = Some(d);
                    res.a_max = a_max;
                    for w in warn {
                        notes.push((Level::Warning, "newmark.empirical_outside_range", w));
                    }
                }
            }
        },

        (None, Some(f)) if f > 1.0 && notes.iter().any(|n| n.1 == "newmark.no_yield") => {
            res.displacement = Some(0.0);
        }
        _ => {}
    }
    if let (Some(k), Some(d)) = (res.ky, res.displacement) {
        notes.push((
            Level::Info,
            "newmark.result",
            format!(
                "{:?}: yield acceleration k_y = {k:.5} (a_y = {:.4} m/s²), permanent displacement {:.4} m",
                newmark.method,
                k * G,
                d
            ),
        ));
    }
    Ok((res, notes))
}
