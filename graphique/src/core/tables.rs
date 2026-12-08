use slope::{
    Model, Point, PoreCondition, Region, Reinforcement, Seismic, Situation, Soil, Strength,
    WaterLine,
};

use super::commands::{Command, Item};
use super::entity::{Family, Target};
use super::format::{parse_number, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::tree::{kind_key, reinforcement_kind, reinforcement_length};
use super::view::{ground_surface, polyline_z};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Col {
    Id,
    Name,
    X,
    Z,
    Gamma,
    GammaSat,
    SoilModel,
    C,
    Phi,
    Cu,
    Soil,
    PointList,
    Vertices,
    Kind,
    Angle,
    Length,
    Spacing,
    Resistance,
    Nature,
    Phreatic,
    Kh,
    Kv,
    FactorSet,
}

pub fn columns(f: Family) -> &'static [Col] {
    use Col::*;
    match f {
        Family::Points => &[Id, X, Z],
        Family::Soils => &[Id, Name, Gamma, GammaSat, SoilModel, C, Phi, Cu],
        Family::Regions => &[Id, Soil, PointList],
        Family::WaterLines => &[Id, Name, Vertices],
        Family::Reinforcements => &[Id, Name, Kind, X, Z, Angle, Length, Spacing, Resistance],
        Family::Situations => &[Id, Name, Nature, Phreatic, Kh, Kv, FactorSet],
    }
}

impl Col {
    pub fn unit(self) -> Unit {
        match self {
            Col::X | Col::Z | Col::Length | Col::Spacing => Unit::Length,
            Col::Gamma | Col::GammaSat => Unit::UnitWeight,
            Col::C | Col::Cu => Unit::Pressure,
            Col::Phi | Col::Angle => Unit::Angle,
            Col::Resistance => Unit::Force,
            _ => Unit::None,
        }
    }

    fn name_key(self) -> Key {
        match self {
            Col::Id => Key::ColId,
            Col::Name => Key::ColName,
            Col::X => Key::ColX,
            Col::Z => Key::ColZ,
            Col::Gamma => Key::ColGamma,
            Col::GammaSat => Key::ColGammaSat,
            Col::SoilModel => Key::ColSoilModel,
            Col::C => Key::ColC,
            Col::Phi => Key::ColPhi,
            Col::Cu => Key::ColCu,
            Col::Soil => Key::ColSoil,
            Col::PointList => Key::ColPointList,
            Col::Vertices => Key::ColVertices,
            Col::Kind => Key::ColKind,
            Col::Angle => Key::ColAngle,
            Col::Length => Key::ColLength,
            Col::Spacing => Key::ColSpacing,
            Col::Resistance => Key::ColResistance,
            Col::Nature => Key::ColNature,
            Col::Phreatic => Key::ColPhreatic,
            Col::Kh => Key::ColKh,
            Col::Kv => Key::ColKv,
            Col::FactorSet => Key::ColFactorSet,
        }
    }

    pub fn header(self, lang: Lang) -> String {
        let name = tr(lang, self.name_key());
        match self.unit().symbol() {
            "" => name.to_string(),
            u => format!("{name} [{u}]"),
        }
    }

    pub fn is_choice(self) -> bool {
        matches!(
            self,
            Col::SoilModel | Col::Soil | Col::Nature | Col::Phreatic | Col::FactorSet
        )
    }

    pub fn is_numeric(self) -> bool {
        matches!(
            self,
            Col::Id
                | Col::X
                | Col::Z
                | Col::Gamma
                | Col::GammaSat
                | Col::C
                | Col::Phi
                | Col::Cu
                | Col::Angle
                | Col::Length
                | Col::Spacing
                | Col::Resistance
                | Col::Kh
                | Col::Kv
        )
    }
}

pub fn format_plain(v: f64, lang: Lang) -> String {
    if !v.is_finite() {
        return String::new();
    }
    let mut s = format!("{:.6}", v);
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".into();
    }
    match lang {
        Lang::Fr => s.replace('.', ","),
        Lang::En => s,
    }
}

pub fn display(si: f64, unit: Unit, lang: Lang) -> String {
    format_plain(unit.to_display(si), lang)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub editable: bool,
}

pub const NOT_APPLICABLE: &str = "—";

fn na() -> Cell {
    Cell {
        text: NOT_APPLICABLE.into(),
        editable: false,
    }
}

fn val(text: String) -> Cell {
    Cell {
        text,
        editable: true,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellError {
    NotANumber(String),

    NotApplicable,

    UnknownChoice(String),

    BadList(String),

    NotACount(String),
}

impl CellError {
    pub fn message(&self, lang: Lang) -> String {
        match self {
            CellError::NotANumber(t) => trf(lang, Key::CellNotANumber, &[t]),
            CellError::NotApplicable => tr(lang, Key::CellNotApplicable).to_string(),
            CellError::UnknownChoice(t) => trf(lang, Key::CellUnknownChoice, &[t]),
            CellError::BadList(t) => trf(lang, Key::CellBadList, &[t]),
            CellError::NotACount(t) => trf(lang, Key::CellNotACount, &[t]),
        }
    }
}

pub fn parse_si(text: &str, unit: Unit) -> Result<f64, CellError> {
    parse_number(text)
        .map(|v| unit.from_display(v))
        .ok_or_else(|| CellError::NotANumber(text.trim().to_string()))
}

pub fn parse_ids(text: &str) -> Result<Vec<u32>, CellError> {
    let bad = || CellError::BadList(text.trim().to_string());
    let ids: Result<Vec<u32>, _> = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
        .map(str::parse::<u32>)
        .collect();
    ids.map_err(|_| bad())
}

pub fn parse_pairs(text: &str) -> Result<Vec<(f64, f64)>, CellError> {
    let bad = || CellError::BadList(text.trim().to_string());
    let mut out = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let open = rest.find('(').ok_or_else(bad)?;
        if !rest[..open].trim().is_empty() {
            return Err(bad());
        }
        let close = rest.find(')').ok_or_else(bad)?;
        let inner = rest.get(open + 1..close).ok_or_else(bad)?;
        let (a, b) = inner.split_once(';').ok_or_else(bad)?;
        out.push((
            parse_number(a).ok_or_else(bad)?,
            parse_number(b).ok_or_else(bad)?,
        ));
        rest = rest[close + 1..].trim();
    }
    Ok(out)
}

pub fn format_pairs(pts: &[(f64, f64)], lang: Lang) -> String {
    let sep = match lang {
        Lang::Fr => " ; ",
        Lang::En => "; ",
    };
    pts.iter()
        .map(|(x, z)| {
            format!(
                "({}{sep}{})",
                format_plain(*x, lang),
                format_plain(*z, lang)
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn id_name(id: u32, name: &str) -> String {
    format!("{id} — {name}")
}

pub fn choices(m: &Model, col: Col, lang: Lang) -> Vec<String> {
    match col {
        Col::SoilModel => super::strength_form::law_choices(lang),
        Col::Soil => m.soils.iter().map(|s| id_name(s.id, &s.name)).collect(),
        Col::Nature => NATURES
            .iter()
            .map(|k| tr(lang, kind_key(*k)).to_string())
            .collect(),
        Col::Phreatic => std::iter::once(NOT_APPLICABLE.to_string())
            .chain(m.water_lines.iter().map(|w| id_name(w.id, &w.name)))
            .collect(),
        Col::FactorSet => slope::factors::catalog()
            .into_iter()
            .map(|(_, f)| f.name)
            .collect(),
        _ => Vec::new(),
    }
}

const NATURES: [slope::SituationKind; 4] = [
    slope::SituationKind::Durable,
    slope::SituationKind::Transient,
    slope::SituationKind::Accidental,
    slope::SituationKind::Seismic,
];

pub fn parse_choice(text: &str, options: &[String]) -> Option<usize> {
    let t = text.trim().to_lowercase();
    if let Some(i) = options.iter().position(|o| o.to_lowercase() == t) {
        return Some(i);
    }
    if t.parse::<u32>().is_ok() {
        let pre = format!("{t} — ");
        return options.iter().position(|o| o.starts_with(&pre));
    }
    None
}

pub fn cell(m: &Model, f: Family, row: usize, col: Col, lang: Lang) -> Cell {
    let Some(t) = f.target(row, m) else {
        return na();
    };
    let Some(item) = Item::of(m, t) else {
        return na();
    };
    let num = |si: f64| val(display(si, col.unit(), lang));
    if col == Col::Id {
        return Cell {
            text: t.id().to_string(),
            editable: false,
        };
    }
    match item {
        Item::Point(p) => match col {
            Col::X => num(p.x),
            Col::Z => num(p.z),
            _ => na(),
        },
        Item::Soil(s) => match (col, &s.strength) {
            (Col::Name, _) => val(s.name.clone()),
            (Col::Gamma, _) => num(s.gamma),
            (Col::GammaSat, _) => val(s
                .gamma_sat
                .map(|g| display(g, Unit::UnitWeight, lang))
                .unwrap_or_default()),
            (Col::SoilModel, st) => val(choices(m, Col::SoilModel, lang)
                [super::strength_form::Law::ALL
                    .iter()
                    .position(|l| *l == super::strength_form::Law::of(st))
                    .unwrap_or(0)]
            .clone()),
            (Col::C, Strength::MohrCoulomb { c, .. }) => num(*c),
            (Col::Phi, Strength::MohrCoulomb { phi, .. }) => num(*phi),
            (Col::Cu, Strength::Undrained { cu, .. }) => num(*cu),
            _ => na(),
        },
        Item::Region(r) => match col {
            Col::Soil => val(m
                .soil(r.soil)
                .map(|s| id_name(s.id, &s.name))
                .unwrap_or_else(|| r.soil.to_string())),
            Col::PointList => val(r
                .points
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ")),
            _ => na(),
        },
        Item::WaterLine(w) => match col {
            Col::Name => val(w.name.clone()),
            Col::Vertices => val(format_pairs(&w.points, lang)),
            _ => na(),
        },
        Item::Reinforcement(r) => reinforcement_cell(&r, col, lang),
        Item::Situation(s) => match col {
            Col::Name => val(s.name.clone()),
            Col::Nature => val(tr(lang, kind_key(s.kind)).to_string()),
            Col::Phreatic => val(s
                .water
                .phreatic
                .and_then(|id| m.water_line(id))
                .map(|w| id_name(w.id, &w.name))
                .unwrap_or_else(|| NOT_APPLICABLE.to_string())),
            Col::Kh => val(s
                .seismic
                .map(|q| format_plain(q.kh, lang))
                .unwrap_or_default()),
            Col::Kv => match s.seismic {
                Some(q) => val(format_plain(q.kv, lang)),
                None => na(),
            },
            Col::FactorSet => val(s.factors.name.clone()),
            _ => na(),
        },
    }
}

fn reinforcement_cell(r: &Reinforcement, col: Col, lang: Lang) -> Cell {
    let num = |si: f64| val(display(si, col.unit(), lang));
    use Reinforcement as R;
    match (col, r) {
        (Col::Name, _) => val(r.name().to_string()),
        (Col::Kind, _) => Cell {
            text: tr(lang, reinforcement_kind(r)).to_string(),
            editable: false,
        },
        (Col::X, R::Nail { head, .. } | R::Anchor { head, .. }) => num(head.0),
        (Col::Z, R::Nail { head, .. } | R::Anchor { head, .. }) => num(head.1),
        (Col::X, R::Geosynthetic { x1, .. }) => num(*x1),
        (Col::Z, R::Geosynthetic { z, .. }) => num(*z),
        (Col::X, R::Pile { x, .. }) => num(*x),
        (Col::Z, R::Pile { z_top, .. }) => num(*z_top),
        (Col::Angle, R::Nail { angle, .. } | R::Anchor { angle, .. }) => num(*angle),
        (Col::Length, R::Anchor { .. }) => Cell {
            text: display(reinforcement_length(r), Unit::Length, lang),
            editable: false,
        },
        (Col::Length, _) => num(reinforcement_length(r)),
        (
            Col::Spacing,
            R::Nail { spacing, .. } | R::Anchor { spacing, .. } | R::Pile { spacing, .. },
        ) => num(*spacing),
        (
            Col::Resistance,
            R::Nail { tensile, .. } | R::Anchor { tensile, .. } | R::Geosynthetic { tensile, .. },
        ) => num(*tensile),
        (Col::Resistance, R::Pile { shear, .. }) => num(*shear),
        _ => na(),
    }
}

pub fn edit(
    m: &Model,
    f: Family,
    row: usize,
    col: Col,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let current = cell(m, f, row, col, lang);
    if !current.editable {
        return Err(CellError::NotApplicable);
    }
    if current.text == text {
        return Ok(None);
    }
    let Some(t) = f.target(row, m) else {
        return Err(CellError::NotApplicable);
    };
    let Some(item) = Item::of(m, t) else {
        return Err(CellError::NotApplicable);
    };
    let unit = col.unit();
    let num = || parse_si(text, unit);
    let pick = || {
        let opts = choices(m, col, lang);
        parse_choice(text, &opts).ok_or_else(|| CellError::UnknownChoice(text.trim().into()))
    };
    let new = match item {
        Item::Point(mut p) => {
            match col {
                Col::X => p.x = num()?,
                Col::Z => p.z = num()?,
                _ => return Err(CellError::NotApplicable),
            }
            Item::Point(p)
        }
        Item::Soil(mut s) => {
            match (col, &mut s.strength) {
                (Col::Name, _) => s.name = text.trim().to_string(),
                (Col::Gamma, _) => s.gamma = num()?,
                (Col::GammaSat, _) => {
                    s.gamma_sat = if text.trim().is_empty() {
                        None
                    } else {
                        Some(num()?)
                    }
                }
                (Col::SoilModel, st) => {
                    let law = super::strength_form::Law::ALL[pick()?];
                    *st = super::strength_form::with_law(st, law);
                }
                (Col::C, Strength::MohrCoulomb { c, .. }) => *c = num()?,
                (Col::Phi, Strength::MohrCoulomb { phi, .. }) => *phi = num()?,
                (Col::Cu, Strength::Undrained { cu, .. }) => *cu = num()?,
                _ => return Err(CellError::NotApplicable),
            }
            Item::Soil(s)
        }
        Item::Region(mut r) => {
            match col {
                Col::Soil => r.soil = m.soils[pick()?].id,
                Col::PointList => r.points = parse_ids(text)?,
                _ => return Err(CellError::NotApplicable),
            }
            Item::Region(r)
        }
        Item::WaterLine(mut w) => {
            match col {
                Col::Name => w.name = text.trim().to_string(),
                Col::Vertices => w.points = parse_pairs(text)?,
                _ => return Err(CellError::NotApplicable),
            }
            Item::WaterLine(w)
        }
        Item::Reinforcement(mut r) => {
            edit_reinforcement(&mut r, col, text, unit)?;
            Item::Reinforcement(r)
        }
        Item::Situation(mut s) => {
            match col {
                Col::Name => s.name = text.trim().to_string(),
                Col::Nature => s.kind = NATURES[pick()?],
                Col::Phreatic => {
                    s.water.phreatic = match pick()? {
                        0 => None,
                        i => Some(m.water_lines[i - 1].id),
                    }
                }
                Col::Kh => {
                    s.seismic = if text.trim().is_empty() {
                        None
                    } else {
                        let kh = num()?;
                        Some(Seismic {
                            kh,
                            kv: s.seismic.map_or(0.0, |q| q.kv),
                        })
                    }
                }
                Col::Kv => {
                    let kv = num()?;
                    match &mut s.seismic {
                        Some(q) => q.kv = kv,
                        None => return Err(CellError::NotApplicable),
                    }
                }
                Col::FactorSet => s.factors = slope::factors::catalog()[pick()?].1.clone(),
                _ => return Err(CellError::NotApplicable),
            }
            Item::Situation(s)
        }
    };
    Ok(Command::set(m, new))
}

fn edit_reinforcement(
    r: &mut Reinforcement,
    col: Col,
    text: &str,
    unit: Unit,
) -> Result<(), CellError> {
    use Reinforcement as R;
    if col == Col::Name {
        match r {
            R::Nail { name, .. }
            | R::Anchor { name, .. }
            | R::Geosynthetic { name, .. }
            | R::Pile { name, .. } => *name = text.trim().to_string(),
        }
        return Ok(());
    }
    let v = parse_si(text, unit)?;
    match (col, r) {
        (Col::X, R::Nail { head, .. } | R::Anchor { head, .. }) => head.0 = v,
        (Col::Z, R::Nail { head, .. } | R::Anchor { head, .. }) => head.1 = v,
        (Col::X, R::Geosynthetic { x1, x2, .. }) => {
            let w = *x2 - *x1;
            *x1 = v;
            *x2 = v + w;
        }
        (Col::Z, R::Geosynthetic { z, .. }) => *z = v,
        (Col::X, R::Pile { x, .. }) => *x = v,
        (
            Col::Z,
            R::Pile {
                z_top, z_bottom, ..
            },
        ) => {
            let h = *z_top - *z_bottom;
            *z_top = v;
            *z_bottom = v - h;
        }
        (Col::Angle, R::Nail { angle, .. } | R::Anchor { angle, .. }) => *angle = v,
        (Col::Length, R::Nail { length, .. }) => *length = v,
        (Col::Length, R::Geosynthetic { x1, x2, .. }) => *x2 = *x1 + v,
        (
            Col::Length,
            R::Pile {
                z_top, z_bottom, ..
            },
        ) => *z_bottom = *z_top - v,
        (
            Col::Spacing,
            R::Nail { spacing, .. } | R::Anchor { spacing, .. } | R::Pile { spacing, .. },
        ) => *spacing = v,
        (
            Col::Resistance,
            R::Nail { tensile, .. } | R::Anchor { tensile, .. } | R::Geosynthetic { tensile, .. },
        ) => *tensile = v,
        (Col::Resistance, R::Pile { shear, .. }) => *shear = v,
        _ => return Err(CellError::NotApplicable),
    }
    Ok(())
}

const SOIL_COLOURS: [[u8; 3]; 6] = [
    [176, 124, 74],
    [112, 128, 150],
    [150, 160, 90],
    [190, 150, 110],
    [130, 100, 140],
    [100, 140, 130],
];

pub fn new_item(m: &Model, f: Family, points: &[u32], lang: Lang) -> Option<Item> {
    let id = Model::next_id(f.ids(m).into_iter());
    let ground = ground_surface(m);
    let (gx0, gx1) = match (ground.first(), ground.last()) {
        (Some(a), Some(b)) => (a.0, b.0),
        _ => (0.0, 10.0),
    };
    let xm = 0.5 * (gx0 + gx1);
    let zm = polyline_z(&ground, xm).unwrap_or(0.0);
    Some(match f {
        Family::Points => {
            let (x, z) = m.points.last().map_or((0.0, 0.0), |p| (p.x + 1.0, p.z));
            Item::Point(Point { id, x, z })
        }
        Family::Soils => Item::Soil(Soil {
            id,
            name: trf(lang, Key::NameSoil, &[&id.to_string()]),
            color: SOIL_COLOURS[(id as usize - 1) % SOIL_COLOURS.len()],
            gamma: 18.0e3,
            gamma_sat: None,
            strength: Strength::MohrCoulomb {
                c: 0.0,
                phi: 30f64.to_radians(),
            },
        }),
        Family::Regions => {
            if points.len() < 3 {
                return None;
            }
            Item::Region(Region {
                id,
                soil: m.soils.first().map_or(1, |s| s.id),
                points: points.to_vec(),
            })
        }
        Family::WaterLines => Item::WaterLine(WaterLine {
            id,
            name: trf(lang, Key::NameWaterLine, &[&id.to_string()]),
            points: vec![(gx0, zm - 2.0), (gx1, zm - 2.0)],
        }),
        Family::Reinforcements => Item::Reinforcement(Reinforcement::Nail {
            id,
            name: trf(lang, Key::NameNail, &[&id.to_string()]),
            head: (xm, zm),
            angle: 15f64.to_radians(),
            length: 6.0,
            spacing: 1.5,
            tensile: 150.0e3,
            bond: 100.0e3,
            diameter: 0.1,
        }),
        Family::Situations => {
            let mut s = m.situations.first().cloned().unwrap_or(Situation {
                id,
                name: String::new(),
                kind: slope::SituationKind::Durable,
                water: Default::default(),
                loads: Vec::new(),
                seismic: None,
                factors: Default::default(),
                inactive_reinforcements: Vec::new(),
                newmark: None,
                seismic_code: None,
            });
            s.id = id;
            s.name = trf(lang, Key::NameSituation, &[&id.to_string()]);
            Item::Situation(s)
        }
    })
}

pub fn add_row(m: &Model, f: Family, points: &[u32], lang: Lang) -> Option<Command> {
    new_item(m, f, points, lang).map(|i| Command::add(m, i))
}

pub fn delete_row(m: &Model, f: Family, row: usize) -> Option<Command> {
    Command::delete(m, f.target(row, m)?)
}

pub fn uses_ru(s: &Situation) -> bool {
    s.water
        .soils
        .iter()
        .any(|o| matches!(o.condition, PoreCondition::Ru { .. }))
}

pub fn row_target(m: &Model, f: Family, row: usize) -> Option<Target> {
    f.target(row, m)
}
