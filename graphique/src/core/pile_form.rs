use slope::{Model, PileSoilPressure, Reinforcement};

use super::commands::{Command, Item};
use super::format::Unit;
use super::i18n::{tr, Key, Lang};
use super::tables::{display, parse_choice, parse_si, CellError, NOT_APPLICABLE};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PileField {
    Diameter,
    ShearLimit,
    Moment,
    Mobilized,
}

impl PileField {
    pub const ALL: [PileField; 4] = [
        PileField::Diameter,
        PileField::ShearLimit,
        PileField::Moment,
        PileField::Mobilized,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                PileField::Diameter => Key::PileDiameter,
                PileField::ShearLimit => Key::PileShearLimit,
                PileField::Moment => Key::PileMoment,
                PileField::Mobilized => Key::PileMobilized,
            },
        )
    }

    pub fn is_choice(self) -> bool {
        matches!(self, PileField::ShearLimit | PileField::Mobilized)
    }
}

pub fn yes_no(lang: Lang) -> Vec<String> {
    vec![
        tr(lang, Key::NoteNo).to_string(),
        tr(lang, Key::NoteYes).to_string(),
    ]
}

pub fn soil_pressure(m: &Model, id: u32) -> Option<Option<PileSoilPressure>> {
    match m.reinforcement(id)? {
        Reinforcement::Pile { soil_pressure, .. } => Some(*soil_pressure),
        _ => None,
    }
}

fn with(
    m: &Model,
    id: u32,
    f: impl FnOnce(&mut Option<PileSoilPressure>) -> Result<(), CellError>,
) -> Result<Option<Command>, CellError> {
    let mut r = m.reinforcement(id).ok_or(CellError::NotApplicable)?.clone();
    match &mut r {
        Reinforcement::Pile { soil_pressure, .. } => f(soil_pressure)?,
        _ => return Err(CellError::NotApplicable),
    }
    Ok(Command::set(m, Item::Reinforcement(r)))
}

pub fn set_enabled(m: &Model, id: u32, on: bool) -> Option<Command> {
    let spacing = match m.reinforcement(id)? {
        Reinforcement::Pile { spacing, .. } => *spacing,
        _ => return None,
    };
    with(m, id, |sp| {
        *sp = match (on, sp.take()) {
            (true, Some(p)) => Some(p),
            (true, None) => Some(PileSoilPressure {
                diameter: spacing / 4.0,
                shear_limit: true,
                moment: None,
                mobilized: false,
            }),
            (false, _) => None,
        };
        Ok(())
    })
    .ok()
    .flatten()
}

pub fn text(p: &PileSoilPressure, f: PileField, lang: Lang) -> String {
    let yn = |b: bool| yes_no(lang)[usize::from(b)].clone();
    match f {
        PileField::Diameter => display(p.diameter, Unit::Length, lang),
        PileField::ShearLimit => yn(p.shear_limit),
        PileField::Moment => p
            .moment
            .map_or_else(String::new, |v| display(v, Unit::Force, lang)),
        PileField::Mobilized => yn(p.mobilized),
    }
}

pub fn set_field(
    m: &Model,
    id: u32,
    f: PileField,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let yn = || {
        parse_choice(text, &yes_no(lang))
            .map(|i| i == 1)
            .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))
    };
    with(m, id, |sp| {
        let p = sp.as_mut().ok_or(CellError::NotApplicable)?;
        match f {
            PileField::Diameter => p.diameter = parse_si(text, Unit::Length)?,
            PileField::ShearLimit => p.shear_limit = yn()?,

            PileField::Moment if text.trim().is_empty() || text.trim() == NOT_APPLICABLE => {
                p.moment = None
            }
            PileField::Moment => p.moment = Some(parse_si(text, Unit::Force)?),
            PileField::Mobilized => p.mobilized = yn()?,
        }
        Ok(())
    })
}
