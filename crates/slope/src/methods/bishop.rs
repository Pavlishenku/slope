use super::{interslice_e, resistance, statics, Failure, Input, Solution, Statics};

pub const M_ALPHA_MIN: f64 = 0.2;
const TOL: f64 = 1e-9;
const MAX_ITER: u32 = 200;

pub(super) fn normals(input: &Input, st: &[Statics], f: f64, out: &mut Vec<f64>) -> f64 {
    let d = input.direction;
    out.clear();
    let mut m_min = f64::INFINITY;
    for (s, q) in input.slices.iter().zip(st) {
        let sin_t = -d * q.sin_a;
        let cos_t = q.cos_a;
        let v = -q.fz;
        let n = if s.undrained {
            (v - sin_t * s.c * s.base_length / f) / cos_t
        } else {
            let m = cos_t + sin_t * s.tan_phi / f;
            if s.tan_phi > 0.0 {
                m_min = m_min.min(m);
            }
            (v - sin_t * (s.c * s.base_length - s.u * s.base_length * s.tan_phi) / f) / m
        };
        out.push(n);
    }
    m_min
}

pub fn solve(input: &Input) -> Result<Solution, Failure> {
    let st = statics(input);
    let normals = |f: f64, out: &mut Vec<f64>| -> f64 { normals(input, &st, f, out) };
    let ratio = |normal: &[f64]| -> (f64, f64, u32) {
        let mut num = 0.0;
        let mut den = 0.0;
        let mut nc = 0;
        for ((s, q), n) in input.slices.iter().zip(&st).zip(normal) {
            let (res, c) = resistance(s, *n);
            nc += u32::from(c);
            num += res * q.r;
            den += q.moment + n * q.f;
        }
        (num, den, nc)
    };

    let seed = super::fellenius::solve(input).map(|s| s.fs).unwrap_or(1.0);
    let mut f = if seed.is_finite() && seed > 0.0 {
        seed
    } else {
        1.0
    };
    let mut normal = Vec::with_capacity(st.len());
    let mut converged = false;
    let mut iterations = 0;
    for it in 1..=MAX_ITER {
        iterations = it;
        normals(f, &mut normal);
        let (num, den, _) = ratio(&normal);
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
    let m_min = normals(f, &mut normal);
    if m_min < M_ALPHA_MIN {
        return Err(Failure::Inadmissible);
    }
    let (_, _, n_tension) = ratio(&normal);
    let e = interslice_e(input, &st, &normal, f);
    Ok(Solution {
        fs: f,
        iterations,
        lambda: None,
        x: vec![0.0; normal.len()],
        e,
        thrust: vec![f64::NAN; normal.len()],
        normal,
        n_tension,
        janbu_f0: None,
        nonlinear: None,
        perturbation: None,
    })
}
