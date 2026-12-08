use slope::{Method, Model, Report, SurfaceResult, TensionCrack};

use super::commands::Command;
use super::format::Unit;
use super::i18n::{tr, Key, Lang};
use super::tables::{display, parse_si, CellError};

pub const DEFAULT_DEPTH: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrackMode {
    None,

    Rankine,

    Given,
}

impl CrackMode {
    pub const ALL: [CrackMode; 3] = [CrackMode::None, CrackMode::Rankine, CrackMode::Given];

    pub fn of(m: &Model) -> CrackMode {
        match &m.tension_crack {
            None => CrackMode::None,
            Some(TensionCrack { depth: None, .. }) => CrackMode::Rankine,
            Some(TensionCrack { depth: Some(_), .. }) => CrackMode::Given,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                CrackMode::None => Key::CrackNone,
                CrackMode::Rankine => Key::CrackRankine,
                CrackMode::Given => Key::CrackGiven,
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrackField {
    Depth,

    Fill,
}

impl CrackField {
    pub fn unit(self) -> Unit {
        match self {
            CrackField::Depth => Unit::Length,
            CrackField::Fill => Unit::None,
        }
    }

    pub fn label(self, lang: Lang) -> String {
        let name = tr(
            lang,
            match self {
                CrackField::Depth => Key::CrackDepth,
                CrackField::Fill => Key::CrackFill,
            },
        );
        match self.unit().symbol() {
            "" => name.to_string(),
            u => format!("{name} [{u}]"),
        }
    }
}

pub fn fields(m: &Model) -> Vec<CrackField> {
    match CrackMode::of(m) {
        CrackMode::None => Vec::new(),
        CrackMode::Rankine => vec![CrackField::Fill],
        CrackMode::Given => vec![CrackField::Depth, CrackField::Fill],
    }
}

pub fn get(m: &Model, f: CrackField, lang: Lang) -> String {
    match (&m.tension_crack, f) {
        (Some(tc), CrackField::Depth) => tc
            .depth
            .map(|d| display(d, Unit::Length, lang))
            .unwrap_or_default(),
        (Some(tc), CrackField::Fill) => display(tc.fill, Unit::None, lang),
        (None, _) => String::new(),
    }
}

pub fn set_mode(m: &Model, mode: CrackMode) -> Option<Command> {
    let fill = m.tension_crack.as_ref().map_or(0.0, |t| t.fill);
    let depth = m.tension_crack.as_ref().and_then(|t| t.depth);
    let after = match mode {
        CrackMode::None => None,
        CrackMode::Rankine => Some(TensionCrack { depth: None, fill }),
        CrackMode::Given => Some(TensionCrack {
            depth: Some(depth.unwrap_or(DEFAULT_DEPTH)),
            fill,
        }),
    };
    Command::set_tension_crack(m, after)
}

pub fn set(m: &Model, f: CrackField, text: &str) -> Result<Option<Command>, CellError> {
    let Some(mut tc) = m.tension_crack.clone() else {
        return Err(CellError::NotApplicable);
    };
    let v = parse_si(text, f.unit())?;
    match f {
        CrackField::Depth if tc.depth.is_some() => tc.depth = Some(v),
        CrackField::Depth => return Err(CellError::NotApplicable),
        CrackField::Fill => tc.fill = v,
    }
    Ok(Command::set_tension_crack(m, Some(tc)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrackLine {
    pub x: f64,
    pub z_bottom: f64,
    pub z_top: f64,

    pub water: Option<f64>,
}

pub fn crack_of(s: &SurfaceResult) -> Option<CrackLine> {
    let c = s.tension_crack.as_ref()?;
    Some(CrackLine {
        x: c.x,
        z_bottom: c.z_bottom,
        z_top: c.z_top,
        water: (c.water_level > c.z_bottom + 1e-3).then_some(c.water_level),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct CrackNote {
    pub method: Option<Method>,
    pub x: String,
    pub z_bottom: String,
    pub z_top: String,
    pub depth: String,
    pub water: String,
    pub thrust: String,
}

pub fn number_after<'a>(msg: &'a str, marker: &str) -> Option<&'a str> {
    let i = msg.find(marker)? + marker.len();
    let rest = &msg[i..];
    let end = rest.find([' ', ',', ')', ';', ':']).unwrap_or(rest.len());
    let v = &rest[..end];
    v.parse::<f64>().is_ok().then_some(v)
}

pub fn message_method(msg: &str) -> Option<Method> {
    Some(match msg.split(':').next()?.trim() {
        "Fellenius" => Method::Fellenius,
        "Bishop" => Method::Bishop,
        "Janbu" => Method::Janbu,
        "Spencer" => Method::Spencer,
        "MorgensternPrice" => Method::MorgensternPrice,
        "FelleniusModified" => Method::FelleniusModified,
        "Perturbations" => Method::Perturbations,
        _ => return None,
    })
}

pub fn parse_crack_note(msg: &str) -> Option<CrackNote> {
    let from = &msg[msg.find("from z = ")?..];
    Some(CrackNote {
        method: message_method(msg),
        x: number_after(msg, "at x = ")?.to_string(),
        z_bottom: number_after(from, "from z = ")?.to_string(),
        z_top: number_after(from, " to ")?.to_string(),
        depth: number_after(msg, "(depth ")?.to_string(),
        water: number_after(msg, "water level ")?.to_string(),
        thrust: number_after(msg, "thrust ")?.to_string(),
    })
}

pub fn crack_water(report: &Report, situation: u32, method: Method) -> Option<f64> {
    let r = super::results_view::method_result(report, situation, method)?;
    crack_of(r.critical.as_ref()?)?.water
}

pub fn crack_text(c: &CrackLine, water: Option<f64>, lang: Lang) -> String {
    let n = |v: f64| super::format::format_number(v, lang);
    let (x, d) = (n(c.x), n(c.z_top - c.z_bottom));
    match water {
        Some(w) => super::i18n::trf(lang, Key::ResCrackWater, &[&x, &d, &n(w)]),
        None => super::i18n::trf(lang, Key::ResCrack, &[&x, &d]),
    }
}
