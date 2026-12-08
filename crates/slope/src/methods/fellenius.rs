use super::{resistance, statics, Failure, Input, Solution};

pub fn solve(input: &Input) -> Result<Solution, Failure> {
    let st = statics(input);
    let mut num = 0.0;
    let mut den = 0.0;
    let mut normal = Vec::with_capacity(st.len());
    let mut n_tension = 0;
    for (s, q) in input.slices.iter().zip(&st) {
        let n = q.fx * q.sin_a - q.fz * q.cos_a;
        let (res, tension) = resistance(s, n);
        n_tension += u32::from(tension);
        num += res * q.r;
        den += q.moment + n * q.f;
        normal.push(n);
    }
    if den.is_nan() || den <= 0.0 {
        return Err(Failure::NoDriving);
    }
    let fs = num / den;
    if !(fs.is_finite() && fs > 0.0) {
        return Err(Failure::NonPhysical);
    }
    Ok(Solution {
        fs,
        iterations: 0,
        lambda: None,
        e: vec![0.0; normal.len()],
        x: vec![0.0; normal.len()],
        thrust: vec![f64::NAN; normal.len()],
        normal,
        n_tension,
        janbu_f0: None,
        nonlinear: None,
        perturbation: None,
    })
}
