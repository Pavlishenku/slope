use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;

use crate::error::Error;
use crate::geom::{self, P2};
use crate::methods::{self, Input, Solution};
use crate::model::{
    DrawdownProcedure, InterSliceFunction, Method, Model, PoreCondition, Radii, Search, Situation,
    SoilWater, Strength,
};
use crate::results::*;
use crate::section::{Conditions, Section};
use crate::slicing::{self, Context, Invalid, Sliced, Surface};
use crate::Hooks;

pub struct Evaluator<'a> {
    pub ctx: Context<'a>,
    pub model: &'a Model,
    pub situation: &'a Situation,

    pub variants: Vec<(f64, f64)>,

    pub function: InterSliceFunction,

    pub drawdown: Option<Staged<'a>>,
}

pub struct Staged<'a> {
    pub before: Context<'a>,
    pub procedure: DrawdownProcedure,

    pub soils: Vec<(u32, f64, f64, f64, f64)>,
}

#[derive(Clone, Debug)]
pub struct Stages {
    pub f1: f64,

    pub f2: f64,

    pub f3: Option<f64>,

    pub n_undrained: usize,
    pub n_drained: usize,

    pub sliced: Sliced,
    pub solution: Solution,
}

pub type Outcome = Option<Option<f64>>;

type CentreTrials = Vec<(f64, Vec<Outcome>)>;

impl<'a> Evaluator<'a> {
    pub fn new(
        model: &'a Model,
        section: &'a Section,
        situation: &'a Situation,
        count: u32,
    ) -> Evaluator<'a> {
        let cond = Conditions::new(model, section, situation);
        let mut ctx = Context {
            section,
            cond,
            factors: situation.factors.clone(),
            loads: situation.loads.clone(),
            seismic: situation.seismic,
            count,
            reinforcements: slicing::reinforcement_segments(
                section,
                &model.reinforcements,
                &situation.inactive_reinforcements,
            ),
            crack: model.tension_crack.clone(),
            break_lines: Vec::new(),
        };
        let drawdown = situation.water.drawdown.as_ref().and_then(|d| {
            let soils: Vec<(u32, f64, f64, f64, f64)> = d
                .soils
                .iter()
                .filter_map(|ds| match model.soil(ds.soil)?.strength {
                    Strength::MohrCoulomb { c, phi } => Some((ds.soil, c, phi, ds.c_r, ds.phi_r)),
                    _ => None,
                })
                .collect();
            if soils.is_empty() {
                return None;
            }

            let mut sit = situation.clone();
            sit.water.phreatic = Some(d.before);
            sit.water.drawdown = None;
            sit.water
                .soils
                .retain(|o| soils.iter().all(|x| x.0 != o.soil));
            for x in &soils {
                sit.water.soils.push(SoilWater {
                    soil: x.0,
                    condition: PoreCondition::Line { line: d.before },
                });
            }
            let mut before = ctx.clone();
            before.cond = Conditions::new(model, section, &sit);
            before.break_lines = ctx.cond.lines.clone();
            Some(Staged {
                before,
                procedure: d.procedure,
                soils,
            })
        });
        if let Some(st) = &drawdown {
            ctx.break_lines = st.before.cond.lines.clone();
        }
        let variants = match crate::seismic::effective(situation) {
            None => vec![(0.0, 0.0)],
            Some((kh, 0.0)) => vec![(kh, 0.0)],
            Some((kh, kv)) => vec![(kh, kv), (kh, -kv)],
        };
        Evaluator {
            ctx,
            model,
            situation,
            variants,
            function: InterSliceFunction::default(),
            drawdown,
        }
    }

    pub fn slice(&self, surface: &Surface) -> Result<Sliced, Invalid> {
        self.slice_in(&self.ctx, surface)
    }

    fn slice_in(&self, ctx: &Context, surface: &Surface) -> Result<Sliced, Invalid> {
        let mut sl = slicing::slice(ctx, surface, &[])?;
        if !self.model.reinforcements.is_empty() {
            let bf = crate::reinforcement::forces(
                ctx,
                &self.model.reinforcements,
                &self.situation.inactive_reinforcements,
                &sl,
            );
            slicing::attach_base_forces(&mut sl, &bf);
        }
        Ok(sl)
    }

    pub fn solve(&self, sliced: &Sliced, method: Method) -> Result<Solution, methods::Failure> {
        if self.drawdown.is_some() {
            return self.stages(sliced, method).map(|s| s.solution);
        }
        self.solve_plain(sliced, method)
    }

    pub fn solve_variant(
        &self,
        ctx: &Context,
        sliced: &Sliced,
        slices: &[slicing::Slice],
        method: Method,
        kh: f64,
        kv: f64,
    ) -> Result<Solution, methods::Failure> {
        let input = |sl: &'_ [slicing::Slice]| -> Result<Solution, methods::Failure> {
            methods::solve(
                method,
                &Input {
                    slices: sl,
                    direction: sliced.direction,
                    axis: sliced.axis,
                    kh,
                    kv,
                    function: self.function,
                },
            )
        };
        if !slicing::has_resisting(sliced) {
            return input(slices);
        }
        let seed = input(slices).map_or(1.0, |s| s.fs);
        let g = |f: f64| -> Option<f64> {
            if !(f.is_finite() && f > 0.0) {
                return None;
            }
            input(&slicing::with_resisting(ctx, sliced, slices, f))
                .ok()
                .map(|s| s.fs)
        };
        let (f, _) = methods::fixed_point(g, seed, 1e-10).ok_or(methods::Failure::NotConverged)?;
        input(&slicing::with_resisting(ctx, sliced, slices, f))
    }

    fn solve_plain(&self, sliced: &Sliced, method: Method) -> Result<Solution, methods::Failure> {
        let mut best: Option<Solution> = None;
        for &(kh, kv) in &self.variants {
            let s = self.solve_variant(&self.ctx, sliced, &sliced.slices, method, kh, kv)?;
            if best.as_ref().is_none_or(|b| s.fs < b.fs) {
                best = Some(s);
            }
        }
        best.ok_or(methods::Failure::NonPhysical)
    }

    pub fn stages(&self, sliced: &Sliced, method: Method) -> Result<Stages, methods::Failure> {
        use methods::Failure;
        let st = self.drawdown.as_ref().ok_or(Failure::NonPhysical)?;

        let sl1 = self
            .slice_in(&st.before, &sliced.surface)
            .map_err(|_| Failure::NonPhysical)?;
        let same = sl1.slices.len() == sliced.slices.len()
            && sl1
                .slices
                .iter()
                .zip(&sliced.slices)
                .all(|(a, b)| a.x_left == b.x_left && a.x_right == b.x_right);
        if !same {
            return Err(Failure::NonPhysical);
        }
        let s1 = self.solve_variant(&st.before, &sl1, &sl1.slices, method, 0.0, 0.0)?;
        let gamma_cu = self.ctx.factors.gamma_cu;

        let mut sl2 = sliced.clone();
        let mut su: Vec<Option<f64>> = vec![None; sl2.slices.len()];
        for (i, (a, b)) in sl1.slices.iter().zip(sl2.slices.iter_mut()).enumerate() {
            let Some(&(_, c, phi, c_r, phi_r)) = st.soils.iter().find(|x| x.0 == a.soil) else {
                continue;
            };
            if a.undrained {
                continue;
            }
            let l = a.base_length;
            let sigma = ((s1.normal[i] - a.u * l) / l).max(0.0);
            let tau = (a.c + sigma * a.tan_phi) / s1.fs;
            let s = match st.procedure {
                DrawdownProcedure::ThreeStage => dww_strength(sigma, tau, c, phi, c_r, phi_r),
                DrawdownProcedure::TwoStage => corps_strength(sigma, c, phi, c_r, phi_r),
            } / gamma_cu;
            b.c = s;
            b.tan_phi = 0.0;
            b.undrained = true;
            su[i] = Some(s);
        }
        let n_undrained = su.iter().flatten().count();

        let mut best: Option<Stages> = None;
        for &(kh, kv) in &self.variants {
            let s2 = self.solve_variant(&self.ctx, &sl2, &sl2.slices, method, kh, kv)?;
            let (f2, mut fin_sl, mut fin) = (s2.fs, sl2.clone(), s2);
            let mut f3 = None;
            let mut n_drained = 0;
            if st.procedure == DrawdownProcedure::ThreeStage {
                let mut sl3 = sl2.clone();
                for (i, s) in su.iter().enumerate() {
                    let Some(s) = s else { continue };
                    let d = &sliced.slices[i];
                    let l = d.base_length;
                    let sigma2 = ((fin.normal[i] - d.u * l) / l).max(0.0);
                    if d.c + sigma2 * d.tan_phi < *s {
                        let t = &mut sl3.slices[i];
                        t.c = d.c;
                        t.tan_phi = d.tan_phi;
                        t.undrained = false;
                        n_drained += 1;
                    }
                }
                if n_drained > 0 {
                    let s3 = self.solve_variant(&self.ctx, &sl3, &sl3.slices, method, kh, kv)?;
                    f3 = Some(s3.fs);
                    fin = s3;
                    fin_sl = sl3;
                }
            }
            if best.as_ref().is_none_or(|b| fin.fs < b.solution.fs) {
                best = Some(Stages {
                    f1: s1.fs,
                    f2,
                    f3,
                    n_undrained,
                    n_drained,
                    sliced: fin_sl,
                    solution: fin,
                });
            }
        }
        best.ok_or(Failure::NonPhysical)
    }

    pub fn evaluate(&self, surface: &Surface, methods: &[Method]) -> Vec<Outcome> {
        match self.slice(surface) {
            Err(_) => vec![None; methods.len()],
            Ok(sl) => methods
                .iter()
                .map(|m| {
                    Some(
                        self.solve(&sl, *m)
                            .ok()
                            .map(|s| s.fs / self.ctx.factors.gamma_r),
                    )
                })
                .collect(),
        }
    }

    pub fn analyse(&self, surface: &Surface, method: Method) -> Option<SurfaceResult> {
        let sl = self.slice(surface).ok()?;
        let sol = self.solve(&sl, method).ok()?;
        Some(surface_result(&self.ctx, &sl, &sol))
    }

    pub fn analyse_full(&self, surface: &Surface, method: Method) -> Option<(Sliced, Solution)> {
        let sl = self.slice(surface).ok()?;
        if self.drawdown.is_some() {
            let st = self.stages(&sl, method).ok()?;
            return Some((st.sliced, st.solution));
        }
        let sol = self.solve(&sl, method).ok()?;
        Some((sl, sol))
    }
}

pub fn dww_strength(sigma: f64, tau: f64, c: f64, phi: f64, c_r: f64, phi_r: f64) -> f64 {
    let s = sigma.max(0.0);
    let (sp, cp) = (phi.sin(), phi.cos());
    let sr = phi_r.sin();
    let tau1 = (c_r * phi_r.cos() + s * sr) / (1.0 - sr) * cp;
    let tauf = c + s * phi.tan();
    let lower = tau1.min(tauf);
    if sp <= 0.0 {
        return lower;
    }
    let kf_den = (s - c * cp) * (1.0 - sp);
    if kf_den <= 0.0 {
        return lower;
    }
    let kf = (s + c * cp) * (1.0 + sp) / kf_den;
    if !(kf.is_finite() && kf > 1.0) {
        return lower;
    }
    let kc_den = s - tau * (1.0 - sp) / cp;
    let kc = if kc_den > 0.0 {
        (s + tau * (1.0 + sp) / cp) / kc_den
    } else {
        kf
    };
    let kc = if kc.is_finite() {
        kc.clamp(1.0, kf)
    } else {
        kf
    };
    ((kf - kc) * tau1 + (kc - 1.0) * tauf) / (kf - 1.0)
}

pub fn corps_strength(sigma: f64, c: f64, phi: f64, c_r: f64, phi_r: f64) -> f64 {
    let s = sigma.max(0.0);
    (c_r + s * phi_r.tan()).min(c + s * phi.tan())
}

pub fn surface_result(ctx: &Context, sl: &Sliced, sol: &Solution) -> SurfaceResult {
    let gamma_r = ctx.factors.gamma_r;
    let slices = sl
        .slices
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut s = s.clone();
            if let Some(nl) = &sol.nonlinear {
                (s.c, s.tan_phi) = nl.strength[i];
            }
            let s = &s;
            let n = sol.normal[i];
            let res = methods::resistance(s, n).0;
            SliceResult {
                x_left: s.x_left,
                x_right: s.x_right,
                z_top_left: s.z_top_left,
                z_top_right: s.z_top_right,
                z_base_left: s.z_base_left,
                z_base_right: s.z_base_right,
                alpha: s.alpha,
                base_length: s.base_length,
                weight: s.weight,
                load: s.top_load,
                u: s.u,
                c: s.c,
                phi: s.tan_phi.atan(),
                soil: s.soil,
                normal: n - s.u * s.base_length,
                shear: res / sol.fs,
                interslice_e: sol.e[i],
                interslice_x: sol.x[i],
            }
        })
        .collect();
    SurfaceResult {
        surface: sl.surface.geometry(),

        entry: if sl.direction > 0.0 {
            sl.entry
        } else {
            sl.exit
        },
        exit: if sl.direction > 0.0 {
            sl.exit
        } else {
            sl.entry
        },
        fs: sol.fs / gamma_r,
        fs_raw: sol.fs,
        iterations: sol.iterations,
        lambda: sol.lambda,
        slices,
        reinforcements: sl
            .base_forces
            .iter()
            .map(|b| {
                let (force, pile) = if b.resisting {
                    let (f, p) = slicing::resisting_force(ctx, b, sol.fs);
                    (f / sol.fs, p)
                } else {
                    (b.force, b.pile)
                };
                ReinforcementForce {
                    reinforcement: b.reinforcement,
                    at: b.at,
                    force,
                    governing: b.governing,
                    pile,
                }
            })
            .collect(),
        weight: sl.weight(),
        area: sl.area(),
        tension_crack: sl.crack.map(|c| CrackResult {
            x: c.x,
            z_bottom: c.z_bottom,
            z_top: c.z_top,
            depth: c.z_top - c.z_bottom,
            water_level: c.water_level,
            thrust: c.water_force,
        }),
        drawdown: None,
        perturbation: sol
            .perturbation
            .map(|(lambda, mu)| Perturbation { lambda, mu }),
    }
}

#[derive(Default)]
struct Acc {
    trials: Vec<Trial>,
    n_valid: u32,
    n_failed: u32,

    best: Option<(f64, Surface)>,
}

fn circle_key(s: &Surface) -> (f64, f64, f64) {
    match s {
        Surface::Circle { xc, zc, r } => (*r, *xc, *zc),
        Surface::Polyline(_) => (0.0, 0.0, 0.0),
    }
}

fn better(a_fs: f64, a: &Surface, b_fs: f64, b: &Surface) -> bool {
    let (ka, kb) = (circle_key(a), circle_key(b));
    a_fs.total_cmp(&b_fs)
        .then(ka.0.total_cmp(&kb.0))
        .then(ka.1.total_cmp(&kb.1))
        .then(ka.2.total_cmp(&kb.2))
        .is_lt()
}

impl Acc {
    fn absorb(&mut self, o: Acc) {
        self.trials.extend(o.trials);
        self.n_valid += o.n_valid;
        self.n_failed += o.n_failed;
        if let Some((f, s)) = o.best {
            if self
                .best
                .as_ref()
                .is_none_or(|(bf, bs)| better(f, &s, *bf, bs))
            {
                self.best = Some((f, s));
            }
        }
    }

    fn record(&mut self, surface: Surface, outcome: Outcome) {
        let fs = outcome.flatten();
        match outcome {
            None => {}
            Some(None) => {
                self.n_valid += 1;
                self.n_failed += 1;
            }
            Some(Some(_)) => self.n_valid += 1,
        }
        if let Some(f) = fs {
            if self
                .best
                .as_ref()
                .is_none_or(|(bf, bs)| better(f, &surface, *bf, bs))
            {
                self.best = Some((f, surface.clone()));
            }
        }
        self.trials.push(Trial {
            surface: surface.geometry(),
            fs,
        });
    }
}

pub struct Progress<'h, 'a> {
    pub hooks: &'h Hooks<'a>,
    pub start: f64,
    pub span: f64,
}

impl Progress<'_, '_> {
    fn report(&self, frac: f64) {
        if let Some(p) = self.hooks.progress {
            p(self.start + self.span * frac.clamp(0.0, 1.0));
        }
    }
    fn cancelled(&self) -> bool {
        self.hooks.cancel.is_some_and(|c| c.load(Ordering::Relaxed))
    }
}

pub type Notes = Vec<(Level, &'static str, String)>;

pub fn run(
    ev: &Evaluator,
    search: &Search,
    methods: &[Method],
    threads: Option<usize>,
    progress: &Progress,
) -> Result<(Vec<MethodResult>, Notes), Error> {
    let required = ev.ctx.factors.required;
    let (accs, fs_maps, mut notes) = explore(ev, search, methods, threads, progress)?;
    if progress.cancelled() {
        return Err(Error::Cancelled);
    }
    progress.report(1.0);

    let mut out = Vec::with_capacity(methods.len());
    for ((m, acc), map) in methods.iter().zip(accs).zip(fs_maps) {
        let full = acc.best.as_ref().and_then(|(_, s)| ev.analyse_full(s, *m));
        let mut drawdown = None;
        if let (Some(st), Some((_, s))) = (&ev.drawdown, acc.best.as_ref()) {
            if let Some(stages) = ev.slice(s).ok().and_then(|sl| ev.stages(&sl, *m).ok()) {
                let g = ev.ctx.factors.gamma_r;
                drawdown = Some(DrawdownStages {
                    procedure: st.procedure,
                    f1: stages.f1 / g,
                    f2: stages.f2 / g,
                    f3: stages.f3.map(|f| f / g),
                    n_undrained: stages.n_undrained as u32,
                    n_drained: stages.n_drained as u32,
                });
                let f3 = stages.f3.map_or("no base reverted".to_string(), |f| {
                    format!("F3 = {:.4}", f / g)
                });
                notes.push((
                    Level::Info,
                    "analysis.drawdown_stages",
                    format!(
                        "{m:?}: rapid drawdown ({:?}) on the critical surface: before F1 = {:.4}, undrained F2 = {:.4} ({} undrained bases), {f3} ({} bases reverted to drained)",
                        st.procedure,
                        stages.f1 / g,
                        stages.f2 / g,
                        stages.n_undrained,
                        stages.n_drained
                    ),
                ));
            }
        }
        let critical = full.as_ref().map(|(sl, sol)| {
            critical_notes(*m, sl, sol, ev.ctx.factors.gamma_r, &mut notes);
            grid_and_pile_notes(ev, *m, sl, sol, &mut notes);
            let mut r = surface_result(&ev.ctx, sl, sol);
            r.drawdown = drawdown;
            r
        });
        out.push(MethodResult {
            method: *m,
            fs: critical.as_ref().map(|c| c.fs),
            required,
            critical,
            trials: acc.trials,
            fs_map: map,
            n_valid: acc.n_valid,
            n_failed: acc.n_failed,
        });
    }
    Ok((out, notes))
}

fn critical_notes(method: Method, sl: &Sliced, sol: &Solution, gamma_r: f64, notes: &mut Notes) {
    let n = sl.slices.len();
    if let Some(c) = &sl.crack {
        notes.push((
            Level::Info,
            "analysis.tension_crack",
            format!(
                "{method:?}: tension crack of the critical surface at x = {:.3} m, from z = {:.3} to {:.3} m (depth {:.3} m), water level {:.3} m, thrust {:.3} kN/m",
                c.x,
                c.z_bottom,
                c.z_top,
                c.z_top - c.z_bottom,
                c.water_level,
                c.water_force / 1e3
            ),
        ));
    }
    if sol.n_tension > 0 {
        notes.push((
            Level::Info,
            "analysis.base_tension",
            format!(
                "{method:?}: tension on {} of {n} slice bases of the critical surface (N' < 0), kept in the equations as published",
                sol.n_tension
            ),
        ));
    }
    match method {
        Method::Janbu => {
            let (f0, r, kind) = methods::janbu::correction(&sl.slices, sl.entry, sl.exit);
            let capped = if r > methods::janbu::DL_MAX {
                " (d/L capped at 1/2.8 in the fit)"
            } else {
                ""
            };
            notes.push((
                Level::Info,
                "analysis.janbu_correction",
                format!(
                    "Janbu: correction factor f0 = {f0:.4} (d/L = {r:.4}, {kind:?}){capped}, corrected factor of safety f0·F = {:.4} (the factor of safety reported); uncorrected F0 = {:.4}",
                    sol.fs / gamma_r,
                    sol.fs / f0 / gamma_r
                ),
            ));
        }
        Method::Spencer | Method::MorgensternPrice => {
            let inner = n.saturating_sub(1);
            let tension = sol.e[..inner].iter().filter(|e| **e < 0.0).count();
            if tension > 0 {
                notes.push((
                    Level::Info,
                    "analysis.interslice_tension",
                    format!(
                        "{method:?}: tension between slices (E < 0) on {tension} of {inner} inner edges of the critical surface"
                    ),
                ));
            }
            let outside = sl
                .slices
                .iter()
                .zip(&sol.thrust)
                .filter(|(s, z)| !z.is_nan() && (**z < s.z_base_right || **z > s.z_top_right))
                .count();
            if outside > 0 {
                notes.push((
                    Level::Info,
                    "analysis.thrust_outside",
                    format!(
                        "{method:?}: line of thrust outside the slice on {outside} inner edge(s) of the critical surface"
                    ),
                ));
            }
            if inner > 0 && outside as f64 > methods::gle::THRUST_OUTSIDE_FRACTION * inner as f64 {
                notes.push((
                    Level::Warning,
                    "analysis.thrust_contested",
                    format!(
                        "{method:?}: line of thrust outside the slices on {outside} of {inner} inner edges (more than 65 %) of the critical surface: the solution is questionable"
                    ),
                ));
            }
        }
        Method::Perturbations => {
            if let Some((l, mu)) = sol.perturbation {
                notes.push((
                    Level::Info,
                    "analysis.perturbation",
                    format!(
                        "Perturbations: normal stress sigma = sigma0·(lambda + mu·tan alpha) on the critical surface with lambda = {l:.4}, mu = {mu:.4}"
                    ),
                ));
            }
        }
        Method::Fellenius | Method::Bishop | Method::FelleniusModified => {}
    }
    if let Some(nl) = &sol.nonlinear {
        notes.push((
            Level::Info,
            "analysis.nonlinear_strength",
            format!(
                "{method:?}: nonlinear strength envelope on {} of {n} bases of the critical surface, base strengths converged in {} iteration(s)",
                nl.n_bases, nl.iterations
            ),
        ));
        if nl.n_floor + nl.n_cutoff > 0 {
            notes.push((
                Level::Warning,
                "analysis.strength_cutoff",
                format!(
                    "{method:?}: {} base(s) of the critical surface below the tension cut-off of their envelope (no strength) and {} in the band just above it (chord of the envelope)",
                    nl.n_cutoff, nl.n_floor
                ),
            ));
        }
    }
}

fn grid_and_pile_notes(
    ev: &Evaluator,
    method: Method,
    sl: &Sliced,
    sol: &Solution,
    notes: &mut Notes,
) {
    let section = ev.ctx.section;
    let cond = &ev.ctx.cond;
    if !cond.grids.is_empty() {
        let eps = 1e-9 * section.scale();
        let outside = sl
            .slices
            .iter()
            .filter(|s| {
                let (xm, zm) = s.base_mid();
                section
                    .region_at(xm, zm + eps)
                    .or_else(|| section.region_at(xm, zm - eps))
                    .is_some_and(|k| cond.outside_grid(section.regions[k].soil, xm, zm))
            })
            .count();
        if outside > 0 {
            notes.push((
                Level::Warning,
                "analysis.pore_grid_outside",
                format!(
                    "{method:?}: the middle of {outside} of {} slice bases of the critical surface is outside its pore-pressure grid: pore pressure extended from the grid boundary",
                    sl.slices.len()
                ),
            ));
        }
    }
    for b in &sl.base_forces {
        if let Some(p) = &b.pile {
            notes.push((
                Level::Info,
                "analysis.pile_soil_pressure",
                format!(
                    "{method:?}: pile {} at x = {:.3} m: soil pressure over {:.3} m of sliding depth Q = {:.3} kN per pile (moment {:.3} kN·m at the slip surface), resistance {:.3} kN ({:?}), mobilised {:.3} kN/m = resistance / spacing / F",
                    b.reinforcement,
                    b.at.0,
                    p.depth,
                    p.soil_pressure / 1e3,
                    p.moment / 1e3,
                    p.resistance / 1e3,
                    p.limit,
                    b.force / sol.fs / 1e3
                ),
            ));
        }
    }
}

#[allow(clippy::type_complexity)]
fn explore(
    ev: &Evaluator,
    search: &Search,
    methods: &[Method],
    threads: Option<usize>,
    progress: &Progress,
) -> Result<(Vec<Acc>, Vec<Option<FsMap>>, Notes), Error> {
    let mut notes = Notes::new();
    let mut accs: Vec<Acc> = methods.iter().map(|_| Acc::default()).collect();
    let mut fs_maps: Vec<Option<FsMap>> = vec![None; methods.len()];
    match search {
        Search::Circle { xc, zc, r } => {
            let s = Surface::Circle {
                xc: *xc,
                zc: *zc,
                r: *r,
            };
            single(ev, s, methods, &mut accs, &mut notes);
        }
        Search::Polyline { points } => {
            single(
                ev,
                Surface::Polyline(points.clone()),
                methods,
                &mut accs,
                &mut notes,
            );
        }
        Search::CircleGrid {
            x,
            z,
            radii,
            refine,
        } => {
            let (xs, zs) = grid_axes(ev.ctx.section, *x, *z);
            let centres: Vec<P2> = zs
                .iter()
                .flat_map(|&zc| xs.iter().map(move |&xc| (xc, zc)))
                .collect();
            let done = AtomicUsize::new(0);
            let total = centres.len().max(1);
            let span = if *refine { 0.8 } else { 1.0 };
            let work = |&(xc, zc): &P2| -> Option<Vec<(f64, Vec<Outcome>)>> {
                let rs = radii_at(ev.ctx.section, xc, zc, radii);
                let mut out = Vec::with_capacity(rs.len());
                for r in rs {
                    if progress.cancelled() {
                        return None;
                    }
                    out.push((r, ev.evaluate(&Surface::Circle { xc, zc, r }, methods)));
                }
                let k = done.fetch_add(1, Ordering::Relaxed) + 1;
                progress.report(span * k as f64 / total as f64);
                Some(out)
            };
            let per_centre: Vec<Option<CentreTrials>> = match threads {
                None => centres.iter().map(work).collect(),
                Some(n) => {
                    let pool = rayon::ThreadPoolBuilder::new()
                        .num_threads(n)
                        .build()
                        .map_err(|e| Error::Request(format!("thread pool: {e}")))?;
                    pool.install(|| centres.par_iter().map(work).collect())
                }
            };
            if progress.cancelled() || per_centre.iter().any(Option::is_none) {
                return Err(Error::Cancelled);
            }
            let per_centre: Vec<CentreTrials> = per_centre.into_iter().flatten().collect();
            for k in 0..methods.len() {
                let mut map = Vec::with_capacity(centres.len());
                for (c, list) in centres.iter().zip(&per_centre) {
                    let mut min: Option<f64> = None;
                    for (r, o) in list {
                        accs[k].record(
                            Surface::Circle {
                                xc: c.0,
                                zc: c.1,
                                r: *r,
                            },
                            o[k],
                        );
                        if let Some(f) = o[k].flatten() {
                            min = Some(min.map_or(f, |m: f64| m.min(f)));
                        }
                    }
                    map.push(min);
                }
                fs_maps[k] = Some(FsMap {
                    xs: xs.clone(),
                    zs: zs.clone(),
                    fs: map,
                });
            }
            if *refine {
                let steps0 = (
                    spacing(&xs).unwrap_or(0.1 * height(ev.ctx.section)),
                    spacing(&zs).unwrap_or(0.1 * height(ev.ctx.section)),
                );
                let through = match radii {
                    Radii::Through { x, z } => Some((*x, *z)),
                    _ => None,
                };
                for (k, m) in methods.iter().enumerate() {
                    if progress.cancelled() {
                        return Err(Error::Cancelled);
                    }

                    let dr = match &accs[k].best {
                        Some((_, Surface::Circle { xc, zc, r })) => centres
                            .iter()
                            .position(|c| *c == (*xc, *zc))
                            .and_then(|i| {
                                let rs: Vec<f64> = per_centre[i].iter().map(|p| p.0).collect();
                                spacing(&rs)
                            })
                            .unwrap_or(0.05 * r),
                        _ => 0.0,
                    };
                    refine_circle(ev, *m, through, (steps0.0, steps0.1, dr), &mut accs[k]);
                    progress.report(0.8 + 0.2 * (k + 1) as f64 / methods.len() as f64);
                }
            }
        }
        Search::EntryExit {
            entry,
            exit,
            radii,
            refine,
        } => {
            let circles = entry_exit_circles(ev.ctx.section, *entry, *exit, *radii);
            let span = if *refine { 0.8 } else { 1.0 };
            let outcomes = evaluate_all(ev, &circles, methods, threads, progress, span)?;
            for k in 0..methods.len() {
                for (c, o) in circles.iter().zip(&outcomes) {
                    accs[k].record(c.clone(), o[k]);
                }
            }
            if *refine {
                let ex = geom::linspace(entry.0, entry.1, entry.2);
                let xx = geom::linspace(exit.0, exit.1, exit.2);
                let h = 0.1 * height(ev.ctx.section);
                let step = spacing(&ex)
                    .unwrap_or(h)
                    .max(spacing(&xx).unwrap_or(h))
                    .max(1e-3 * ev.ctx.section.scale());
                for (k, m) in methods.iter().enumerate() {
                    if progress.cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let dr = match &accs[k].best {
                        Some((_, Surface::Circle { r, .. })) => 0.05 * r,
                        _ => 0.0,
                    };
                    refine_circle(ev, *m, None, (step, step, dr), &mut accs[k]);
                    progress.report(0.8 + 0.2 * (k + 1) as f64 / methods.len() as f64);
                }
            }
        }
        Search::NonCircular { start, vertices } => {
            let sub = Progress {
                hooks: progress.hooks,
                start: progress.start,
                span: 0.5 * progress.span,
            };
            let (a, maps, n) = explore(ev, start, methods, threads, &sub)?;
            accs = a;
            fs_maps = maps;
            notes = n;
            for (k, m) in methods.iter().enumerate() {
                let Some((_, s)) = accs[k].best.clone() else {
                    continue;
                };
                optimise(ev, *m, &s, *vertices, &mut accs[k], progress)?;
                progress.report(0.5 + 0.5 * (k + 1) as f64 / methods.len() as f64);
            }
        }
        Search::Random {
            entry,
            exit,
            count,
            vertices,
            optimise,
            seed,
            max_inclination,
            max_kink,
        } => {
            let limits = Limits {
                inclination: *max_inclination,
                kink: *max_kink,
            };
            let samples: Vec<Vec<P2>> = (0..u64::from(*count))
                .filter_map(|k| {
                    let mut rng = Rng::new(*seed, k);
                    random_polyline(ev.ctx.section, *entry, *exit, *vertices, limits, &mut rng)
                })
                .collect();
            global(
                ev, &samples, methods, *optimise, limits, threads, progress, &mut accs,
            )?;
        }
        Search::Block {
            entry,
            exit,
            base,
            base_entry,
            base_exit,
            optimise,
        } => {
            let limits = Limits {
                inclination: crate::model::default_max_inclination(),
                kink: crate::model::default_max_kink(),
            };
            let candidates =
                block_polylines(ev.ctx.section, *entry, *exit, base, *base_entry, *base_exit)
                    .into_iter()
                    .filter(|p| limits.admit(p))
                    .collect::<Vec<_>>();
            global(
                ev,
                &candidates,
                methods,
                *optimise,
                limits,
                threads,
                progress,
                &mut accs,
            )?;
        }
    }
    Ok((accs, fs_maps, notes))
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub inclination: f64,

    pub kink: f64,
}

impl Limits {
    pub fn admit(&self, p: &[P2]) -> bool {
        let angles: Vec<f64> = p
            .windows(2)
            .map(|w| (w[1].1 - w[0].1).atan2(w[1].0 - w[0].0))
            .collect();
        angles.iter().all(|a| a.abs() <= self.inclination)
            && angles.windows(2).all(|a| a[1] - a[0] >= -self.kink)
    }
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64, stream: u64) -> Rng {
        let mut r = Rng(seed ^ 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(stream.wrapping_add(1)));
        r.next_u64();
        r
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

const RANDOM_ATTEMPTS: u32 = 20;

pub fn random_polyline(
    section: &Section,
    entry: (f64, f64),
    exit: (f64, f64),
    vertices: u32,
    limits: Limits,
    rng: &mut Rng,
) -> Option<Vec<P2>> {
    let n = vertices.max(3) as usize;
    let tol = 1e-6 * section.scale();
    for _ in 0..RANDOM_ATTEMPTS {
        let xe = entry.0 + (entry.1 - entry.0) * rng.uniform();
        let xx = exit.0 + (exit.1 - exit.0) * rng.uniform();
        let (xl, xr) = (xe.min(xx), xe.max(xx));

        let mut inner: Vec<f64> = (0..n - 2).map(|_| rng.uniform()).collect();
        inner.sort_by(f64::total_cmp);
        let mut v: Vec<f64> = (0..n - 1).map(|_| rng.uniform()).collect();
        v.sort_by(f64::total_cmp);
        let depth = rng.uniform();
        let (Some(zl), Some(zr)) = (section.ground_z(xl), section.ground_z(xr)) else {
            continue;
        };
        let len = xr - xl;
        if len <= tol {
            continue;
        }
        let mut xs = Vec::with_capacity(n);
        xs.push(xl);
        xs.extend(inner.iter().map(|u| xl + u * len));
        xs.push(xr);
        if xs.windows(2).any(|w| w[1] - w[0] <= tol) {
            continue;
        }

        let vbar: f64 = xs
            .windows(2)
            .zip(&v)
            .map(|(w, vk)| vk * (w[1] - w[0]))
            .sum::<f64>()
            / len;
        let mut w = vec![0.0; n];
        for i in 1..n {
            w[i] = w[i - 1] + (v[i - 1] - vbar) * (xs[i] - xs[i - 1]);
        }
        let sag1 = w.iter().fold(0.0f64, |a, b| a.max(-b));
        if sag1 <= 0.0 {
            continue;
        }
        let chord = |x: f64| zl + (zr - zl) * (x - xl) / len;
        let d_max = chord(0.5 * (xl + xr)) - section.z_min;
        if d_max <= 0.0 {
            continue;
        }
        let b = depth * d_max / sag1;
        let mut pts: Vec<P2> = xs
            .iter()
            .zip(&w)
            .map(|(&x, &wi)| (x, chord(x) + b * wi))
            .collect();
        pts[0].1 = zl;
        pts[n - 1].1 = zr;
        let below = pts[1..n - 1]
            .iter()
            .all(|p| p.1 >= section.z_min && section.ground_z(p.0).is_some_and(|g| p.1 < g));
        if below && limits.admit(&pts) {
            return Some(pts);
        }
    }
    None
}

pub fn block_polylines(
    section: &Section,
    entry: (f64, f64, u32),
    exit: (f64, f64, u32),
    base: &[P2],
    base_entry: (f64, f64, u32),
    base_exit: (f64, f64, u32),
) -> Vec<Vec<P2>> {
    let mut out = Vec::new();
    for xe in geom::linspace(entry.0, entry.1, entry.2) {
        for xx in geom::linspace(exit.0, exit.1, exit.2) {
            for ba in geom::linspace(base_entry.0, base_entry.1, base_entry.2) {
                for bb in geom::linspace(base_exit.0, base_exit.1, base_exit.2) {
                    let (Some(ze), Some(zx)) = (section.ground_z(xe), section.ground_z(xx)) else {
                        continue;
                    };
                    let (Some(za), Some(zb)) =
                        (geom::polyline_z(base, ba), geom::polyline_z(base, bb))
                    else {
                        continue;
                    };
                    let (lo, hi) = (ba.min(bb), ba.max(bb));
                    let mut p = vec![(xe, ze), (ba, za)];
                    let mut mid: Vec<P2> = base
                        .iter()
                        .filter(|q| q.0 > lo && q.0 < hi)
                        .copied()
                        .collect();
                    if ba > bb {
                        mid.reverse();
                    }
                    p.extend(mid);
                    p.push((bb, zb));
                    p.push((xx, zx));
                    if xe > xx {
                        p.reverse();
                    }
                    let inner_below = p[1..p.len() - 1]
                        .iter()
                        .all(|q| section.ground_z(q.0).is_some_and(|g| q.1 < g));
                    if p.windows(2).all(|w| w[1].0 > w[0].0) && inner_below {
                        out.push(p);
                    }
                }
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn global(
    ev: &Evaluator,
    candidates: &[Vec<P2>],
    methods: &[Method],
    optimise: u32,
    limits: Limits,
    threads: Option<usize>,
    progress: &Progress,
    accs: &mut [Acc],
) -> Result<(), Error> {
    let surfaces: Vec<Surface> = candidates
        .iter()
        .map(|p| Surface::Polyline(p.clone()))
        .collect();
    let span = if optimise > 0 { 0.6 } else { 1.0 };
    let outcomes = evaluate_all(ev, &surfaces, methods, threads, progress, span)?;
    let mut jobs: Vec<(usize, Vec<P2>)> = Vec::new();
    for (k, acc) in accs.iter_mut().enumerate() {
        let mut ranked: Vec<(f64, usize)> = Vec::new();
        for (i, (s, o)) in surfaces.iter().zip(&outcomes).enumerate() {
            acc.record(s.clone(), o[k]);
            if let Some(f) = o[k].flatten() {
                ranked.push((f, i));
            }
        }
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        jobs.extend(
            ranked
                .iter()
                .take(optimise as usize)
                .map(|&(_, i)| (k, candidates[i].clone())),
        );
    }
    if jobs.is_empty() {
        return Ok(());
    }
    let done = AtomicUsize::new(0);
    let total = jobs.len();
    let work = |(k, p): &(usize, Vec<P2>)| -> Option<Acc> {
        let mut acc = Acc::default();
        polish(ev, methods[*k], p, limits, &mut acc, progress)?;
        let d = done.fetch_add(1, Ordering::Relaxed) + 1;
        progress.report(span + (1.0 - span) * d as f64 / total as f64);
        Some(acc)
    };
    let results: Vec<Option<Acc>> = match threads {
        None => jobs.iter().map(work).collect(),
        Some(n) => {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .build()
                .map_err(|e| Error::Request(format!("thread pool: {e}")))?;
            pool.install(|| jobs.par_iter().map(work).collect())
        }
    };
    if progress.cancelled() || results.iter().any(Option::is_none) {
        return Err(Error::Cancelled);
    }
    for ((k, _), acc) in jobs.iter().zip(results.into_iter().flatten()) {
        accs[*k].absorb(acc);
    }
    Ok(())
}

fn polish(
    ev: &Evaluator,
    method: Method,
    start: &[P2],
    limits: Limits,
    acc: &mut Acc,
    progress: &Progress,
) -> Option<()> {
    let section = ev.ctx.section;
    let n = start.len();
    let mut pts = start.to_vec();
    let eval = |p: &[P2], acc: &mut Acc| -> Option<f64> {
        let s = Surface::Polyline(p.to_vec());
        let o = ev.evaluate(&s, &[method])[0];
        acc.record(s, o);
        o.flatten()
    };
    let Some(mut f) = eval(&pts, acc) else {
        return Some(());
    };
    let (a, b) = (pts[0], pts[n - 1]);
    let chord = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let mut step = OPT_STEP0 * chord;
    let floor = OPT_FLOOR * chord;
    let gx = (
        section.ground[0].0,
        section.ground[section.ground.len() - 1].0,
    );
    let valid = |p: &[P2]| -> bool {
        p.windows(2).all(|w| w[1].0 > w[0].0)
            && p[0].0 >= gx.0
            && p[p.len() - 1].0 <= gx.1
            && p[1..p.len() - 1]
                .iter()
                .all(|q| section.ground_z(q.0).is_some_and(|g| q.1 < g))
            && limits.admit(p)
    };
    let mut evals = 1;
    while step > floor && evals < POLISH_MAX_EVALS {
        let mut improved = false;
        for i in 0..n {
            let moves: Vec<P2> = if i == 0 || i == n - 1 {
                [1.0, -1.0]
                    .iter()
                    .filter_map(|sgn| {
                        let x = pts[i].0 + sgn * step;
                        section.ground_z(x).map(|z| (x, z))
                    })
                    .collect()
            } else {
                let (p, q) = (pts[i - 1], pts[i + 1]);
                let (tx, tz) = (q.0 - p.0, q.1 - p.1);
                let l = (tx * tx + tz * tz).sqrt();
                let (t, nrm) = ((tx / l, tz / l), (-tz / l, tx / l));
                [
                    (nrm, 1.0),
                    (nrm, -1.0),
                    (t, 1.0),
                    (t, -1.0),
                    ((1.0, 0.0), 1.0),
                    ((1.0, 0.0), -1.0),
                    ((0.0, 1.0), 1.0),
                    ((0.0, 1.0), -1.0),
                ]
                .iter()
                .map(|(d, sgn)| (pts[i].0 + sgn * step * d.0, pts[i].1 + sgn * step * d.1))
                .collect()
            };
            for mv in moves {
                if progress.cancelled() {
                    return None;
                }
                let mut cand = pts.clone();
                cand[i] = mv;
                if !valid(&cand) {
                    continue;
                }
                evals += 1;
                if let Some(fc) = eval(&cand, acc) {
                    if fc < f {
                        f = fc;
                        pts = cand;
                        improved = true;
                        break;
                    }
                }
            }
        }
        if !improved {
            step *= 0.5;
        }
    }
    Some(())
}

const POLISH_MAX_EVALS: u32 = 3000;

fn evaluate_all(
    ev: &Evaluator,
    surfaces: &[Surface],
    methods: &[Method],
    threads: Option<usize>,
    progress: &Progress,
    span: f64,
) -> Result<Vec<Vec<Outcome>>, Error> {
    let done = AtomicUsize::new(0);
    let total = surfaces.len().max(1);
    let work = |s: &Surface| -> Option<Vec<Outcome>> {
        if progress.cancelled() {
            return None;
        }
        let o = ev.evaluate(s, methods);
        let k = done.fetch_add(1, Ordering::Relaxed) + 1;
        progress.report(span * k as f64 / total as f64);
        Some(o)
    };
    let out: Vec<Option<Vec<Outcome>>> = match threads {
        None => surfaces.iter().map(work).collect(),
        Some(n) => {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(n)
                .build()
                .map_err(|e| Error::Request(format!("thread pool: {e}")))?;
            pool.install(|| surfaces.par_iter().map(work).collect())
        }
    };
    if progress.cancelled() || out.iter().any(Option::is_none) {
        return Err(Error::Cancelled);
    }
    Ok(out.into_iter().flatten().collect())
}

pub fn entry_exit_circles(
    section: &Section,
    entry: (f64, f64, u32),
    exit: (f64, f64, u32),
    radii: u32,
) -> Vec<Surface> {
    let mut out = Vec::new();
    let tol = 1e-9 * section.scale();
    for xe in geom::linspace(entry.0, entry.1, entry.2) {
        for xx in geom::linspace(exit.0, exit.1, exit.2) {
            let (Some(ze), Some(zx)) = (section.ground_z(xe), section.ground_z(xx)) else {
                continue;
            };
            if (xx - xe).abs() <= tol {
                continue;
            }
            out.extend(circles_through((xe, ze), (xx, zx), radii));
        }
    }
    out
}

pub fn circles_through(p: P2, q: P2, count: u32) -> Vec<Surface> {
    let (dx, dz) = (q.0 - p.0, q.1 - p.1);
    let c = (dx * dx + dz * dz).sqrt();
    if c == 0.0 || count == 0 || dx == 0.0 {
        return Vec::new();
    }
    let m = (0.5 * (p.0 + q.0), 0.5 * (p.1 + q.1));

    let mut n = (-dz / c, dx / c);
    if n.1 < 0.0 {
        n = (-n.0, -n.1);
    }

    let t0 = (p.1.max(q.1) - m.1) / n.1;
    let r0 = (0.25 * c * c + t0 * t0).sqrt();
    let s0 = r0 - t0;
    (0..count)
        .map(|k| {
            let s = s0 * f64::from(count - k) / f64::from(count);
            let t = if k == 0 {
                t0
            } else {
                (0.25 * c * c - s * s) / (2.0 * s)
            };
            let r = if k == 0 { r0 } else { t + s };
            Surface::Circle {
                xc: m.0 + t * n.0,
                zc: m.1 + t * n.1,
                r,
            }
        })
        .collect()
}

fn optimise(
    ev: &Evaluator,
    method: Method,
    start: &Surface,
    vertices: u32,
    acc: &mut Acc,
    progress: &Progress,
) -> Result<(), Error> {
    let section = ev.ctx.section;
    let Ok(sl) = ev.slice(start) else {
        return Ok(());
    };
    let n = vertices.max(3) as usize;
    let xs = geom::linspace(sl.entry.0, sl.exit.0, n as u32);
    let mut pts: Vec<P2> = xs
        .iter()
        .enumerate()
        .map(|(i, &x)| {
            if i == 0 {
                sl.entry
            } else if i == n - 1 {
                sl.exit
            } else {
                (x, start.z(x).unwrap_or(sl.entry.1))
            }
        })
        .collect();
    let eval = |p: &[P2], acc: &mut Acc| -> Option<f64> {
        let s = Surface::Polyline(p.to_vec());
        let o = ev.evaluate(&s, &[method])[0];
        acc.record(s, o);
        o.flatten()
    };
    let Some(mut f) = eval(&pts, acc) else {
        return Ok(());
    };
    let chord = ((sl.exit.0 - sl.entry.0).powi(2) + (sl.exit.1 - sl.entry.1).powi(2)).sqrt();
    let mut step = OPT_STEP0 * chord;
    let floor = OPT_FLOOR * chord;
    let gx = (
        section.ground[0].0,
        section.ground[section.ground.len() - 1].0,
    );
    let mut evals = 1;
    let valid = |p: &[P2]| -> bool {
        p.windows(2).all(|w| w[1].0 > w[0].0)
            && p[0].0 >= gx.0
            && p[p.len() - 1].0 <= gx.1
            && p[1..p.len() - 1]
                .iter()
                .all(|q| section.ground_z(q.0).is_some_and(|g| q.1 < g))
    };
    while step > floor && evals < OPT_MAX_EVALS {
        let mut improved = false;
        for i in 0..n {
            for sgn in [1.0, -1.0] {
                if progress.cancelled() {
                    return Err(Error::Cancelled);
                }
                let mut cand = pts.clone();
                if i == 0 || i == n - 1 {
                    let x = pts[i].0 + sgn * step;
                    let Some(z) = section.ground_z(x) else {
                        continue;
                    };
                    cand[i] = (x, z);
                } else {
                    let (a, b) = (pts[i - 1], pts[i + 1]);
                    let (tx, tz) = (b.0 - a.0, b.1 - a.1);
                    let l = (tx * tx + tz * tz).sqrt();

                    let nrm = (-tz / l, tx / l);
                    cand[i] = (pts[i].0 + sgn * step * nrm.0, pts[i].1 + sgn * step * nrm.1);
                }
                if !valid(&cand) {
                    continue;
                }
                evals += 1;
                if let Some(fc) = eval(&cand, acc) {
                    if fc < f {
                        f = fc;
                        pts = cand;
                        improved = true;
                        break;
                    }
                }
            }
        }
        if !improved {
            step *= 0.5;
        }
    }
    Ok(())
}

const OPT_STEP0: f64 = 0.05;
const OPT_FLOOR: f64 = 1e-3;
const OPT_MAX_EVALS: u32 = 1500;

fn single(ev: &Evaluator, s: Surface, methods: &[Method], accs: &mut [Acc], notes: &mut Notes) {
    match ev.slice(&s) {
        Err(e) => notes.push((Level::Warning, "surface.invalid", e.message().into())),
        Ok(sl) => {
            for (k, m) in methods.iter().enumerate() {
                match ev.solve(&sl, *m) {
                    Ok(sol) => {
                        accs[k].record(s.clone(), Some(Some(sol.fs / ev.ctx.factors.gamma_r)))
                    }
                    Err(f) => {
                        notes.push((
                            Level::Warning,
                            "surface.failed",
                            format!("{m:?}: {}", f.message()),
                        ));
                        accs[k].record(s.clone(), Some(None));
                    }
                }
            }
            return;
        }
    }
    for acc in accs.iter_mut() {
        acc.record(s.clone(), None);
    }
}

fn spacing(v: &[f64]) -> Option<f64> {
    (v.len() > 1).then(|| (v[v.len() - 1] - v[0]) / (v.len() - 1) as f64)
}

fn height(s: &Section) -> f64 {
    let (lo, hi) = ground_z_range(s);
    let h = hi - lo;
    if h > 1e-6 * s.scale() {
        h
    } else {
        0.1 * (s.x_max - s.x_min)
    }
}

fn ground_z_range(s: &Section) -> (f64, f64) {
    s.ground
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p.1), b.max(p.1))
        })
}

pub fn grid_axes(s: &Section, x: (f64, f64, u32), z: (f64, f64, u32)) -> (Vec<f64>, Vec<f64>) {
    let (zlo, zhi) = ground_z_range(s);
    let h = height(s);
    let x_range = if x.0.is_nan() || x.1.is_nan() {
        let band: Vec<f64> = s
            .ground
            .iter()
            .filter(|p| p.1 > zlo + 0.05 * (zhi - zlo) && p.1 < zhi - 0.05 * (zhi - zlo))
            .map(|p| p.0)
            .collect();
        let (xa, xb) = if band.is_empty() {
            (s.ground[0].0, s.ground[s.ground.len() - 1].0)
        } else {
            (
                band.iter().copied().fold(f64::INFINITY, f64::min),
                band.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            )
        };

        let (xa, xb) = if band.is_empty() && zhi > zlo {
            steepest(s).unwrap_or((xa, xb))
        } else {
            (xa, xb)
        };
        let w = (xb - xa).max(h);
        (xa - 0.5 * w, xb + 0.5 * w)
    } else {
        (x.0, x.1)
    };
    let z_range = if z.0.is_nan() || z.1.is_nan() {
        (zhi, zhi + 2.0 * h)
    } else {
        (z.0, z.1)
    };
    (
        geom::linspace(x_range.0, x_range.1, x.2),
        geom::linspace(z_range.0, z_range.1, z.2),
    )
}

fn steepest(s: &Section) -> Option<(f64, f64)> {
    let mut best: Option<(f64, (f64, f64))> = None;
    for w in s.ground.windows(2) {
        let dz = (w[1].1 - w[0].1).abs();
        let dx = w[1].0 - w[0].0;
        let slope = if dx == 0.0 { f64::INFINITY } else { dz / dx };
        if dz > 0.0 && best.is_none_or(|(b, _)| slope > b) {
            best = Some((slope, (w[0].0, w[1].0)));
        }
    }
    best.map(|b| b.1)
}

pub fn radii_at(s: &Section, xc: f64, zc: f64, radii: &Radii) -> Vec<f64> {
    match *radii {
        Radii::Auto { count } => {
            let g = &s.ground;
            let c = (xc, zc);
            let r_min = g
                .windows(2)
                .map(|w| geom::point_segment_distance(c, w[0], w[1]))
                .fold(f64::INFINITY, f64::min);
            let d = |p: P2| ((p.0 - xc).powi(2) + (p.1 - zc).powi(2)).sqrt();
            let r_max = d(g[0]).min(d(g[g.len() - 1]));
            if r_max.is_nan() || r_max <= r_min || count == 0 {
                return Vec::new();
            }
            (1..=count)
                .map(|i| r_min + (r_max - r_min) * f64::from(i) / f64::from(count))
                .collect()
        }
        Radii::Tangent { z1, z2, count } => geom::linspace(z1, z2, count)
            .into_iter()
            .map(|z| zc - z)
            .filter(|r| *r > 0.0)
            .collect(),
        Radii::Through { x, z } => {
            let r = ((x - xc).powi(2) + (z - zc).powi(2)).sqrt();
            if r > 0.0 {
                vec![r]
            } else {
                Vec::new()
            }
        }
        Radii::Range { r1, r2, count } => geom::linspace(r1, r2, count),
    }
}

fn refine_circle(
    ev: &Evaluator,
    method: Method,
    through: Option<P2>,
    steps0: (f64, f64, f64),
    acc: &mut Acc,
) {
    let Some((mut f, Surface::Circle { xc, zc, r })) = acc.best.clone() else {
        return;
    };
    let dr0 = steps0.2;
    let (mut cur, mut step) = ((xc, zc, r), (steps0.0, steps0.1, dr0));
    let floor = 1e-4 * ev.ctx.section.scale();
    let mut evals = 0;
    while step
        .0
        .max(step.1)
        .max(if through.is_some() { 0.0 } else { step.2 })
        > floor
        && evals < 400
    {
        let mut moves = vec![
            (cur.0 + step.0, cur.1, cur.2),
            (cur.0 - step.0, cur.1, cur.2),
            (cur.0, cur.1 + step.1, cur.2),
            (cur.0, cur.1 - step.1, cur.2),
        ];
        if through.is_none() {
            moves.push((cur.0, cur.1, cur.2 + step.2));
            moves.push((cur.0, cur.1, cur.2 - step.2));
        }
        let mut best_move: Option<(f64, (f64, f64, f64))> = None;
        for mv in moves {
            let rr = match through {
                Some((px, pz)) => ((px - mv.0).powi(2) + (pz - mv.1).powi(2)).sqrt(),
                None => mv.2,
            };
            if rr <= 0.0 {
                continue;
            }
            let s = Surface::Circle {
                xc: mv.0,
                zc: mv.1,
                r: rr,
            };
            let o = ev.evaluate(&s, &[method])[0];
            evals += 1;
            acc.record(s, o);
            if let Some(fs) = o.flatten() {
                if fs < f && best_move.is_none_or(|(b, _)| fs < b) {
                    best_move = Some((fs, (mv.0, mv.1, rr)));
                }
            }
        }
        match best_move {
            Some((fs, mv)) => {
                f = fs;
                cur = mv;
            }
            None => step = (0.5 * step.0, 0.5 * step.1, 0.5 * step.2),
        }
    }
}
