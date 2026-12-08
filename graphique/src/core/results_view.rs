use std::cmp::Ordering;

use slope::{Governing, Method, MethodResult, Model, Report, SituationResult, SurfaceGeometry};

use super::format::{format_number, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::tables::format_plain;
use super::view::{fs_step, method_name, FsStep};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),

    Int(u64),
    Text(String),

    Empty,
}

impl Value {
    pub fn show(&self, lang: Lang) -> String {
        match self {
            Value::Num(v) => format_number(*v, lang),
            Value::Int(i) => i.to_string(),
            Value::Text(t) => t.clone(),
            Value::Empty => "—".into(),
        }
    }

    pub fn csv(&self, lang: Lang) -> String {
        match self {
            Value::Num(v) => format_plain(*v, lang),
            Value::Int(i) => i.to_string(),
            Value::Text(t) => t.clone(),
            Value::Empty => String::new(),
        }
    }

    pub fn compare(&self, other: &Value) -> Ordering {
        let num = |v: &Value| match v {
            Value::Num(x) => Some(*x),
            Value::Int(i) => Some(*i as f64),
            _ => None,
        };
        match (self, other) {
            (Value::Empty, Value::Empty) => Ordering::Equal,
            (Value::Empty, _) => Ordering::Greater,
            (_, Value::Empty) => Ordering::Less,
            (Value::Text(a), Value::Text(b)) => a.cmp(b),
            _ => match (num(self), num(other)) {
                (Some(a), Some(b)) => a.total_cmp(&b),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                _ => Ordering::Equal,
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Value>>,
}

impl Table {
    pub fn sort(&mut self, col: usize, ascending: bool) {
        self.rows.sort_by(|a, b| {
            let (x, y) = (&a[col], &b[col]);
            match (x, y) {
                (Value::Empty, Value::Empty) => Ordering::Equal,
                (Value::Empty, _) => Ordering::Greater,
                (_, Value::Empty) => Ordering::Less,
                _ if ascending => x.compare(y),
                _ => y.compare(x),
            }
        });
    }

    pub fn to_csv(&self, lang: Lang) -> String {
        let sep = match lang {
            Lang::Fr => ';',
            Lang::En => ',',
        };
        let field = |s: &str| {
            if s.contains(sep) || s.contains('"') || s.contains('\n') {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s.to_string()
            }
        };
        let mut out = String::new();
        let line = |cells: Vec<String>| {
            cells
                .iter()
                .map(|c| field(c))
                .collect::<Vec<_>>()
                .join(&sep.to_string())
        };
        out.push_str(&line(self.headers.clone()));
        out.push('\n');
        for r in &self.rows {
            out.push_str(&line(r.iter().map(|v| v.csv(lang)).collect()));
            out.push('\n');
        }
        out
    }
}

fn header(name: &str, unit: Unit) -> String {
    match unit.symbol() {
        "" => name.to_string(),
        u => format!("{name} [{u}]"),
    }
}

pub fn situation_result(report: &Report, situation: u32) -> Option<&SituationResult> {
    report.situations.iter().find(|s| s.situation == situation)
}

pub fn method_result(report: &Report, situation: u32, method: Method) -> Option<&MethodResult> {
    situation_result(report, situation)?
        .methods
        .iter()
        .find(|m| m.method == method)
}

#[derive(Clone, Debug, PartialEq)]
pub struct MethodRow {
    pub method: Method,
    pub name: String,
    pub fs: String,
    pub required: String,
    pub ratio: String,

    pub step: Option<FsStep>,
}

pub fn method_rows(report: &Report, situation: u32, lang: Lang) -> Vec<MethodRow> {
    let Some(s) = situation_result(report, situation) else {
        return Vec::new();
    };
    s.methods
        .iter()
        .map(|m| MethodRow {
            method: m.method,
            name: method_name(m.method, lang).to_string(),
            fs: m.fs.map_or_else(|| "—".into(), |v| format_number(v, lang)),
            required: format_number(m.required, lang),
            ratio: m
                .ratio()
                .map_or_else(|| "—".into(), |v| format_number(v, lang)),
            step: m.fs.map(|fs| fs_step(fs, m.required)),
        })
        .collect()
}

pub fn format_count(n: u64, lang: Lang) -> String {
    let s = n.to_string();
    let sep = match lang {
        Lang::Fr => "\u{a0}",
        Lang::En => ",",
    };
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(ch);
    }
    out
}

pub fn info_line(result: Option<&MethodResult>, seconds: Option<f64>, lang: Lang) -> String {
    let Some(r) = result else {
        return tr(lang, Key::NoResults).to_string();
    };
    let name = method_name(r.method, lang);
    let n = format_count(r.trials.len() as u64, lang);
    match seconds {
        Some(s) => trf(
            lang,
            Key::InfoLineTimed,
            &[name, &n, &format_number(s, lang)],
        ),
        None => trf(lang, Key::InfoLine, &[name, &n]),
    }
}

pub fn surfaces_table(r: &MethodResult, lang: Lang) -> Table {
    let headers = vec![
        tr(lang, Key::ColId).to_string(),
        header("xc", Unit::Length),
        header("zc", Unit::Length),
        header("R", Unit::Length),
        "FS".to_string(),
    ];
    let rows = r
        .trials
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let fs = t.fs.map_or(Value::Empty, Value::Num);
            match t.surface {
                SurfaceGeometry::Circle { xc, zc, r } => vec![
                    Value::Int(i as u64 + 1),
                    Value::Num(xc),
                    Value::Num(zc),
                    Value::Num(r),
                    fs,
                ],
                SurfaceGeometry::Polyline { .. } => vec![
                    Value::Int(i as u64 + 1),
                    Value::Empty,
                    Value::Empty,
                    Value::Empty,
                    fs,
                ],
            }
        })
        .collect();
    Table { headers, rows }
}

pub fn slices_table(r: &MethodResult, lang: Lang) -> Table {
    let names: [(&str, Unit); 12] = [
        ("i", Unit::None),
        ("x", Unit::Length),
        ("b", Unit::Length),
        ("α", Unit::Angle),
        ("W", Unit::LineForce),
        ("u", Unit::Pressure),
        ("c", Unit::Pressure),
        ("φ", Unit::Angle),
        ("N′", Unit::LineForce),
        ("S", Unit::LineForce),
        ("E", Unit::LineForce),
        ("X", Unit::LineForce),
    ];
    let headers = names.iter().map(|(n, u)| header(n, *u)).collect();
    let _ = lang;
    let rows = r
        .critical
        .as_ref()
        .map(|c| {
            c.slices
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let d = |v: f64, u: Unit| Value::Num(u.to_display(v));
                    vec![
                        Value::Int(i as u64 + 1),
                        d(0.5 * (s.x_left + s.x_right), Unit::Length),
                        d(s.x_right - s.x_left, Unit::Length),
                        d(s.alpha, Unit::Angle),
                        d(s.weight, Unit::LineForce),
                        d(s.u, Unit::Pressure),
                        d(s.c, Unit::Pressure),
                        d(s.phi, Unit::Angle),
                        d(s.normal, Unit::LineForce),
                        d(s.shear, Unit::LineForce),
                        d(s.interslice_e, Unit::LineForce),
                        d(s.interslice_x, Unit::LineForce),
                    ]
                })
                .collect()
        })
        .unwrap_or_default();
    Table { headers, rows }
}

pub fn reinforcements_table(m: &Model, r: &MethodResult, lang: Lang) -> Table {
    let forces: &[slope::ReinforcementForce] = r
        .critical
        .as_ref()
        .map_or(&[], |c| c.reinforcements.as_slice());
    let piles = forces.iter().any(|f| f.pile.is_some());
    let mut headers = vec![
        tr(lang, Key::ColId).to_string(),
        tr(lang, Key::ColName).to_string(),
        header("x", Unit::Length),
        header("z", Unit::Length),
        header("T", Unit::LineForce),
        tr(lang, Key::ColGoverning).to_string(),
    ];
    if piles {
        headers.extend([
            header("Q", Unit::Force),
            tr(lang, Key::ColPileMoment).to_string(),
            tr(lang, Key::ColPileDepth).to_string(),
            header("R", Unit::Force),
        ]);
    }
    let na = || Value::Text(super::tables::NOT_APPLICABLE.to_string());
    let rows = forces
        .iter()
        .map(|f| {
            let name = m
                .reinforcement(f.reinforcement)
                .map_or(String::new(), |x| x.name().to_string());
            let governing = match f.pile {
                Some(p) => pile_limit(p.limit, lang),
                None => tr(
                    lang,
                    match f.governing {
                        Governing::Tensile => Key::GovTensile,
                        Governing::PullOut => Key::GovPullOut,
                        Governing::Shear => Key::GovShear,
                    },
                ),
            };
            let mut row = vec![
                Value::Int(f.reinforcement as u64),
                Value::Text(name),
                Value::Num(f.at.0),
                Value::Num(f.at.1),
                Value::Num(Unit::LineForce.to_display(f.force)),
                Value::Text(governing.to_string()),
            ];
            if piles {
                match f.pile {
                    Some(p) => row.extend([
                        Value::Num(Unit::Force.to_display(p.soil_pressure)),
                        Value::Num(p.moment * 1e-3),
                        Value::Num(p.depth),
                        Value::Num(Unit::Force.to_display(p.resistance)),
                    ]),
                    None => row.extend([na(), na(), na(), na()]),
                }
            }
            row
        })
        .collect();
    Table { headers, rows }
}

pub fn pile_limit(l: slope::PileLimit, lang: Lang) -> &'static str {
    tr(
        lang,
        match l {
            slope::PileLimit::SoilPressure => Key::PileLimitSoil,
            slope::PileLimit::Shear => Key::PileLimitShear,
            slope::PileLimit::Bending => Key::PileLimitBending,
        },
    )
}
