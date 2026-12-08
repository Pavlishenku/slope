use super::{brent, resistance, statics, Failure, Input, Solution};

const F_MIN: f64 = 1e-3;
const F_MAX: f64 = 1e3;
const F_GRID: usize = 400;
const RESIDUAL: f64 = 1e-6;

pub const PLANAR_MOMENT: f64 = 1e-3;
const MAX_TENSION_FRACTION: f64 = 0.5;

struct System {
    p: [[f64; 3]; 3],
    q: [[f64; 3]; 3],
}

impl System {
    fn m(&self, f: f64) -> [[f64; 3]; 3] {
        std::array::from_fn(|k| std::array::from_fn(|j| f * self.p[k][j] - self.q[k][j]))
    }
    fn det(&self, f: f64) -> f64 {
        let m = self.m(f);
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }

    fn det_planar(&self, f: f64) -> f64 {
        let m = self.m(f);
        m[0][0] * m[1][2] - m[0][2] * m[1][0]
    }
}

fn roots(g: impl Fn(f64) -> f64, evals: &mut u32) -> Vec<f64> {
    let ratio = (F_MAX / F_MIN).powf(1.0 / (F_GRID - 1) as f64);
    let mut out = Vec::new();
    let mut prev: Option<(f64, f64)> = None;
    for k in 0..F_GRID {
        let f = if k + 1 == F_GRID {
            F_MAX
        } else {
            F_MIN * ratio.powi(k as i32)
        };
        let v = g(f);
        *evals += 1;
        if let Some((fp, vp)) = prev {
            if v.is_finite() && vp.is_finite() && (vp <= 0.0) != (v <= 0.0) {
                if let Some((r, _)) = brent(|x| Some(g(x)), fp, f, vp, v, 1e-14 * f, 200) {
                    out.push(r);
                }
            }
        }
        prev = Some((f, v));
    }
    out
}

pub fn solve(input: &Input) -> Result<Solution, Failure> {
    let st = statics(input);
    let d = input.direction;
    let n = st.len();
    if n == 0 {
        return Err(Failure::NonPhysical);
    }
    let slices = input.slices;
    let x0 = slices[0].x_left;
    let x1 = slices[n - 1].x_right;
    let p_scale: f64 = st.iter().map(|q| q.fx.hypot(q.fz)).sum::<f64>().max(1e-300);
    let arm = st.iter().map(|q| q.r.abs()).fold((x1 - x0).abs(), f64::max);
    let pl = p_scale * arm.max(1e-300);

    let a: Vec<f64> = st.iter().map(|q| -q.fz * q.cos_a).collect();
    let v: Vec<f64> = st.iter().map(|q| -d * q.sin_a / q.cos_a).collect();
    let (cc, tt): (Vec<f64>, Vec<f64>) = slices
        .iter()
        .map(|s| {
            let l = s.base_length;
            if s.undrained {
                (s.c * l, 0.0)
            } else {
                (s.c * l - s.u * l * s.tan_phi, s.tan_phi)
            }
        })
        .unzip();
    let mut sys = System {
        p: [[0.0; 3]; 3],
        q: [[0.0; 3]; 3],
    };
    for (i, qi) in st.iter().enumerate() {
        let rows = [
            (-qi.sin_a / p_scale, d * qi.cos_a / p_scale, qi.fx / p_scale),
            (qi.cos_a / p_scale, d * qi.sin_a / p_scale, qi.fz / p_scale),
            (qi.f / pl, qi.r / pl, qi.moment / pl),
        ];
        let b = a[i] * v[i];
        for (k, (en, es, g)) in rows.iter().enumerate() {
            sys.p[k][0] += a[i] * en;
            sys.p[k][1] += b * en;
            sys.p[k][2] += g;
            sys.q[k][0] += tt[i] * a[i] * es;
            sys.q[k][1] += tt[i] * b * es;
            sys.q[k][2] += cc[i] * es;
        }
    }

    let residuals = |f: f64, lambda: f64, mu: f64| -> (Vec<f64>, f64, f64, f64) {
        let mut normal = Vec::with_capacity(n);
        let (mut rx, mut rz, mut rm) = (0.0, 0.0, 0.0);
        for i in 0..n {
            let q = &st[i];
            let nn = a[i] * (lambda + mu * v[i]);
            let s = (cc[i] + tt[i] * nn) / f;
            rx += q.fx - nn * q.sin_a - s * d * q.cos_a;
            rz += q.fz + nn * q.cos_a - s * d * q.sin_a;
            rm += q.moment + nn * q.f - s * q.r;
            normal.push(nn);
        }
        (normal, rx, rz, rm)
    };
    let a_abs: f64 = a.iter().map(|x| x.abs()).sum::<f64>().max(1e-300);
    let mut evals = 0u32;

    let mut best: Option<(f64, f64, f64, f64, Vec<f64>)> = None;
    let mut consider = |f: f64, lambda: f64, mu: f64, moment_tol: f64| {
        if !(f.is_finite() && lambda.is_finite() && mu.is_finite()) {
            return;
        }
        let (normal, rx, rz, rm) = residuals(f, lambda, mu);
        if !(rx.abs() <= RESIDUAL * p_scale
            && rz.abs() <= RESIDUAL * p_scale
            && rm.abs() <= moment_tol * pl)
        {
            return;
        }
        let pert: f64 = normal
            .iter()
            .zip(&a)
            .map(|(nn, ai)| (nn - ai).abs())
            .sum::<f64>()
            / a_abs;
        if best
            .as_ref()
            .is_none_or(|b| pert.total_cmp(&b.0).then(f.total_cmp(&b.1)).is_lt())
        {
            best = Some((pert, f, lambda, mu, normal));
        }
    };
    let vmin = v.iter().copied().fold(f64::INFINITY, f64::min);
    let vmax = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let vabs = v.iter().map(|x| x.abs()).fold(0.0, f64::max);
    let planar = vmax - vmin <= 1e-9 * (1.0 + vabs);
    if planar {
        for f in roots(|f| sys.det_planar(f), &mut evals) {
            let m = sys.m(f);
            let k = if m[0][0].abs() >= m[1][0].abs() { 0 } else { 1 };
            let lambda = -m[k][2] / m[k][0];
            consider(f, lambda, 0.0, PLANAR_MOMENT);
        }
    } else {
        for f in roots(|f| sys.det(f), &mut evals) {
            let m = sys.m(f);

            let (mut s00, mut s01, mut s11, mut r0, mut r1) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for row in &m {
                s00 += row[0] * row[0];
                s01 += row[0] * row[1];
                s11 += row[1] * row[1];
                r0 -= row[0] * row[2];
                r1 -= row[1] * row[2];
            }
            let det = s00 * s11 - s01 * s01;
            if det.abs() <= 1e-14 * (s00 + s11).powi(2) {
                continue;
            }
            let lambda = (r0 * s11 - r1 * s01) / det;
            let mu = (s00 * r1 - s01 * r0) / det;
            consider(f, lambda, mu, RESIDUAL);
        }
    }
    let Some((_, fs, lambda, mu, normal)) = best else {
        return Err(Failure::Singular);
    };
    let n_tension = slices
        .iter()
        .zip(&normal)
        .filter(|(s, nn)| resistance(s, **nn).1)
        .count() as u32;
    if f64::from(n_tension) > MAX_TENSION_FRACTION * n as f64 {
        return Err(Failure::BaseTension);
    }

    let (mut e, mut x) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut el, mut xl) = (0.0, 0.0);
    for ((s, q), nn) in slices.iter().zip(&st).zip(&normal) {
        let sh = resistance(s, *nn).0 / fs;
        el += q.fx - nn * q.sin_a - sh * d * q.cos_a;
        xl += q.fz + nn * q.cos_a - sh * d * q.sin_a;
        e.push(el);
        x.push(xl);
    }
    Ok(Solution {
        fs,
        iterations: evals,
        lambda: None,
        e,
        x,
        thrust: vec![f64::NAN; n],
        normal,
        n_tension,
        janbu_f0: None,
        nonlinear: None,
        perturbation: Some((lambda, mu)),
    })
}
