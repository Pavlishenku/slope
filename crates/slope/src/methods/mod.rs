use crate::geom::P2;
use crate::model::{InterSliceFunction, Method};
use crate::slicing::{motion_moment, Slice};

pub mod bishop;
pub mod fellenius;
pub mod fellenius_modified;
pub mod gle;
pub mod janbu;
pub mod nonlinear;
pub mod perturbations;

#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    pub slices: &'a [Slice],

    pub direction: f64,

    pub axis: P2,

    pub kh: f64,

    pub kv: f64,

    pub function: InterSliceFunction,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Solution {
    pub fs: f64,
    pub iterations: u32,

    pub lambda: Option<f64>,

    pub normal: Vec<f64>,

    pub e: Vec<f64>,
    pub x: Vec<f64>,

    pub n_tension: u32,

    pub thrust: Vec<f64>,

    pub janbu_f0: Option<f64>,

    pub nonlinear: Option<NonlinearInfo>,

    pub perturbation: Option<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NonlinearInfo {
    pub strength: Vec<(f64, f64)>,

    pub iterations: u32,

    pub n_floor: u32,
    pub n_cutoff: u32,

    pub n_bases: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    NoDriving,

    NotConverged,

    Inadmissible,

    NonPhysical,

    NoLambda,

    BaseTension,

    InterSliceForce,

    StrengthNotConverged,

    Singular,
}

impl Failure {
    pub fn message(self) -> &'static str {
        match self {
            Failure::NoDriving => "no driving moment",
            Failure::NotConverged => "the iteration did not converge",
            Failure::Inadmissible => {
                "slice coefficient m_alpha below 0.2 on a frictional slice (Whitman & Bailey 1967)"
            }
            Failure::NonPhysical => "non-physical factor of safety",
            Failure::NoLambda => {
                "no interslice scaling lambda satisfies both force and moment equilibrium"
            }
            Failure::BaseTension => "more than half of the slice bases in tension at the solution",
            Failure::InterSliceForce => {
                "an interslice force larger than the total applied load at the solution"
            }
            Failure::StrengthNotConverged => {
                "the iteration of the nonlinear base strengths did not converge"
            }
            Failure::Singular => {
                "the perturbation system has no admissible solution (singular or no real root)"
            }
        }
    }
}

pub fn implemented(method: Method) -> bool {
    matches!(
        method,
        Method::Fellenius
            | Method::Bishop
            | Method::Janbu
            | Method::Spencer
            | Method::MorgensternPrice
            | Method::FelleniusModified
            | Method::Perturbations
    )
}

pub fn solve(method: Method, input: &Input) -> Result<Solution, Failure> {
    if input.slices.iter().any(|s| s.envelope.is_some()) {
        return nonlinear::solve(method, input);
    }
    solve_linear(method, input)
}

pub fn solve_linear(method: Method, input: &Input) -> Result<Solution, Failure> {
    match method {
        Method::FelleniusModified => fellenius_modified::solve(input),
        Method::Perturbations => perturbations::solve(input),
        Method::Fellenius => fellenius::solve(input),
        Method::Bishop => bishop::solve(input),
        Method::Janbu => janbu::solve(input),
        Method::Spencer => gle::solve(input, gle::Function::Constant),
        Method::MorgensternPrice => gle::solve(
            input,
            match input.function {
                InterSliceFunction::Constant => gle::Function::Constant,
                InterSliceFunction::HalfSine => gle::Function::HalfSine,
            },
        ),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Statics {
    pub fx: f64,
    pub fz: f64,

    pub moment: f64,

    pub r: f64,

    pub f: f64,
    pub sin_a: f64,
    pub cos_a: f64,
}

pub fn statics(input: &Input) -> Vec<Statics> {
    let (o, d) = (input.axis, input.direction);
    input
        .slices
        .iter()
        .map(|s| {
            let body = crate::slicing::PointForce {
                fx: d * input.kh * s.weight,
                fz: -s.weight * (1.0 + input.kv),
                x: s.x_g,
                z: s.z_g,
            };
            let mut fx = body.fx;
            let mut fz = body.fz;
            let mut m = motion_moment(&body, o, d);
            for f in &s.forces {
                fx += f.fx;
                fz += f.fz;
                m += motion_moment(f, o, d);
            }
            if !s.undrained {
                m += d * s.u * s.base_length * s.u_shift;
            }
            let (sin_a, cos_a) = s.alpha.sin_cos();
            let b = s.base_mid();
            Statics {
                fx,
                fz,
                moment: m,
                r: (b.0 - o.0) * sin_a - (b.1 - o.1) * cos_a,
                f: d * ((b.0 - o.0) * cos_a + (b.1 - o.1) * sin_a),
                sin_a,
                cos_a,
            }
        })
        .collect()
}

pub fn resistance(s: &Slice, normal: f64) -> (f64, bool) {
    if s.undrained {
        return (s.c * s.base_length, normal < 0.0);
    }
    let np = normal - s.u * s.base_length;
    (s.c * s.base_length + np * s.tan_phi, np < 0.0)
}

pub fn interslice_e(input: &Input, st: &[Statics], normal: &[f64], fs: f64) -> Vec<f64> {
    let mut e = Vec::with_capacity(st.len());
    let mut left = 0.0;
    for ((s, q), n) in input.slices.iter().zip(st).zip(normal) {
        let shear = resistance(s, *n).0 / fs;
        let right = left + q.fx - n * q.sin_a - shear * input.direction * q.cos_a;
        e.push(right);
        left = right;
    }
    e
}

pub(crate) fn fixed_point(
    g: impl Fn(f64) -> Option<f64>,
    seed: f64,
    tol: f64,
) -> Option<(f64, u32)> {
    let mut evals = 0u32;
    let mut f = seed;
    for _ in 0..50 {
        evals += 1;
        let Some(next) = g(f) else {
            break;
        };
        if (next - f).abs() <= tol * next {
            return Some((next, evals));
        }
        f = next;
    }

    let r = |f: f64| g(f).map(|v| v - f);
    let pts: Vec<(i32, f64, Option<f64>)> = (-24..=24)
        .map(|k| {
            let f = seed * 2f64.powf(f64::from(k) / 4.0);
            (k, f, r(f))
        })
        .collect();
    evals += pts.len() as u32;

    type Bracket = (i32, (f64, f64), (f64, f64));
    let mut best: Option<Bracket> = None;
    for w in pts.windows(2) {
        if let ((ka, fa, Some(ra)), (kb, fb, Some(rb))) = (w[0], w[1]) {
            if ra == 0.0 {
                return Some((fa, evals));
            }
            if ra.signum() != rb.signum() {
                let dist = ka.abs().min(kb.abs());
                if best.is_none_or(|(b, _, _)| dist < b) {
                    best = Some((dist, (fa, ra), (fb, rb)));
                }
            }
        }
    }
    let (_, (mut a, mut ra), (mut b, mut rb)) = best?;
    let mut side = 0i32;
    for _ in 0..200 {
        let c = (a * rb - b * ra) / (rb - ra);
        evals += 1;
        let rc = r(c)?;
        if rc.abs() <= tol * c || (b - a).abs() <= tol * c {
            return Some((c, evals));
        }
        if rc.signum() == rb.signum() {
            b = c;
            rb = rc;
            if side == 1 {
                ra *= 0.5;
            }
            side = 1;
        } else {
            a = c;
            ra = rc;
            if side == -1 {
                rb *= 0.5;
            }
            side = -1;
        }
    }
    None
}

pub(crate) fn brent(
    mut g: impl FnMut(f64) -> Option<f64>,
    a: f64,
    b: f64,
    fa: f64,
    fb: f64,
    xtol: f64,
    max_iter: u32,
) -> Option<(f64, f64)> {
    let (mut a, mut b, mut fa, mut fb) = (a, b, fa, fb);
    if fa == 0.0 {
        return Some((a, 0.0));
    }
    if fb == 0.0 {
        return Some((b, 0.0));
    }
    let (mut c, mut fc) = (a, fa);
    let mut d = b - a;
    let mut e = d;
    for _ in 0..max_iter {
        if (fb > 0.0) == (fc > 0.0) {
            c = a;
            fc = fa;
            d = b - a;
            e = d;
        }
        if fc.abs() < fb.abs() {
            a = b;
            b = c;
            c = a;
            fa = fb;
            fb = fc;
            fc = fa;
        }
        let tol = 2.0 * f64::EPSILON * b.abs() + 0.5 * xtol;
        let m = 0.5 * (c - b);
        if m.abs() <= tol || fb == 0.0 {
            return Some((b, fb));
        }
        if e.abs() >= tol && fa.abs() > fb.abs() {
            let s = fb / fa;
            let (mut p, mut q) = if a == c {
                (2.0 * m * s, 1.0 - s)
            } else {
                let qq = fa / fc;
                let r = fb / fc;
                (
                    s * (2.0 * m * qq * (qq - r) - (b - a) * (r - 1.0)),
                    (qq - 1.0) * (r - 1.0) * (s - 1.0),
                )
            };
            if p > 0.0 {
                q = -q;
            } else {
                p = -p;
            }
            if 2.0 * p < (3.0 * m * q - (tol * q).abs()).min((e * q).abs()) {
                e = d;
                d = p / q;
            } else {
                d = m;
                e = m;
            }
        } else {
            d = m;
            e = m;
        }
        a = b;
        fa = fb;
        b += if d.abs() > tol { d } else { tol.copysign(m) };
        fb = g(b)?;
    }
    Some((b, fb))
}
