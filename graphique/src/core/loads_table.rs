use slope::{Load, LoadNature, Model};

use super::commands::Command;
use super::edit::set_load;
use super::format::Unit;
use super::i18n::{tr, Key, Lang};
use super::tables::{display, parse_choice, parse_si, Cell, CellError, NOT_APPLICABLE};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoadCol {
    Index,
    Kind,
    X1,
    X2,
    Q1,
    Q2,
    Fx,
    Fz,
    Nature,
}

pub const LOAD_COLUMNS: [LoadCol; 9] = [
    LoadCol::Index,
    LoadCol::Kind,
    LoadCol::X1,
    LoadCol::X2,
    LoadCol::Q1,
    LoadCol::Q2,
    LoadCol::Fx,
    LoadCol::Fz,
    LoadCol::Nature,
];

impl LoadCol {
    pub fn unit(self) -> Unit {
        match self {
            LoadCol::X1 | LoadCol::X2 => Unit::Length,
            LoadCol::Q1 | LoadCol::Q2 => Unit::Pressure,
            LoadCol::Fx | LoadCol::Fz => Unit::LineForce,
            _ => Unit::None,
        }
    }

    fn name(self) -> Key {
        match self {
            LoadCol::Index => Key::ColId,
            LoadCol::Kind => Key::ColKind,
            LoadCol::X1 => Key::ColX1,
            LoadCol::X2 => Key::ColX2,
            LoadCol::Q1 => Key::ColQ1,
            LoadCol::Q2 => Key::ColQ2,
            LoadCol::Fx => Key::ColFx,
            LoadCol::Fz => Key::ColFz,
            LoadCol::Nature => Key::ColNature,
        }
    }

    pub fn header(self, lang: Lang) -> String {
        let n = tr(lang, self.name());
        match self.unit().symbol() {
            "" => n.to_string(),
            u => format!("{n} [{u}]"),
        }
    }

    pub fn is_choice(self) -> bool {
        matches!(self, LoadCol::Kind | LoadCol::Nature)
    }

    pub fn is_numeric(self) -> bool {
        !matches!(self, LoadCol::Kind | LoadCol::Nature)
    }
}

pub fn load_choices(col: LoadCol, lang: Lang) -> Vec<String> {
    let keys: &[Key] = match col {
        LoadCol::Kind => &[Key::LoadStrip, Key::LoadLine],
        LoadCol::Nature => &[Key::NaturePermanent, Key::NatureVariable],
        _ => &[],
    };
    keys.iter().map(|k| tr(lang, *k).to_string()).collect()
}

fn nature(l: &Load) -> LoadNature {
    match l {
        Load::Strip { nature, .. } | Load::Line { nature, .. } => *nature,
    }
}

pub fn load_cell(l: &Load, index: usize, col: LoadCol, lang: Lang) -> Cell {
    let num = |si: f64| Cell {
        text: display(si, col.unit(), lang),
        editable: true,
    };
    let na = || Cell {
        text: NOT_APPLICABLE.into(),
        editable: false,
    };
    let choice = |i: usize| Cell {
        text: load_choices(col, lang)[i].clone(),
        editable: true,
    };
    match (col, l) {
        (LoadCol::Index, _) => Cell {
            text: (index + 1).to_string(),
            editable: false,
        },
        (LoadCol::Kind, Load::Strip { .. }) => choice(0),
        (LoadCol::Kind, Load::Line { .. }) => choice(1),
        (LoadCol::Nature, _) => choice(usize::from(nature(l) == LoadNature::Variable)),
        (LoadCol::X1, Load::Strip { x1, .. }) => num(*x1),
        (LoadCol::X1, Load::Line { x, .. }) => num(*x),
        (LoadCol::X2, Load::Strip { x2, .. }) => num(*x2),
        (LoadCol::Q1, Load::Strip { q1, .. }) => num(*q1),
        (LoadCol::Q2, Load::Strip { q2, .. }) => num(*q2),
        (LoadCol::Fx, Load::Line { fx, .. }) => num(*fx),
        (LoadCol::Fz, Load::Line { fz, .. }) => num(*fz),
        _ => na(),
    }
}

pub fn convert(l: &Load) -> Load {
    match *l {
        Load::Strip {
            x1,
            x2,
            q1,
            q2,
            nature,
        } => Load::Line {
            x: 0.5 * (x1 + x2),
            fx: 0.0,
            fz: 0.5 * (q1 + q2) * (x2 - x1),
            nature,
        },
        Load::Line { x, fz, nature, .. } => Load::Strip {
            x1: x - 0.5,
            x2: x + 0.5,
            q1: fz,
            q2: fz,
            nature,
        },
    }
}

pub fn edited_load(l: &Load, col: LoadCol, text: &str, lang: Lang) -> Result<Load, CellError> {
    let mut after = l.clone();
    if col.is_choice() {
        let opts = load_choices(col, lang);
        let i = parse_choice(text, &opts)
            .ok_or_else(|| CellError::UnknownChoice(text.trim().to_string()))?;
        match col {
            LoadCol::Kind => {
                let strip = matches!(l, Load::Strip { .. });
                if strip != (i == 0) {
                    after = convert(l);
                }
            }
            _ => {
                let n = if i == 0 {
                    LoadNature::Permanent
                } else {
                    LoadNature::Variable
                };
                match &mut after {
                    Load::Strip { nature, .. } | Load::Line { nature, .. } => *nature = n,
                }
            }
        }
    } else {
        let v = parse_si(text, col.unit())?;
        let slot: &mut f64 = match (col, &mut after) {
            (LoadCol::X1, Load::Strip { x1, .. }) => x1,
            (LoadCol::X1, Load::Line { x, .. }) => x,
            (LoadCol::X2, Load::Strip { x2, .. }) => x2,
            (LoadCol::Q1, Load::Strip { q1, .. }) => q1,
            (LoadCol::Q2, Load::Strip { q2, .. }) => q2,
            (LoadCol::Fx, Load::Line { fx, .. }) => fx,
            (LoadCol::Fz, Load::Line { fz, .. }) => fz,
            _ => return Err(CellError::NotApplicable),
        };
        *slot = v;
    }
    Ok(after)
}

pub fn edit_load(
    m: &Model,
    sit: Option<u32>,
    index: usize,
    col: LoadCol,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let s = sit
        .and_then(|id| m.situation(id))
        .ok_or(CellError::NotApplicable)?;
    let l = s.loads.get(index).ok_or(CellError::NotApplicable)?;
    let after = edited_load(l, col, text, lang)?;
    set_load(m, sit, index, after).map_err(|_| CellError::NotApplicable)
}
