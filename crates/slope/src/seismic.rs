use crate::model::{SeismicCode, Situation};

pub const G: f64 = 9.80665;

pub const R_SLOPE: f64 = 2.0;

pub const VERTICAL_RATIO_THRESHOLD: f64 = 0.6;

pub const KV_RATIO_HIGH: f64 = 0.5;

pub const KV_RATIO_LOW: f64 = 0.33;

pub const R_RETAINING: [(&str, f64); 3] = [
    ("free_gravity_wall", 2.0),
    ("free_gravity_wall_less_tolerant", 1.5),
    ("restrained_wall", 1.0),
];

pub const TOPOGRAPHIC: [(&str, f64); 3] = [
    ("isolated_slope", 1.2),
    ("ridge_15_30", 1.2),
    ("ridge_above_30", 1.4),
];

pub fn coefficients(code: &SeismicCode) -> (f64, f64) {
    let kh = code.ag / G * code.s * code.st / code.r;
    let ratio = if code.vertical_ratio > VERTICAL_RATIO_THRESHOLD {
        KV_RATIO_HIGH
    } else {
        KV_RATIO_LOW
    };
    (kh, ratio * kh)
}

pub fn effective(situation: &Situation) -> Option<(f64, f64)> {
    match (&situation.seismic_code, &situation.seismic) {
        (Some(c), _) => Some(coefficients(c)),
        (None, Some(s)) => Some((s.kh, s.kv)),
        (None, None) => None,
    }
}
