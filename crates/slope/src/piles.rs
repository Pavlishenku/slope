use std::f64::consts::{FRAC_PI_4, FRAC_PI_8};

use crate::geom;
use crate::model::Strength;
use crate::results::{PileForce, PileLimit};
use crate::slicing::{gauss2, Context};
use crate::strength::{anisotropic, anisotropic_undrained, Envelope};

const TAN_PHI_MIN: f64 = 1e-7;

pub fn ito_matsui_terms(c: f64, phi: f64, d1: f64, d2: f64) -> (f64, f64) {
    let t = phi.tan();
    if t < TAN_PHI_MIN {
        let a =
            c * (d1 * (3.0 * (d1 / d2).ln() + (d1 - d2) / d2 * FRAC_PI_8.tan()) - 2.0 * (d1 - d2));
        return (a, d1 - d2);
    }
    let n = (FRAC_PI_4 + 0.5 * phi).tan().powi(2);
    let sn = n.sqrt();
    let e = sn * t + n - 1.0;
    let aa = d1 * (d1 / d2).powf(e);
    let bb = (2.0 * t + 2.0 * sn + 1.0 / sn) / e;
    let k = (d1 - d2) / d2 * n * t * (FRAC_PI_8 + 0.25 * phi).tan();
    let a = c * aa * ((k.exp_m1() - 2.0 * sn * t) / (n * t) + bb) - c * (d1 * bb - 2.0 * d2 / sn);
    let b = (aa * k.exp() - d2) / n;
    (a, b)
}

pub fn ito_matsui(c: f64, phi: f64, sigma_v: f64, d1: f64, d2: f64) -> f64 {
    let (a, b) = ito_matsui_terms(c, phi, d1, d2);
    (a + b * sigma_v).max(0.0)
}

pub fn soil_pressure_force(
    ctx: &Context,
    x: f64,
    z_top: f64,
    z_slip: f64,
    d1: f64,
    d2: f64,
    mobilization: f64,
) -> (f64, f64) {
    if z_top <= z_slip {
        return (0.0, 0.0);
    }
    let section = ctx.section;
    let cond = &ctx.cond;
    let f = &ctx.factors;
    let mut br = vec![z_slip, z_top];
    for p in section.column(x) {
        br.extend([p.z_lo, p.z_hi]);
    }
    for line in &cond.lines {
        if let Some(h) = geom::head_at(line, x) {
            br.push(h);
        }
    }
    if let Some(g) = section.ground_z(x) {
        br.push(g);
    }
    br.retain(|z| *z >= z_slip && *z <= z_top);
    geom::sort_dedup(&mut br, 1e-12 * section.scale());
    let integrand = |z: f64| -> f64 {
        let Some(k) = section.region_at(x, z) else {
            return 0.0;
        };
        let soil_idx = section.regions[k].soil;
        let sv = f.gamma_gamma * cond.column_weight(section, x, z).0
            + cond.gamma_w * cond.ponded_depth(section, x);
        let (c, phi, sigma) = match section.soils[soil_idx].strength {
            Strength::MohrCoulomb { c, phi } => (
                c / (f.gamma_c * mobilization),
                (phi.tan() / (f.gamma_phi * mobilization)).atan(),
                (sv - cond.pore_pressure(section, soil_idx, x, z)).max(0.0),
            ),
            Strength::Undrained {
                cu,
                gradient,
                z_ref,
            } => (
                (cu + gradient * (z_ref - z).max(0.0)) / (f.gamma_cu * mobilization),
                0.0,
                sv,
            ),

            Strength::PowerLaw { .. } | Strength::HoekBrown { .. } => {
                let sigma = (sv - cond.pore_pressure(section, soil_idx, x, z)).max(0.0);
                let env = Envelope::of(&section.soils[soil_idx].strength).expect("an envelope law");
                let (c, k, _) = env.linearise(sigma);
                let div = f.gamma_phi * mobilization;
                (c / div, (k / div).atan(), sigma)
            }

            Strength::Anisotropic { .. } | Strength::AnisotropicTable { .. } => {
                let st = &section.soils[soil_idx].strength;
                let (c, phi) = anisotropic(st, 0.0).expect("an anisotropic law");
                if anisotropic_undrained(st) {
                    (c / (f.gamma_cu * mobilization), 0.0, sv)
                } else {
                    (
                        c / (f.gamma_c * mobilization),
                        (phi.tan() / (f.gamma_phi * mobilization)).atan(),
                        (sv - cond.pore_pressure(section, soil_idx, x, z)).max(0.0),
                    )
                }
            }
        };
        ito_matsui(c, phi, sigma, d1, d2)
    };
    let (mut q, mut m) = (0.0, 0.0);
    for w in br.windows(2) {
        for i in 0..8 {
            let lo = w[0] + (w[1] - w[0]) * f64::from(i) / 8.0;
            let hi = w[0] + (w[1] - w[0]) * f64::from(i + 1) / 8.0;
            q += gauss2(lo, hi, integrand);
            m += gauss2(lo, hi, |z| integrand(z) * (z - z_slip));
        }
    }
    (q, m)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PileRow {
    pub x: f64,
    pub head: f64,
    pub z_slip: f64,

    pub spacing: f64,
    pub d2: f64,

    pub shear: Option<f64>,

    pub moment: Option<f64>,

    pub mobilized: bool,

    pub direction: f64,
}

pub fn row_force(ctx: &Context, row: &PileRow, f: f64) -> PileForce {
    let mobilization = if row.mobilized { f } else { 1.0 };
    let (q, m) = soil_pressure_force(
        ctx,
        row.x,
        row.head,
        row.z_slip,
        row.spacing,
        row.d2,
        mobilization,
    );
    let mut r = q;
    let mut limit = PileLimit::SoilPressure;
    if let Some(mr) = row.moment {
        if m > mr && m > 0.0 {
            r = q * mr / m;
            limit = PileLimit::Bending;
        }
    }
    if let Some(v) = row.shear {
        if v < r {
            r = v;
            limit = PileLimit::Shear;
        }
    }
    PileForce {
        soil_pressure: q,
        moment: m,
        depth: (row.head - row.z_slip).max(0.0),
        resistance: r,
        limit,
    }
}
