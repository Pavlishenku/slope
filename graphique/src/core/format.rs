use super::i18n::Lang;

pub fn format_number(v: f64, lang: Lang) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "+inf" } else { "-inf" }.into();
    }
    let a = v.abs();
    if a == 0.0 {
        return "0".into();
    }
    let s = if !(1e-4..1e6).contains(&a) {
        format!("{v:.2e}")
    } else {
        let mut digits = (2 - a.log10().floor() as i32).max(0) as usize;
        let mut s = format!("{v:.digits$}");

        if digits > 0 {
            let r: f64 = s.parse().unwrap_or(v);
            if r.abs() >= 10f64.powi(3 - digits as i32) {
                digits -= 1;
                s = format!("{v:.digits$}");
            }
        }
        s
    };
    if s.chars().all(|c| matches!(c, '-' | '0' | '.')) {
        return "0".into();
    }
    match lang {
        Lang::Fr => s.replace('.', ","),
        Lang::En => s,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    Length,

    UnitWeight,

    Pressure,

    Angle,

    LineForce,

    Force,

    None,
}

impl Unit {
    pub fn factor(self) -> f64 {
        match self {
            Unit::Length | Unit::None => 1.0,
            Unit::UnitWeight | Unit::Pressure | Unit::LineForce | Unit::Force => 1e-3,
            Unit::Angle => 180.0 / std::f64::consts::PI,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Unit::Length => "m",
            Unit::UnitWeight => "kN/m³",
            Unit::Pressure => "kPa",
            Unit::Angle => "°",
            Unit::LineForce => "kN/m",
            Unit::Force => "kN",
            Unit::None => "",
        }
    }

    pub fn to_display(self, si: f64) -> f64 {
        si * self.factor()
    }

    pub fn from_display(self, shown: f64) -> f64 {
        shown / self.factor()
    }
}

pub fn format_quantity(si: f64, unit: Unit, lang: Lang) -> String {
    let n = format_number(unit.to_display(si), lang);
    match unit {
        Unit::None => n,
        Unit::Angle => format!("{n}{}", unit.symbol()),
        _ => format!("{n} {}", unit.symbol()),
    }
}

pub fn parse_number(text: &str) -> Option<f64> {
    let s: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}')
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    if s.is_empty() || s.matches('.').count() > 1 {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn nice_floor(v: f64) -> f64 {
    if v.is_nan() || v <= 0.0 || !v.is_finite() {
        return 0.0;
    }
    let e = 10f64.powf(v.log10().floor());
    let m = v / e;

    let (m, e) = if m < 1.0 {
        (m * 10.0, e / 10.0)
    } else {
        (m, e)
    };
    let k = if m >= 5.0 {
        5.0
    } else if m >= 2.0 {
        2.0
    } else {
        1.0
    };
    k * e
}

pub fn nice_near(v: f64) -> f64 {
    let lo = nice_floor(v);
    if lo <= 0.0 {
        return 0.0;
    }
    let m = (lo / 10f64.powf(lo.log10().floor())).round();
    let hi = lo * if m == 2.0 { 2.5 } else { 2.0 };
    if v / lo <= hi / v {
        lo
    } else {
        hi
    }
}

pub fn format_round(v: f64, lang: Lang) -> String {
    let s = format_number(v, lang);
    if s.contains('e') {
        return s;
    }
    let sep = match lang {
        Lang::Fr => ',',
        Lang::En => '.',
    };
    if s.contains(sep) {
        s.trim_end_matches('0').trim_end_matches(sep).to_string()
    } else {
        s
    }
}
