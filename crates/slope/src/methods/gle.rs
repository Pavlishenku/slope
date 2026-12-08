use super::{brent, statics, Failure, Input, Solution, Statics};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Constant,

    HalfSine,
}

pub const M_MIN: f64 = 0.2;

pub const MAX_TENSION_FRACTION: f64 = 0.5;

pub const THRUST_OUTSIDE_FRACTION: f64 = 0.65;

pub fn lambda_range() -> (f64, f64) {
    ((-10f64).to_radians().tan(), 80f64.to_radians().tan())
}
const LAMBDA_STEP: f64 = 0.1;
const F_MIN: f64 = 1e-3;
const F_MAX: f64 = 1e3;
const F_GRID: usize = 32;
const TOL_FORCE: f64 = 1e-9;
const TOL_LAMBDA: f64 = 1e-12;
const RESIDUAL: f64 = 1e-6;

struct March {
    normal: Vec<f64>,

    res: Vec<f64>,
    e: Vec<f64>,
    x: Vec<f64>,

    m_frict: f64,
    m_all: f64,

    n_tension: u32,

    rf: f64,
    rm: f64,
}

struct Problem<'a> {
    input: &'a Input<'a>,
    st: Vec<Statics>,

    fr: Vec<f64>,

    p: f64,
    pl: f64,
}

impl<'a> Problem<'a> {
    fn new(input: &'a Input<'a>, function: Function) -> Option<Problem<'a>> {
        let st = statics(input);
        let n = st.len();
        if n == 0 {
            return None;
        }
        let x0 = input.slices[0].x_left;
        let x1 = input.slices[n - 1].x_right;
        let fr = input
            .slices
            .iter()
            .map(|s| match function {
                Function::Constant => 1.0,
                Function::HalfSine => (std::f64::consts::PI * (s.x_right - x0) / (x1 - x0)).sin(),
            })
            .collect();
        let p: f64 = st.iter().map(|q| q.fx.hypot(q.fz)).sum::<f64>().max(1e-300);
        let arm = st.iter().map(|q| q.r.abs()).fold((x1 - x0).abs(), f64::max);
        Some(Problem {
            input,
            st,
            fr,
            p,
            pl: p * arm.max(1e-300),
        })
    }

    fn march(&self, f: f64, lambda: f64) -> March {
        let d = self.input.direction;
        let n = self.st.len();
        let mut out = March {
            normal: Vec::with_capacity(n),
            res: Vec::with_capacity(n),
            e: Vec::with_capacity(n),
            x: Vec::with_capacity(n),
            m_frict: f64::INFINITY,
            m_all: f64::INFINITY,
            n_tension: 0,
            rf: 0.0,
            rm: 0.0,
        };
        let (mut el, mut xl) = (0.0, 0.0);
        for ((s, q), fr) in self.input.slices.iter().zip(&self.st).zip(&self.fr) {
            let kappa = -d * lambda * fr;
            let (sa, ca) = (q.sin_a, q.cos_a);
            let l = s.base_length;
            let (a, b) = if s.undrained {
                (s.c * l / f, 0.0)
            } else {
                ((s.c * l - s.u * l * s.tan_phi) / f, s.tan_phi / f)
            };
            let m = ca - d * b * sa + kappa * (sa + d * b * ca);
            let rhs = kappa * (el + q.fx - d * ca * a) - (xl + q.fz - d * sa * a);
            let nn = rhs / m;
            if !s.undrained && s.tan_phi > 0.0 {
                out.m_frict = out.m_frict.min(m);
            }
            out.m_all = out.m_all.min(m);
            let tension = if s.undrained {
                nn < 0.0
            } else {
                nn - s.u * l < 0.0
            };
            out.n_tension += u32::from(tension);
            let shear = a + b * nn;
            let er = el + q.fx - nn * sa - shear * d * ca;
            let xr = kappa * er;
            out.rm += q.moment + nn * q.f - shear * q.r;
            out.normal.push(nn);
            out.res.push(shear * f);
            out.e.push(er);
            out.x.push(xr);
            el = er;
            xl = xr;
        }
        out.rf = el;
        out
    }

    fn band(&self, lambda: f64) -> Option<(f64, f64)> {
        let d = self.input.direction;
        let (mut lo, mut hi) = (F_MIN, F_MAX);
        for ((s, q), fr) in self.input.slices.iter().zip(&self.st).zip(&self.fr) {
            let kappa = -d * lambda * fr;
            let a = q.cos_a + kappa * q.sin_a;
            let tp = if s.undrained { 0.0 } else { s.tan_phi };
            let b = d * tp * (kappa * q.cos_a - q.sin_a);

            if a > 0.0 {
                if b < 0.0 {
                    lo = lo.max(-b / a);
                }
            } else if a < 0.0 {
                if b > 0.0 {
                    hi = hi.min(-b / a);
                } else {
                    return None;
                }
            } else if b <= 0.0 {
                return None;
            }
        }

        let (lo, hi) = (lo * (1.0 + 1e-9), hi * (1.0 - 1e-9));
        (hi > lo).then_some((lo, hi))
    }

    fn rf(&self, f: f64, lambda: f64, band: (f64, f64)) -> Option<f64> {
        if !(f >= band.0 && f <= band.1) {
            return None;
        }
        let r = self.march(f, lambda).rf;
        r.is_finite().then_some(r)
    }

    fn force_root(&self, lambda: f64, seed: f64) -> Option<f64> {
        let band = self.band(lambda)?;
        let tol = TOL_FORCE * self.p;
        let inside = |f: f64| f > band.0 && f < band.1;

        let mut a = seed.clamp(band.0, band.1);
        let mut b = if inside(a * 1.01) { a * 1.01 } else { a * 0.99 };
        if let (Some(mut fa), Some(mut fb)) = (self.rf(a, lambda, band), self.rf(b, lambda, band)) {
            for _ in 0..50 {
                if fb.abs() <= tol {
                    return Some(b);
                }
                if fb == fa {
                    break;
                }
                let c = b - fb * (b - a) / (fb - fa);
                if !inside(c) {
                    break;
                }
                let Some(fc) = self.rf(c, lambda, band) else {
                    break;
                };
                (a, fa, b, fb) = (b, fb, c, fc);
            }
        }

        let ratio = (band.1 / band.0).powf(1.0 / (F_GRID - 1) as f64);
        let mut best: Option<(f64, f64)> = None;
        let mut prev: Option<(f64, f64)> = None;
        for k in 0..F_GRID {
            let f = if k + 1 == F_GRID {
                band.1
            } else {
                band.0 * ratio.powi(k as i32)
            };
            let g = self.rf(f, lambda, band);
            if let (Some((fp, gp)), Some(g)) = (prev, g) {
                if (gp <= 0.0) != (g <= 0.0) || gp == 0.0 {
                    let root = brent(|x| self.rf(x, lambda, band), fp, f, gp, g, 1e-15 * f, 200);
                    if let Some((r, gr)) = root {
                        if gr.abs() <= RESIDUAL * self.p {
                            let key = (r / seed).ln().abs();
                            if best.is_none_or(|(k0, _)| key < k0) {
                                best = Some((key, r));
                            }
                        }
                    }
                }
            }
            prev = g.map(|g| (f, g));
        }
        best.map(|b| b.1)
    }

    fn h(&self, lambda: f64, seed: f64) -> Option<(f64, f64)> {
        let f = self.force_root(lambda, seed)?;
        let h = self.march(f, lambda).rm / self.pl;
        h.is_finite().then_some((h, f))
    }

    fn admit(&self, f: f64, lambda: f64) -> Result<March, Failure> {
        if !(f.is_finite() && f > 0.0) {
            return Err(Failure::NonPhysical);
        }
        let mk = self.march(f, lambda);
        if !(mk.rf.abs() <= RESIDUAL * self.p && mk.rm.abs() <= RESIDUAL * self.pl) {
            return Err(Failure::NoLambda);
        }
        if mk.m_all <= 0.0 || mk.m_frict < M_MIN {
            return Err(Failure::Inadmissible);
        }
        if f64::from(mk.n_tension) > MAX_TENSION_FRACTION * self.st.len() as f64 {
            return Err(Failure::BaseTension);
        }
        let z_max =
            mk.e.iter()
                .zip(&mk.x)
                .map(|(e, x)| e.hypot(*x))
                .fold(0.0, f64::max);
        if z_max > self.p {
            return Err(Failure::InterSliceForce);
        }
        Ok(mk)
    }
}

fn side_grid(limit: f64) -> Vec<f64> {
    let mut v = vec![0.0];
    let n = (limit.abs() / LAMBDA_STEP).floor() as i32;
    for k in 1..=n {
        let l = f64::from(k) * LAMBDA_STEP;
        if l < limit.abs() - 1e-12 {
            v.push(l.copysign(limit));
        }
    }
    v.push(limit);
    v
}

type Cached = Option<Option<(f64, f64)>>;

pub fn solve(input: &Input, function: Function) -> Result<Solution, Failure> {
    let p = Problem::new(input, function).ok_or(Failure::NonPhysical)?;
    let seed = super::fellenius::solve(input).map(|s| s.fs).unwrap_or(1.0);
    let seed = if seed.is_finite() && seed > 0.0 {
        seed
    } else {
        1.0
    };
    let (lmin, lmax) = lambda_range();
    let sides = [side_grid(lmax), side_grid(lmin)];

    let mut cache: [Vec<Cached>; 2] = [vec![None; sides[0].len()], vec![None; sides[1].len()]];
    let evals = std::cell::Cell::new(0u32);
    let eval_point = |side: usize, k: usize, cache: &mut [Vec<Cached>; 2]| {
        if let Some(v) = cache[side][k] {
            return v;
        }

        let s = (0..k)
            .rev()
            .find_map(|j| cache[side][j].flatten().map(|v| v.1))
            .or_else(|| cache[1 - side][0].flatten().map(|v| v.1))
            .unwrap_or(seed);
        evals.set(evals.get() + 1);
        let v = p.h(sides[side][k], s);
        cache[side][k] = Some(v);
        if k == 0 {
            cache[1 - side][0] = Some(v);
        }
        v
    };

    let mut intervals: Vec<(usize, usize)> = Vec::new();
    for (side, g) in sides.iter().enumerate() {
        for k in 0..g.len() - 1 {
            intervals.push((side, k));
        }
    }
    intervals.sort_by(|a, b| {
        sides[a.0][a.1]
            .abs()
            .total_cmp(&sides[b.0][b.1].abs())
            .then(a.0.cmp(&b.0))
    });

    let mut best: Option<(f64, f64, f64, March)> = None;
    let mut rejected: Option<(f64, Failure)> = None;
    for (side, k) in intervals {
        let inner = sides[side][k];
        if best.as_ref().is_some_and(|b| inner.abs() >= b.0) {
            break;
        }
        let Some((ha, fa)) = eval_point(side, k, &mut cache) else {
            continue;
        };
        let Some((hb, _)) = eval_point(side, k + 1, &mut cache) else {
            continue;
        };
        if (ha > 0.0) == (hb > 0.0) && ha != 0.0 && hb != 0.0 {
            continue;
        }
        let (la, lb) = (inner, sides[side][k + 1]);
        let mut f_last = fa;
        let root = brent(
            |l| {
                evals.set(evals.get() + 1);
                let (h, f) = p.h(l, f_last)?;
                f_last = f;
                Some(h)
            },
            la,
            lb,
            ha,
            hb,
            TOL_LAMBDA,
            200,
        );
        let Some((lambda, _)) = root else {
            continue;
        };
        let Some(f) = p.force_root(lambda, f_last) else {
            continue;
        };
        match p.admit(f, lambda) {
            Ok(mk) => {
                let key = (lambda.abs(), lambda);
                if best
                    .as_ref()
                    .is_none_or(|b| key.0.total_cmp(&b.0).then(key.1.total_cmp(&b.1)).is_lt())
                {
                    best = Some((lambda.abs(), lambda, f, mk));
                }
            }
            Err(why) => {
                if rejected.is_none_or(|r| lambda.abs() < r.0) {
                    rejected = Some((lambda.abs(), why));
                }
            }
        }
    }
    let Some((_, lambda, f, mk)) = best else {
        return Err(rejected.map_or(Failure::NoLambda, |r| r.1));
    };
    let w_abs: f64 = input
        .slices
        .iter()
        .map(|s| s.weight.abs())
        .sum::<f64>()
        .max(1e-300);
    let thrust = thrust_line(&p, &mk, w_abs);
    Ok(Solution {
        fs: f,
        iterations: evals.get(),
        lambda: Some(lambda),
        normal: mk.normal,
        e: mk.e,
        x: mk.x,
        n_tension: mk.n_tension,
        thrust,
        janbu_f0: None,
        nonlinear: None,
        perturbation: None,
    })
}

fn thrust_line(p: &Problem, mk: &March, w_abs: f64) -> Vec<f64> {
    let d = p.input.direction;
    let o = p.input.axis;
    let n = p.st.len();
    let mut out = vec![f64::NAN; n];
    let (mut el, mut xl, mut zl) = (0.0, 0.0, 0.0);
    for (i, (s, q)) in p.input.slices.iter().zip(&p.st).enumerate() {
        let b = s.base_mid();

        let m_b = d * q.moment - ((b.0 - o.0) * q.fz - (b.1 - o.1) * q.fx);
        let (er, xr) = (mk.e[i], mk.x[i]);
        let rhs = el * (zl - b.1) - (s.x_left - b.0) * xl + (s.x_right - b.0) * xr - m_b;
        let zr = if i + 1 < n && er.abs() > 1e-9 * w_abs {
            b.1 + rhs / er
        } else {
            f64::NAN
        };
        out[i] = zr;

        zl = if zr.is_nan() { b.1 } else { zr };
        el = er;
        xl = xr;
    }
    out
}

fn update(p: &Problem, lambda: f64, f: f64, moment: bool) -> Option<f64> {
    let d = p.input.direction;
    let mk = p.march(f, lambda);
    let (mut num, mut den) = (0.0, 0.0);
    for (i, q) in p.st.iter().enumerate() {
        if moment {
            num += mk.res[i] * q.r;
            den += q.moment + mk.normal[i] * q.f;
        } else {
            num += mk.res[i] * q.cos_a;
            den += q.fx - mk.normal[i] * q.sin_a;
        }
    }
    if !moment {
        den *= d;
    }
    if !(den.is_finite() && den > 0.0) {
        return None;
    }
    let next = num / den;
    (next.is_finite() && next > 0.0).then_some(next)
}

pub fn factors_at(input: &Input, function: Function, lambda: f64) -> Option<(f64, f64)> {
    let p = Problem::new(input, function)?;
    let seed = super::fellenius::solve(input).map(|s| s.fs).unwrap_or(1.0);
    let fm = super::fixed_point(|f| update(&p, lambda, f, true), seed, 1e-11)?.0;
    let ff = super::fixed_point(|f| update(&p, lambda, f, false), fm, 1e-11)?.0;
    Some((fm, ff))
}

pub fn moment_residual_at(input: &Input, function: Function, lambda: f64) -> Option<(f64, f64)> {
    let p = Problem::new(input, function)?;
    let seed = super::fellenius::solve(input).map(|s| s.fs).unwrap_or(1.0);
    p.h(lambda, seed)
}
