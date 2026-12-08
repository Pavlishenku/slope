use super::{solve_linear, statics, Failure, Input, NonlinearInfo, Solution};
use crate::model::Method;
use crate::strength::Regime;

const TOL_TAU: f64 = 1e-8;
const TOL_F: f64 = 1e-9;
const MAX_ITER: u32 = 120;

pub fn solve(method: Method, input: &Input) -> Result<Solution, Failure> {
    let mut slices = input.slices.to_vec();
    let idx: Vec<usize> = (0..slices.len())
        .filter(|&i| slices[i].envelope.is_some())
        .collect();
    let st = statics(input);
    let mut sigma: Vec<f64> = idx
        .iter()
        .map(|&i| {
            let (s, q) = (&slices[i], &st[i]);
            let n = q.fx * q.sin_a - q.fz * q.cos_a;
            (n - s.u * s.base_length) / s.base_length
        })
        .collect();
    let mut f_prev = f64::NAN;
    for it in 1..=MAX_ITER {
        for (k, &i) in idx.iter().enumerate() {
            let e = slices[i].envelope.expect("nonlinear base");
            let (c, t, _) = e.linearise(sigma[k]);
            slices[i].c = c;
            slices[i].tan_phi = t;
        }
        let sub = Input {
            slices: &slices,
            ..*input
        };
        let mut sol = solve_linear(method, &sub)?;
        let mut err = 0.0f64;
        let mut tau_max = 1.0f64;
        let new: Vec<f64> = idx
            .iter()
            .map(|&i| {
                let s = &slices[i];
                let sn = (sol.normal[i] - s.u * s.base_length) / s.base_length;
                let e = s.envelope.expect("nonlinear base");
                let tau = e.tau(sn);
                tau_max = tau_max.max(tau);
                err = err.max((s.c + sn * s.tan_phi - tau).abs());
                sn
            })
            .collect();
        if !new.iter().all(|v| v.is_finite()) {
            return Err(Failure::NonPhysical);
        }
        let df = (sol.fs - f_prev).abs();
        if err <= TOL_TAU * tau_max && df <= TOL_F * sol.fs {
            let (mut n_floor, mut n_cutoff) = (0, 0);
            for (k, &i) in idx.iter().enumerate() {
                match slices[i]
                    .envelope
                    .expect("nonlinear base")
                    .linearise(new[k])
                    .2
                {
                    Regime::Floor => n_floor += 1,
                    Regime::CutOff => n_cutoff += 1,
                    Regime::Tangent => {}
                }
            }
            sol.nonlinear = Some(NonlinearInfo {
                strength: slices.iter().map(|s| (s.c, s.tan_phi)).collect(),
                iterations: it,
                n_floor,
                n_cutoff,
                n_bases: idx.len() as u32,
            });
            return Ok(sol);
        }
        f_prev = sol.fs;
        let w = if it <= 30 {
            1.0
        } else if it <= 60 {
            0.5
        } else {
            0.25
        };
        for (s, n) in sigma.iter_mut().zip(&new) {
            *s += w * (n - *s);
        }
    }
    Err(Failure::StrengthNotConverged)
}
