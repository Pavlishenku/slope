use slope::{
    Drawdown, DrawdownProcedure, DrawdownSoil, DrawdownStages, Method, Model, Report, Situation,
    Strength,
};

use super::commands::{Command, Item};
use super::crack::{message_method, number_after};
use super::format::Unit;
use super::i18n::{tr, trf, Key, Lang};
use super::tables::{display, parse_choice, parse_si, Cell, CellError, NOT_APPLICABLE};

pub const PROCEDURES: [DrawdownProcedure; 2] =
    [DrawdownProcedure::ThreeStage, DrawdownProcedure::TwoStage];

pub fn procedure_label(p: DrawdownProcedure, lang: Lang) -> &'static str {
    tr(
        lang,
        match p {
            DrawdownProcedure::ThreeStage => Key::DrawdownThreeStage,
            DrawdownProcedure::TwoStage => Key::DrawdownTwoStage,
        },
    )
}

fn with_drawdown(m: &Model, sit: u32, d: Option<Drawdown>) -> Option<Command> {
    let mut s: Situation = m.situation(sit)?.clone();
    s.water.drawdown = d;
    Command::set(m, Item::Situation(s))
}

pub fn drawdown(m: &Model, sit: u32) -> Option<&Drawdown> {
    m.situation(sit)?.water.drawdown.as_ref()
}

pub fn set_enabled(m: &Model, sit: u32, on: bool) -> Option<Command> {
    let s = m.situation(sit)?;
    if on == s.water.drawdown.is_some() {
        return None;
    }
    let d = if on {
        let before = m
            .water_lines
            .iter()
            .find(|w| Some(w.id) != s.water.phreatic)
            .or_else(|| m.water_lines.first())?
            .id;
        Some(Drawdown {
            before,
            procedure: DrawdownProcedure::ThreeStage,
            soils: Vec::new(),
        })
    } else {
        None
    };
    with_drawdown(m, sit, d)
}

pub fn before_choices(m: &Model) -> Vec<String> {
    m.water_lines
        .iter()
        .map(|w| format!("{} — {}", w.id, w.name))
        .collect()
}

pub fn before_text(m: &Model, sit: u32) -> String {
    drawdown(m, sit)
        .map(|d| match m.water_line(d.before) {
            Some(w) => format!("{} — {}", w.id, w.name),
            None => d.before.to_string(),
        })
        .unwrap_or_default()
}

pub fn set_before(m: &Model, sit: u32, text: &str) -> Result<Option<Command>, CellError> {
    let mut d = drawdown(m, sit).cloned().ok_or(CellError::NotApplicable)?;
    let i = parse_choice(text, &before_choices(m))
        .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))?;
    d.before = m.water_lines[i].id;
    Ok(with_drawdown(m, sit, Some(d)))
}

pub fn set_procedure(m: &Model, sit: u32, p: DrawdownProcedure) -> Option<Command> {
    let mut d = drawdown(m, sit)?.clone();
    d.procedure = p;
    with_drawdown(m, sit, Some(d))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoilCol {
    CR,

    PhiR,
}

impl SoilCol {
    pub const ALL: [SoilCol; 2] = [SoilCol::CR, SoilCol::PhiR];

    pub fn unit(self) -> Unit {
        match self {
            SoilCol::CR => Unit::Pressure,
            SoilCol::PhiR => Unit::Angle,
        }
    }

    pub fn header(self, lang: Lang) -> String {
        let k = match self {
            SoilCol::CR => Key::ColCR,
            SoilCol::PhiR => Key::ColPhiR,
        };
        format!("{} [{}]", tr(lang, k), self.unit().symbol())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoilRow {
    pub soil: u32,

    pub name: String,

    pub drained: bool,

    pub listed: bool,

    pub cells: [Cell; 2],
}

pub fn soil_rows(m: &Model, sit: u32, lang: Lang) -> Vec<SoilRow> {
    let Some(d) = drawdown(m, sit) else {
        return Vec::new();
    };
    let na = || Cell {
        text: NOT_APPLICABLE.into(),
        editable: false,
    };
    m.soils
        .iter()
        .map(|s| {
            let entry = d.soils.iter().find(|x| x.soil == s.id);
            let cells = match entry {
                Some(e) => [
                    Cell {
                        text: display(e.c_r, Unit::Pressure, lang),
                        editable: true,
                    },
                    Cell {
                        text: display(e.phi_r, Unit::Angle, lang),
                        editable: true,
                    },
                ],
                None => [na(), na()],
            };
            SoilRow {
                soil: s.id,
                name: format!("{} — {}", s.id, s.name),
                drained: matches!(s.strength, Strength::MohrCoulomb { .. }),
                listed: entry.is_some(),
                cells,
            }
        })
        .collect()
}

pub fn set_soil_listed(m: &Model, sit: u32, soil: u32, listed: bool) -> Option<Command> {
    let mut d = drawdown(m, sit)?.clone();
    let present = d.soils.iter().any(|x| x.soil == soil);
    if present == listed {
        return None;
    }
    if listed {
        let (c_r, phi_r) = match m.soil(soil)?.strength {
            Strength::MohrCoulomb { c, phi } => (c, phi),

            _ => return None,
        };
        d.soils.push(DrawdownSoil { soil, c_r, phi_r });
        d.soils.sort_by_key(|x| x.soil);
    } else {
        d.soils.retain(|x| x.soil != soil);
    }
    with_drawdown(m, sit, Some(d))
}

pub fn set_soil_value(
    m: &Model,
    sit: u32,
    soil: u32,
    col: SoilCol,
    text: &str,
) -> Result<Option<Command>, CellError> {
    let mut d = drawdown(m, sit).cloned().ok_or(CellError::NotApplicable)?;
    let e = d
        .soils
        .iter_mut()
        .find(|x| x.soil == soil)
        .ok_or(CellError::NotApplicable)?;
    let v = parse_si(text, col.unit())?;
    match col {
        SoilCol::CR => e.c_r = v,
        SoilCol::PhiR => e.phi_r = v,
    }
    Ok(with_drawdown(m, sit, Some(d)))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stages {
    pub method: Option<Method>,
    pub procedure: Option<DrawdownProcedure>,

    pub f1: String,

    pub f2: String,
    pub n_undrained: String,

    pub f3: Option<String>,
    pub n_drained: String,
}

pub fn parse_stages(msg: &str) -> Option<Stages> {
    let proc_start = msg.find("rapid drawdown (")? + "rapid drawdown (".len();
    let proc_end = proc_start + msg[proc_start..].find(')')?;
    let procedure = match &msg[proc_start..proc_end] {
        "ThreeStage" => Some(DrawdownProcedure::ThreeStage),
        "TwoStage" => Some(DrawdownProcedure::TwoStage),
        _ => None,
    };
    let after_f2 = &msg[msg.find("F2 = ")?..];
    let last = &msg[msg.rfind(" (")?..];
    Some(Stages {
        method: message_method(msg),
        procedure,
        f1: number_after(msg, "F1 = ")?.to_string(),
        f2: number_after(msg, "F2 = ")?.to_string(),
        n_undrained: number_after(after_f2, " (")?.to_string(),
        f3: number_after(msg, "F3 = ").map(str::to_string),
        n_drained: number_after(last, " (")?.to_string(),
    })
}

pub fn stages(report: &Report, situation: u32, method: Method) -> Option<DrawdownStages> {
    super::results_view::method_result(report, situation, method)?
        .critical
        .as_ref()?
        .drawdown
}

pub fn local(v: &str, lang: Lang) -> String {
    match lang {
        Lang::Fr => v.replace('.', ","),
        Lang::En => v.to_string(),
    }
}

pub fn stage_rows(s: &DrawdownStages, lang: Lang) -> Vec<(String, String)> {
    let n = |v: f64| super::format::format_number(v, lang);
    let mut v = vec![
        (tr(lang, Key::StageBefore).to_string(), n(s.f1)),
        (
            trf(lang, Key::StageUndrained, &[&s.n_undrained.to_string()]),
            n(s.f2),
        ),
    ];
    if s.procedure != DrawdownProcedure::TwoStage {
        v.push((
            trf(lang, Key::StageDrained, &[&s.n_drained.to_string()]),
            s.f3.map_or_else(|| tr(lang, Key::StageNone).to_string(), n),
        ));
    }
    v
}
