use super::{interslice_e, resistance, statics, Failure, Input, Solution};

pub fn normals(input: &Input) -> Vec<f64> {
    let st = statics(input);
    input
        .slices
        .iter()
        .zip(&st)
        .map(|(s, q)| {
            let v = -q.fz;
            if s.undrained {
                v * q.cos_a
            } else {
                (v - s.u * s.width()) * q.cos_a + s.u * s.base_length
            }
        })
        .collect()
}

pub fn solve(input: &Input) -> Result<Solution, Failure> {
    let st = statics(input);
    let normal = normals(input);
    let mut num = 0.0;
    let mut den = 0.0;
    let mut n_tension = 0;
    for ((s, q), n) in input.slices.iter().zip(&st).zip(&normal) {
        let (res, tension) = resistance(s, *n);
        n_tension += u32::from(tension);
        num += res * q.r;
        den += q.moment + n * q.f;
    }
    if den.is_nan() || den <= 0.0 {
        return Err(Failure::NoDriving);
    }
    let fs = num / den;
    if !(fs.is_finite() && fs > 0.0) {
        return Err(Failure::NonPhysical);
    }
    let e = interslice_e(input, &st, &normal, fs);
    Ok(Solution {
        fs,
        iterations: 0,
        lambda: None,
        e,
        x: vec![0.0; normal.len()],
        thrust: vec![f64::NAN; normal.len()],
        normal,
        n_tension,
        janbu_f0: None,
        nonlinear: None,
        perturbation: None,
    })
}
