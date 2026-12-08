use slope::seismic::{coefficients, G, R_SLOPE};
use slope::{
    GroundMotion, Method, Model, Newmark, PoreCondition, Search, SeismicCode, Situation, SoilWater,
    SurfaceGeometry, SurfaceResult,
};

use super::calc_form::METHODS;
use super::commands::{Command, Item};
use super::format::{format_number, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::palette::PINK;
use super::pore_grid::{csv_rows, grid_text};
use super::tables::{
    format_pairs, format_plain, parse_choice, parse_pairs, parse_si, CellError, NOT_APPLICABLE,
};
use super::view::{
    circle_arc_world, circle_ground_ends, ground_surface, method_name, polyline_z, Trace,
};

fn situation(m: &Model, sit: u32) -> Result<&Situation, CellError> {
    m.situation(sit).ok_or(CellError::NotApplicable)
}

fn command(m: &Model, s: Situation) -> Option<Command> {
    Command::set(m, Item::Situation(s))
}

pub fn grid_choices(m: &Model) -> Vec<String> {
    std::iter::once(NOT_APPLICABLE.to_string())
        .chain(m.pore_grids.iter().map(grid_text))
        .collect()
}

pub fn grid_text_of(m: &Model, s: &Situation) -> String {
    s.water
        .grid
        .and_then(|g| m.pore_grid(g))
        .map_or_else(|| NOT_APPLICABLE.to_string(), grid_text)
}

pub fn set_grid(m: &Model, sit: u32, text: &str) -> Result<Option<Command>, CellError> {
    let mut s = situation(m, sit)?.clone();
    let i = parse_choice(text, &grid_choices(m))
        .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))?;
    s.water.grid = if i == 0 {
        None
    } else {
        Some(m.pore_grids[i - 1].id)
    };
    Ok(command(m, s))
}

pub fn condition_choices(m: &Model, lang: Lang) -> Vec<String> {
    let mut v = vec![
        tr(lang, Key::SoilWaterSituation).to_string(),
        tr(lang, Key::TreeDry).to_string(),
        tr(lang, Key::SoilWaterRu).to_string(),
    ];
    v.extend(
        m.water_lines
            .iter()
            .map(|w| trf(lang, Key::SoilWaterLine, &[&w.id.to_string(), &w.name])),
    );
    v.extend(
        m.pore_grids
            .iter()
            .map(|g| trf(lang, Key::SoilWaterGrid, &[&g.id.to_string(), &g.name])),
    );
    v
}

pub fn soil_condition(s: &Situation, soil: u32) -> Option<&PoreCondition> {
    s.water
        .soils
        .iter()
        .find(|w| w.soil == soil)
        .map(|w| &w.condition)
}

pub fn condition_text(m: &Model, c: Option<&PoreCondition>, lang: Lang) -> String {
    let choices = condition_choices(m, lang);
    let i = match c {
        None => 0,
        Some(PoreCondition::Dry) => 1,
        Some(PoreCondition::Ru { .. }) => 2,
        Some(PoreCondition::Line { line }) => {
            match m.water_lines.iter().position(|w| w.id == *line) {
                Some(i) => 3 + i,
                None => return trf(lang, Key::TreeWaterOn, &[&line.to_string()]),
            }
        }
        Some(PoreCondition::Grid { grid }) => {
            match m.pore_grids.iter().position(|g| g.id == *grid) {
                Some(i) => 3 + m.water_lines.len() + i,
                None => return trf(lang, Key::TreeGridOn, &[&grid.to_string()]),
            }
        }
    };
    choices[i].clone()
}

pub fn water_soils(m: &Model) -> Vec<u32> {
    m.soils
        .iter()
        .filter(|s| m.regions.iter().any(|r| r.soil == s.id))
        .map(|s| s.id)
        .collect()
}

pub fn set_soil_condition(
    m: &Model,
    sit: u32,
    soil: u32,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let mut s = situation(m, sit)?.clone();
    let i = parse_choice(text, &condition_choices(m, lang))
        .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))?;
    let nl = m.water_lines.len();
    let c = match i {
        0 => None,
        1 => Some(PoreCondition::Dry),
        2 => Some(match soil_condition(&s, soil) {
            Some(PoreCondition::Ru { ru }) => PoreCondition::Ru { ru: *ru },
            _ => PoreCondition::Ru { ru: 0.0 },
        }),
        k if k < 3 + nl => Some(PoreCondition::Line {
            line: m.water_lines[k - 3].id,
        }),
        k => Some(PoreCondition::Grid {
            grid: m.pore_grids[k - 3 - nl].id,
        }),
    };
    let at = s.water.soils.iter().position(|w| w.soil == soil);
    match (at, c) {
        (Some(i), None) => {
            s.water.soils.remove(i);
        }
        (Some(i), Some(c)) => s.water.soils[i].condition = c,
        (None, Some(c)) => s.water.soils.push(SoilWater { soil, condition: c }),
        (None, None) => {}
    }
    Ok(command(m, s))
}

pub fn ru_text(s: &Situation, soil: u32, lang: Lang) -> String {
    match soil_condition(s, soil) {
        Some(PoreCondition::Ru { ru }) => format_plain(*ru, lang),
        _ => NOT_APPLICABLE.into(),
    }
}

pub fn set_soil_ru(
    m: &Model,
    sit: u32,
    soil: u32,
    text: &str,
) -> Result<Option<Command>, CellError> {
    let mut s = situation(m, sit)?.clone();
    let v = parse_si(text, Unit::None)?;
    match s.water.soils.iter_mut().find(|w| w.soil == soil) {
        Some(SoilWater {
            condition: PoreCondition::Ru { ru },
            ..
        }) => *ru = v,
        _ => return Err(CellError::NotApplicable),
    }
    Ok(command(m, s))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CodeField {
    Ag,
    S,
    St,
    R,
    VerticalRatio,
}

impl CodeField {
    pub const ALL: [CodeField; 5] = [
        CodeField::Ag,
        CodeField::S,
        CodeField::St,
        CodeField::R,
        CodeField::VerticalRatio,
    ];

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                CodeField::Ag => Key::CodeAg,
                CodeField::S => Key::CodeS,
                CodeField::St => Key::CodeSt,
                CodeField::R => Key::CodeR,
                CodeField::VerticalRatio => Key::CodeVerticalRatio,
            },
        )
    }

    fn get(self, c: &SeismicCode) -> f64 {
        match self {
            CodeField::Ag => c.ag,
            CodeField::S => c.s,
            CodeField::St => c.st,
            CodeField::R => c.r,
            CodeField::VerticalRatio => c.vertical_ratio,
        }
    }

    fn put(self, c: &mut SeismicCode, v: f64) {
        match self {
            CodeField::Ag => c.ag = v,
            CodeField::S => c.s = v,
            CodeField::St => c.st = v,
            CodeField::R => c.r = v,
            CodeField::VerticalRatio => c.vertical_ratio = v,
        }
    }
}

pub fn set_code_enabled(m: &Model, sit: u32, on: bool) -> Option<Command> {
    let mut s = m.situation(sit)?.clone();
    match (on, s.seismic_code.take()) {
        (true, None) => {
            s.seismic = None;
            s.seismic_code = Some(Box::new(SeismicCode {
                ag: 0.1 * G,
                s: 1.2,
                st: 1.0,
                r: R_SLOPE,
                vertical_ratio: 0.9,
            }));
        }
        (true, Some(c)) => s.seismic_code = Some(c),
        (false, Some(c)) => {
            let (kh, kv) = coefficients(&c);
            s.seismic = Some(slope::Seismic { kh, kv });
        }
        (false, None) => {}
    }
    command(m, s)
}

pub fn code_text(s: &Situation, f: CodeField, lang: Lang) -> String {
    s.seismic_code
        .as_deref()
        .map_or_else(|| NOT_APPLICABLE.into(), |c| format_plain(f.get(c), lang))
}

pub fn set_code_field(
    m: &Model,
    sit: u32,
    f: CodeField,
    text: &str,
) -> Result<Option<Command>, CellError> {
    let mut s = situation(m, sit)?.clone();
    let v = parse_si(text, Unit::None)?;
    let c = s
        .seismic_code
        .as_deref_mut()
        .ok_or(CellError::NotApplicable)?;
    f.put(c, v);
    Ok(command(m, s))
}

pub fn code_coefficients(s: &Situation, lang: Lang) -> Option<String> {
    let (kh, kv) = coefficients(s.seismic_code.as_deref()?);
    Some(trf(
        lang,
        Key::CodeCoefficients,
        &[&format_number(kh, lang), &format_number(kv, lang)],
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MotionKind {
    Accelerogram,
    AmbraseysMenu1988,
    Jibson2007,
    Jibson2007Magnitude,
    Jibson2007Arias,
    Jibson2007AriasRatio,
}

impl MotionKind {
    pub const ALL: [MotionKind; 6] = [
        MotionKind::Accelerogram,
        MotionKind::AmbraseysMenu1988,
        MotionKind::Jibson2007,
        MotionKind::Jibson2007Magnitude,
        MotionKind::Jibson2007Arias,
        MotionKind::Jibson2007AriasRatio,
    ];

    pub fn of(g: &GroundMotion) -> MotionKind {
        match g {
            GroundMotion::Accelerogram { .. } => MotionKind::Accelerogram,
            GroundMotion::AmbraseysMenu1988 { .. } => MotionKind::AmbraseysMenu1988,
            GroundMotion::Jibson2007 { .. } => MotionKind::Jibson2007,
            GroundMotion::Jibson2007Magnitude { .. } => MotionKind::Jibson2007Magnitude,
            GroundMotion::Jibson2007Arias { .. } => MotionKind::Jibson2007Arias,
            GroundMotion::Jibson2007AriasRatio { .. } => MotionKind::Jibson2007AriasRatio,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                MotionKind::Accelerogram => Key::MotionAccelerogram,
                MotionKind::AmbraseysMenu1988 => Key::MotionAmbraseys,
                MotionKind::Jibson2007 => Key::MotionJibson,
                MotionKind::Jibson2007Magnitude => Key::MotionJibsonM,
                MotionKind::Jibson2007Arias => Key::MotionJibsonArias,
                MotionKind::Jibson2007AriasRatio => Key::MotionJibsonAriasRatio,
            },
        )
    }
}

pub fn motion_choices(lang: Lang) -> Vec<String> {
    MotionKind::ALL
        .iter()
        .map(|k| k.label(lang).to_string())
        .collect()
}

pub fn method_choices(lang: Lang) -> Vec<String> {
    METHODS
        .iter()
        .map(|m| method_name(*m, lang).to_string())
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NewmarkField {
    Method,
    Motion,

    AMax,
    Magnitude,

    Arias,

    Dt,

    Record,
}

impl NewmarkField {
    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                NewmarkField::Method => Key::NewmarkMethod,
                NewmarkField::Motion => Key::NewmarkMotion,
                NewmarkField::AMax => Key::NewmarkAMax,
                NewmarkField::Magnitude => Key::NewmarkMagnitude,
                NewmarkField::Arias => Key::NewmarkArias,
                NewmarkField::Dt => Key::NewmarkDt,
                NewmarkField::Record => Key::NewmarkRecord,
            },
        )
    }

    pub fn is_choice(self) -> bool {
        matches!(self, NewmarkField::Method | NewmarkField::Motion)
    }
}

pub fn newmark_fields(n: &Newmark) -> Vec<NewmarkField> {
    use NewmarkField as F;
    let mut v = vec![F::Method, F::Motion];
    v.extend_from_slice(match n.motion {
        GroundMotion::Accelerogram { .. } => &[F::Dt, F::Record][..],
        GroundMotion::AmbraseysMenu1988 { .. } | GroundMotion::Jibson2007 { .. } => &[F::AMax],
        GroundMotion::Jibson2007Magnitude { .. } => &[F::AMax, F::Magnitude],
        GroundMotion::Jibson2007Arias { .. } => &[F::Arias],
        GroundMotion::Jibson2007AriasRatio { .. } => &[F::AMax, F::Arias],
    });
    v
}

fn a_max_of(g: &GroundMotion) -> Option<f64> {
    match g {
        GroundMotion::Accelerogram { acc, .. } => acc.iter().map(|a| a.abs()).reduce(f64::max),
        GroundMotion::AmbraseysMenu1988 { a_max }
        | GroundMotion::Jibson2007 { a_max }
        | GroundMotion::Jibson2007Magnitude { a_max, .. }
        | GroundMotion::Jibson2007AriasRatio { a_max, .. } => Some(*a_max),
        GroundMotion::Jibson2007Arias { .. } => None,
    }
}

fn arias_of(g: &GroundMotion) -> Option<f64> {
    match g {
        GroundMotion::Jibson2007Arias { arias }
        | GroundMotion::Jibson2007AriasRatio { arias, .. } => Some(*arias),
        _ => None,
    }
}

pub fn newmark_text(n: &Newmark, f: NewmarkField, lang: Lang) -> String {
    let num = |v: f64| format_plain(v, lang);
    match (f, &n.motion) {
        (NewmarkField::Method, _) => method_name(n.method, lang).into(),
        (NewmarkField::Motion, g) => MotionKind::of(g).label(lang).into(),
        (NewmarkField::Magnitude, GroundMotion::Jibson2007Magnitude { magnitude, .. }) => {
            num(*magnitude)
        }
        (NewmarkField::Dt, GroundMotion::Accelerogram { dt, .. }) => num(*dt),
        (NewmarkField::Record, GroundMotion::Accelerogram { dt, acc }) => trf(
            lang,
            Key::NewmarkRecordText,
            &[
                &acc.len().to_string(),
                &format_number(dt * acc.len() as f64, lang),
                &format_number(a_max_of(&n.motion).unwrap_or(0.0), lang),
            ],
        ),
        (NewmarkField::AMax, g) => a_max_of(g).map_or_else(|| NOT_APPLICABLE.into(), num),
        (NewmarkField::Arias, g) => arias_of(g).map_or_else(|| NOT_APPLICABLE.into(), num),
        _ => NOT_APPLICABLE.into(),
    }
}

pub fn set_newmark_enabled(m: &Model, sit: u32, on: bool) -> Option<Command> {
    let mut s = m.situation(sit)?.clone();
    if on == s.newmark.is_some() {
        return None;
    }
    s.newmark = on.then(|| {
        Box::new(Newmark {
            method: m
                .calculation
                .methods
                .first()
                .copied()
                .unwrap_or(Method::Bishop),
            surface: None,
            motion: GroundMotion::Jibson2007 { a_max: 0.1 * G },
        })
    });
    command(m, s)
}

pub fn with_motion(g: &GroundMotion, k: MotionKind) -> Option<GroundMotion> {
    if MotionKind::of(g) == k {
        return Some(g.clone());
    }
    let a_max = a_max_of(g).unwrap_or(0.1 * G);
    let arias = arias_of(g).unwrap_or(1.0);
    Some(match k {
        MotionKind::Accelerogram => return None,
        MotionKind::AmbraseysMenu1988 => GroundMotion::AmbraseysMenu1988 { a_max },
        MotionKind::Jibson2007 => GroundMotion::Jibson2007 { a_max },
        MotionKind::Jibson2007Magnitude => GroundMotion::Jibson2007Magnitude {
            a_max,
            magnitude: 6.5,
        },
        MotionKind::Jibson2007Arias => GroundMotion::Jibson2007Arias { arias },
        MotionKind::Jibson2007AriasRatio => GroundMotion::Jibson2007AriasRatio { a_max, arias },
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceKind {
    Critical,
    Circle,
    Polyline,
}

impl SurfaceKind {
    pub const ALL: [SurfaceKind; 3] = [
        SurfaceKind::Critical,
        SurfaceKind::Circle,
        SurfaceKind::Polyline,
    ];

    pub fn of(n: &Newmark) -> SurfaceKind {
        match n.surface {
            Some(Search::Circle { .. }) => SurfaceKind::Circle,
            Some(Search::Polyline { .. }) => SurfaceKind::Polyline,
            _ => SurfaceKind::Critical,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                SurfaceKind::Critical => Key::NewmarkSurfaceCriticalChoice,
                SurfaceKind::Circle => Key::NewmarkSurfaceCircle,
                SurfaceKind::Polyline => Key::NewmarkSurfacePolyline,
            },
        )
    }
}

pub fn surface_choices(lang: Lang) -> Vec<String> {
    SurfaceKind::ALL
        .iter()
        .map(|k| k.label(lang).to_string())
        .collect()
}

pub fn default_surface(
    m: &Model,
    k: SurfaceKind,
    critical: Option<&SurfaceResult>,
) -> Option<Search> {
    if let Some(c) = critical {
        match (k, &c.surface) {
            (SurfaceKind::Circle, SurfaceGeometry::Circle { xc, zc, r }) => {
                return Some(Search::Circle {
                    xc: *xc,
                    zc: *zc,
                    r: *r,
                })
            }
            (SurfaceKind::Polyline, SurfaceGeometry::Polyline { points }) => {
                return Some(Search::Polyline {
                    points: points.clone(),
                })
            }
            (SurfaceKind::Polyline, SurfaceGeometry::Circle { xc, zc, r }) => {
                let pts = circle_arc_world((*xc, *zc), *r, c.entry, c.exit, 6);
                let mut pts: Vec<(f64, f64)> = pts.iter().map(|p| round2(*p)).collect();
                pts.sort_by(|a, b| a.0.total_cmp(&b.0));
                pts.dedup_by(|a, b| a.0 == b.0);
                return Some(Search::Polyline { points: pts });
            }
            _ => {}
        }
    }
    let g = ground_surface(m);
    let (first, last) = (g.first()?, g.last()?);
    let w = last.0 - first.0;
    let (xa, xb) = (first.0 + 0.3 * w, first.0 + 0.7 * w);
    let (za, zb) = (polyline_z(&g, xa)?, polyline_z(&g, xb)?);
    let h = (g.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max)
        - g.iter().map(|p| p.1).fold(f64::INFINITY, f64::min))
    .max(1.0);
    match k {
        SurfaceKind::Critical => None,
        SurfaceKind::Circle => {
            let xc = 0.5 * (xa + xb);
            let zc = za.max(zb) + h;
            let r = ((xa - xc).powi(2) + (za - zc).powi(2))
                .sqrt()
                .max(((xb - xc).powi(2) + (zb - zc).powi(2)).sqrt());
            let (xc, zc) = round2((xc, zc));
            Some(Search::Circle {
                xc,
                zc,
                r: (r * 100.0).round() / 100.0,
            })
        }
        SurfaceKind::Polyline => Some(Search::Polyline {
            points: vec![
                round2((xa, za)),
                round2((0.5 * (xa + xb), za.min(zb) - 0.3 * h)),
                round2((xb, zb)),
            ],
        }),
    }
}

fn round2((x, z): (f64, f64)) -> (f64, f64) {
    ((x * 100.0).round() / 100.0, (z * 100.0).round() / 100.0)
}

pub fn set_newmark_surface(
    m: &Model,
    sit: u32,
    k: SurfaceKind,
    critical: Option<&SurfaceResult>,
) -> Option<Command> {
    let mut s = m.situation(sit)?.clone();
    let n = s.newmark.as_deref_mut()?;
    if SurfaceKind::of(n) == k {
        return None;
    }
    n.surface = match k {
        SurfaceKind::Critical => None,
        _ => Some(default_surface(m, k, critical)?),
    };
    command(m, s)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurfaceField {
    Xc,
    Zc,
    R,

    Vertices,
}

impl SurfaceField {
    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                SurfaceField::Xc => Key::F3dXc,
                SurfaceField::Zc => Key::F3dZc,
                SurfaceField::R => Key::F3dR,
                SurfaceField::Vertices => Key::ColVertices,
            },
        )
    }
}

pub fn surface_fields(n: &Newmark) -> Vec<SurfaceField> {
    match n.surface {
        Some(Search::Circle { .. }) => vec![SurfaceField::Xc, SurfaceField::Zc, SurfaceField::R],
        Some(Search::Polyline { .. }) => vec![SurfaceField::Vertices],
        _ => Vec::new(),
    }
}

pub fn surface_text(n: &Newmark, f: SurfaceField, lang: Lang) -> String {
    match (&n.surface, f) {
        (Some(Search::Circle { xc, .. }), SurfaceField::Xc) => format_plain(*xc, lang),
        (Some(Search::Circle { zc, .. }), SurfaceField::Zc) => format_plain(*zc, lang),
        (Some(Search::Circle { r, .. }), SurfaceField::R) => format_plain(*r, lang),
        (Some(Search::Polyline { points }), SurfaceField::Vertices) => format_pairs(points, lang),
        _ => NOT_APPLICABLE.into(),
    }
}

pub fn set_surface_field(
    m: &Model,
    sit: u32,
    f: SurfaceField,
    text: &str,
) -> Result<Option<Command>, CellError> {
    let mut s = situation(m, sit)?.clone();
    let n = s.newmark.as_deref_mut().ok_or(CellError::NotApplicable)?;
    match (&mut n.surface, f) {
        (Some(Search::Circle { xc, .. }), SurfaceField::Xc) => *xc = parse_si(text, Unit::Length)?,
        (Some(Search::Circle { zc, .. }), SurfaceField::Zc) => *zc = parse_si(text, Unit::Length)?,
        (Some(Search::Circle { r, .. }), SurfaceField::R) => *r = parse_si(text, Unit::Length)?,
        (Some(Search::Polyline { points }), SurfaceField::Vertices) => *points = parse_pairs(text)?,
        _ => return Err(CellError::NotApplicable),
    }
    Ok(command(m, s))
}

pub fn newmark_trace(m: &Model, sit: Option<u32>, lang: Lang) -> Option<Trace> {
    let n = m.situation(sit?)?.newmark.as_deref()?;
    let pts = match n.surface.as_ref()? {
        Search::Circle { xc, zc, r } => {
            let (a, b) = circle_ground_ends(&ground_surface(m), (*xc, *zc), *r)?;
            circle_arc_world((*xc, *zc), *r, a, b, 96)
        }
        Search::Polyline { points } => points.clone(),
        _ => return None,
    };
    Some(Trace {
        pts,
        colour: PINK,
        dash: Some((4, 2)),
        label: tr(lang, Key::NewmarkTraceLabel).into(),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum NewmarkError {
    Cell(CellError),

    ImportFirst,

    UnevenTime(String),

    TooShort,
}

impl From<CellError> for NewmarkError {
    fn from(e: CellError) -> Self {
        NewmarkError::Cell(e)
    }
}

impl NewmarkError {
    pub fn message(&self, lang: Lang) -> String {
        match self {
            NewmarkError::Cell(e) => e.message(lang),
            NewmarkError::ImportFirst => tr(lang, Key::NewmarkImportFirst).into(),
            NewmarkError::UnevenTime(l) => trf(lang, Key::NewmarkUnevenTime, &[l]),
            NewmarkError::TooShort => tr(lang, Key::NewmarkTooShort).into(),
        }
    }
}

pub fn set_newmark_field(
    m: &Model,
    sit: u32,
    f: NewmarkField,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, NewmarkError> {
    let mut s = situation(m, sit)?.clone();
    let n = s.newmark.as_deref_mut().ok_or(CellError::NotApplicable)?;
    let pick = |opts: Vec<String>| {
        parse_choice(text, &opts).ok_or_else(|| CellError::UnknownChoice(text.trim().into()))
    };
    let num = || parse_si(text, Unit::None);
    match (f, &mut n.motion) {
        (NewmarkField::Method, _) => n.method = METHODS[pick(method_choices(lang))?],
        (NewmarkField::Motion, g) => {
            let k = MotionKind::ALL[pick(motion_choices(lang))?];
            *g = with_motion(g, k).ok_or(NewmarkError::ImportFirst)?;
        }
        (
            NewmarkField::AMax,
            GroundMotion::AmbraseysMenu1988 { a_max }
            | GroundMotion::Jibson2007 { a_max }
            | GroundMotion::Jibson2007Magnitude { a_max, .. }
            | GroundMotion::Jibson2007AriasRatio { a_max, .. },
        ) => *a_max = num()?,
        (NewmarkField::Magnitude, GroundMotion::Jibson2007Magnitude { magnitude, .. }) => {
            *magnitude = num()?
        }
        (
            NewmarkField::Arias,
            GroundMotion::Jibson2007Arias { arias }
            | GroundMotion::Jibson2007AriasRatio { arias, .. },
        ) => *arias = num()?,
        (NewmarkField::Dt, GroundMotion::Accelerogram { dt, .. }) => *dt = num()?,
        _ => return Err(CellError::NotApplicable.into()),
    }
    Ok(command(m, s))
}

pub fn parse_accelerogram(text: &str, in_g: bool) -> Result<(f64, Vec<f64>), NewmarkError> {
    let rows = csv_rows(text, 2)?;
    if rows.len() < 2 {
        return Err(NewmarkError::TooShort);
    }
    let (t0, dt) = (rows[0][0], rows[1][0] - rows[0][0]);
    if dt.is_nan() || dt <= 0.0 {
        return Err(NewmarkError::UnevenTime(format!(
            "{} ; {}",
            rows[1][0], rows[1][1]
        )));
    }
    for (i, r) in rows.iter().enumerate() {
        if (r[0] - (t0 + i as f64 * dt)).abs() > 1e-6 * dt {
            return Err(NewmarkError::UnevenTime(format!("{} ; {}", r[0], r[1])));
        }
    }
    let k = if in_g { G } else { 1.0 };
    Ok((dt, rows.iter().map(|r| r[1] * k).collect()))
}

pub fn import_accelerogram(
    m: &Model,
    sit: u32,
    text: &str,
    in_g: bool,
) -> Result<Option<Command>, NewmarkError> {
    let (dt, acc) = parse_accelerogram(text, in_g)?;
    let mut s = situation(m, sit)?.clone();
    let method = s.newmark.as_ref().map_or_else(
        || {
            m.calculation
                .methods
                .first()
                .copied()
                .unwrap_or(Method::Bishop)
        },
        |n| n.method,
    );
    let surface = s.newmark.as_ref().and_then(|n| n.surface.clone());
    s.newmark = Some(Box::new(Newmark {
        method,
        surface,
        motion: GroundMotion::Accelerogram { dt, acc },
    }));
    Ok(command(m, s))
}
