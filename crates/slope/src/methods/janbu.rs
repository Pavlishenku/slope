use super::bishop::{normals, M_ALPHA_MIN};
use super::{interslice_e, resistance, statics, Failure, Input, Solution};
use crate::geom::P2;
use crate::slicing::Slice;

const TOL: f64 = 1e-9;

pub fn solve(input: &Input) -> Result<Solution, Failure> {
    let mut sol = solve_uncorrected(input)?;
    let n = input.slices.len();
    let (first, last) = (&input.slices[0], &input.slices[n - 1]);
    let (f0, _, _) = correction(
        input.slices,
        (first.x_left, first.z_base_left),
        (last.x_right, last.z_base_right),
    );
    sol.fs *= f0;
    sol.janbu_f0 = Some(f0);
    Ok(sol)
}

pub fn solve_uncorrected(input: &Input) -> Result<Solution, Failure> {
    let st = statics(input);
    let d = input.direction;
    let ratio = |normal: &[f64]| -> (f64, f64) {
        let mut num = 0.0;
        let mut den = 0.0;
        for ((s, q), n) in input.slices.iter().zip(&st).zip(normal) {
            num += resistance(s, *n).0 * q.cos_a;
            den += q.fx - n * q.sin_a;
        }
        (num, d * den)
    };
    let seed = super::fellenius::solve(input).map(|s| s.fs).unwrap_or(1.0);
    let seed = if seed.is_finite() && seed > 0.0 {
        seed
    } else {
        1.0
    };
    let mut normal = Vec::with_capacity(st.len());

    normals(input, &st, seed, &mut normal);
    let (num, den) = ratio(&normal);
    if den.is_nan() || den <= 0.0 {
        return Err(Failure::NoDriving);
    }
    if !((num / den).is_finite() && num / den > 0.0) {
        return Err(Failure::NonPhysical);
    }
    let g = |f: f64| -> Option<f64> {
        let mut n = Vec::with_capacity(st.len());
        normals(input, &st, f, &mut n);
        let (num, den) = ratio(&n);
        let next = num / den;
        (den > 0.0 && next.is_finite() && next > 0.0).then_some(next)
    };
    let (f, iterations) = super::fixed_point(g, seed, TOL).ok_or(Failure::NotConverged)?;
    let m_min = normals(input, &st, f, &mut normal);
    if m_min < M_ALPHA_MIN {
        return Err(Failure::Inadmissible);
    }
    let n_tension = input
        .slices
        .iter()
        .zip(&normal)
        .filter(|(s, n)| resistance(s, **n).1)
        .count() as u32;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoilType {
    CohesionOnly,

    FrictionOnly,

    CohesionFriction,
}

impl SoilType {
    pub fn b1(self) -> f64 {
        match self {
            SoilType::CohesionOnly => 0.69,
            SoilType::FrictionOnly => 0.31,
            SoilType::CohesionFriction => 0.50,
        }
    }
}

pub const DL_MAX: f64 = 1.0 / 2.8;

pub fn correction(slices: &[Slice], entry: P2, exit: P2) -> (f64, f64, SoilType) {
    let (cx, cz) = (exit.0 - entry.0, exit.1 - entry.1);
    let l = (cx * cx + cz * cz).sqrt();
    let mut depth = 0.0f64;
    for s in slices {
        for p in [(s.x_left, s.z_base_left), (s.x_right, s.z_base_right)] {
            let below = ((p.0 - entry.0) * cz - (p.1 - entry.1) * cx) / l;
            depth = depth.max(below * cx.signum());
        }
    }
    let any_c = slices.iter().any(|s| s.c > 0.0);
    let any_phi = slices.iter().any(|s| !s.undrained && s.tan_phi > 0.0);
    let kind = match (any_c, any_phi) {
        (true, false) => SoilType::CohesionOnly,
        (false, true) => SoilType::FrictionOnly,
        _ => SoilType::CohesionFriction,
    };
    let r = if l > 0.0 { depth / l } else { 0.0 };
    let rc = r.min(DL_MAX);
    (1.0 + kind.b1() * (rc - 1.4 * rc * rc), r, kind)
}
