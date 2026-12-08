use crate::model::Strength;

pub const FLOOR_POWER: f64 = 1e-4;

pub const FLOOR_HOEK_BROWN: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Envelope {
    PowerLaw {
        a: f64,
        b: f64,
        t: f64,
        pa: f64,
    },

    HoekBrown {
        sigma_ci: f64,
        mb: f64,
        s: f64,
        a: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regime {
    Tangent,

    Floor,

    CutOff,
}

pub fn hoek_brown_parameters(gsi: f64, mi: f64, d: f64) -> (f64, f64, f64) {
    let mb = mi * ((gsi - 100.0) / (28.0 - 14.0 * d)).exp();
    let s = ((gsi - 100.0) / (9.0 - 3.0 * d)).exp();
    let a = 0.5 + ((-gsi / 15.0).exp() - (-20.0f64 / 3.0).exp()) / 6.0;
    (mb, s, a)
}

pub fn hoek_brown_point(sigma_ci: f64, mb: f64, s: f64, a: f64, s3: f64) -> (f64, f64, f64) {
    let base = (mb * s3 / sigma_ci + s).max(0.0);
    let s1 = s3 + sigma_ci * base.powf(a);
    let k = if base > 0.0 {
        1.0 + a * mb * base.powf(a - 1.0)
    } else {
        f64::INFINITY
    };
    if !k.is_finite() {
        return (s3, 0.0, k);
    }
    let d = s1 - s3;
    let sn = 0.5 * (s1 + s3) - 0.5 * d * (k - 1.0) / (k + 1.0);
    let tau = d * k.sqrt() / (k + 1.0);
    (sn, tau, k)
}

impl Envelope {
    pub fn of(strength: &Strength) -> Option<Envelope> {
        match *strength {
            Strength::PowerLaw { a, b, t, pa } => Some(Envelope::PowerLaw { a, b, t, pa }),
            Strength::HoekBrown {
                sigma_ci,
                gsi,
                mi,
                d,
            } => {
                let (mb, s, a) = hoek_brown_parameters(gsi, mi, d);
                Some(Envelope::HoekBrown { sigma_ci, mb, s, a })
            }
            _ => None,
        }
    }

    pub fn cutoff(&self) -> f64 {
        match *self {
            Envelope::PowerLaw { t, pa, .. } => -t * pa,
            Envelope::HoekBrown {
                sigma_ci, mb, s, ..
            } => -s * sigma_ci / mb,
        }
    }

    pub fn floor(&self) -> f64 {
        match *self {
            Envelope::PowerLaw { pa, .. } => self.cutoff() + FLOOR_POWER * pa,
            Envelope::HoekBrown { sigma_ci, .. } => self.cutoff() + FLOOR_HOEK_BROWN * sigma_ci,
        }
    }

    pub fn tau_slope(&self, sigma: f64) -> (f64, f64) {
        match *self {
            Envelope::PowerLaw { a, b, t, pa } => {
                let x = sigma / pa + t;
                if x <= 0.0 {
                    return (0.0, f64::INFINITY);
                }
                (a * pa * x.powf(b), a * b * x.powf(b - 1.0))
            }
            Envelope::HoekBrown { sigma_ci, mb, s, a } => {
                let st = self.cutoff();
                if sigma <= st {
                    return (0.0, f64::INFINITY);
                }

                let g = |s3: f64| Some(hoek_brown_point(sigma_ci, mb, s, a, s3).0 - sigma);
                let (lo, hi) = (st, sigma);
                let (glo, ghi) = (st - sigma, g(hi).unwrap_or(0.0));
                let s3 = if ghi <= 0.0 {
                    hi
                } else {
                    crate::methods::brent(g, lo, hi, glo, ghi, 1e-13 * (hi - lo).abs(), 300)
                        .map_or(hi, |r| r.0)
                };
                let (_, tau, k) = hoek_brown_point(sigma_ci, mb, s, a, s3);
                (tau, (k - 1.0) / (2.0 * k.sqrt()))
            }
        }
    }

    pub fn tau(&self, sigma: f64) -> f64 {
        self.tau_slope(sigma).0
    }

    pub fn tau_eff(&self, sigma: f64) -> f64 {
        let (c, k, _) = self.linearise(sigma);
        c + k * sigma
    }

    pub fn linearise(&self, sigma: f64) -> (f64, f64, Regime) {
        let st = self.cutoff();
        if sigma < st {
            return (0.0, 0.0, Regime::CutOff);
        }
        let fl = self.floor();
        if sigma < fl {
            let k = self.tau(fl) / (fl - st);
            return (-k * st, k, Regime::Floor);
        }
        let (tau, k) = self.tau_slope(sigma);
        (tau - k * sigma, k, Regime::Tangent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DesignEnvelope {
    pub envelope: Envelope,
    pub factor: f64,
}

impl DesignEnvelope {
    pub fn linearise(&self, sigma: f64) -> (f64, f64, Regime) {
        let (c, k, r) = self.envelope.linearise(sigma);
        (c / self.factor, k / self.factor, r)
    }

    pub fn tau(&self, sigma: f64) -> f64 {
        self.envelope.tau_eff(sigma) / self.factor
    }
}

pub fn anisotropic(strength: &Strength, alpha: f64) -> Option<(f64, f64)> {
    match strength {
        Strength::Anisotropic {
            c_h,
            c_v,
            phi_h,
            phi_v,
            ..
        } => {
            let (s, c) = alpha.sin_cos();
            let (c2, s2) = (c * c, s * s);
            Some((c_h * c2 + c_v * s2, phi_h * c2 + phi_v * s2))
        }
        Strength::AnisotropicTable { points, .. } => {
            let first = points.first()?;
            let last = points.last()?;
            if alpha <= first.0 {
                return Some((first.1, first.2));
            }
            if alpha >= last.0 {
                return Some((last.1, last.2));
            }
            let k = points.windows(2).position(|w| alpha <= w[1].0)?;
            let (p, q) = (points[k], points[k + 1]);
            let w = (alpha - p.0) / (q.0 - p.0);
            Some((p.1 + w * (q.1 - p.1), p.2 + w * (q.2 - p.2)))
        }
        _ => None,
    }
}

pub fn anisotropic_undrained(strength: &Strength) -> bool {
    matches!(
        strength,
        Strength::Anisotropic {
            undrained: true,
            ..
        } | Strength::AnisotropicTable {
            undrained: true,
            ..
        }
    )
}

pub fn friction_stress(strength: &Strength, sigma_v: f64, gamma_phi: f64) -> f64 {
    match strength {
        Strength::MohrCoulomb { phi, .. } => sigma_v * phi.tan() / gamma_phi,
        Strength::Undrained { .. } => 0.0,
        Strength::PowerLaw { .. } | Strength::HoekBrown { .. } => {
            let e = Envelope::of(strength).expect("an envelope law");
            (e.tau_eff(sigma_v) - e.tau_eff(0.0)).max(0.0) / gamma_phi
        }
        Strength::Anisotropic { .. } | Strength::AnisotropicTable { .. } => {
            if anisotropic_undrained(strength) {
                return 0.0;
            }
            let (_, phi) = anisotropic(strength, 0.0).unwrap_or((0.0, 0.0));
            sigma_v * phi.tan() / gamma_phi
        }
    }
}
