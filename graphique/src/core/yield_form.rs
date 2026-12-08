use slope::{
    CriticalMechanism, Diagnostic, Mechanism, MechanismGeometry, MechanismKind, MechanismResult,
    Method, Model, Search, SurfaceResult, WorkRates, YieldDesign, YieldDesignReport,
};

use super::commands::Command;
use super::format::{format_number, parse_number, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::palette::{GREEN, MUTED};
use super::tables::{format_pairs, format_plain, parse_choice, parse_pairs, parse_si, CellError};
use super::view::{method_name, Trace};

pub fn auto_text(lang: Lang) -> &'static str {
    tr(lang, Key::YieldAuto)
}

pub fn kind_of(m: &Mechanism) -> MechanismKind {
    match m {
        Mechanism::LogSpiral { .. } => MechanismKind::LogSpiral,
        Mechanism::MultiWedge { .. } => MechanismKind::MultiWedge,
    }
}

pub fn kind_label(k: MechanismKind, lang: Lang) -> &'static str {
    tr(
        lang,
        match k {
            MechanismKind::LogSpiral => Key::MechLogSpiral,
            MechanismKind::MultiWedge => Key::MechMultiWedge,
        },
    )
}

pub fn mechanism_title(i: usize, k: MechanismKind, lang: Lang) -> String {
    trf(
        lang,
        Key::YieldMechanism,
        &[&(i + 1).to_string(), kind_label(k, lang)],
    )
}

pub fn default_mechanism(m: &Model, k: MechanismKind) -> Mechanism {
    match k {
        MechanismKind::LogSpiral => Mechanism::LogSpiral {
            x: (f64::NAN, f64::NAN, 5),
            z: (f64::NAN, f64::NAN, 5),
            exit: (f64::NAN, f64::NAN, 8),
            refine: true,
        },
        MechanismKind::MultiWedge => Mechanism::MultiWedge {
            start: m.calculation.search.clone(),
            method: Method::Spencer,
            vertices: 4,
            interfaces: None,
            optimise: true,
        },
    }
}

fn command(m: &Model, after: Option<YieldDesign>, label: Key) -> Option<Command> {
    Command::set_yield_design(m, after, label, &[])
}

pub fn set_enabled(m: &Model, on: bool) -> Option<Command> {
    if on == m.yield_design.is_some() {
        return None;
    }
    if on {
        let y = YieldDesign {
            mechanisms: vec![default_mechanism(m, MechanismKind::LogSpiral)],
        };
        command(m, Some(y), Key::CmdYieldOn)
    } else {
        command(m, None, Key::CmdYieldOff)
    }
}

fn change(m: &Model, f: impl FnOnce(&mut YieldDesign)) -> Option<Command> {
    let mut y = m.yield_design.clone()?;
    f(&mut y);
    command(m, Some(y), Key::CmdYieldEdit)
}

pub fn add_mechanism(m: &Model, k: MechanismKind) -> Option<Command> {
    let new = default_mechanism(m, k);
    change(m, |y| y.mechanisms.push(new))
}

pub fn remove_mechanism(m: &Model, i: usize) -> Option<Command> {
    change(m, |y| {
        if i < y.mechanisms.len() {
            y.mechanisms.remove(i);
        }
    })
}

fn mechanism(m: &Model, i: usize) -> Result<&Mechanism, CellError> {
    m.yield_design
        .as_ref()
        .and_then(|y| y.mechanisms.get(i))
        .ok_or(CellError::NotApplicable)
}

pub fn set_refine(m: &Model, i: usize, on: bool) -> Option<Command> {
    change(m, |y| match y.mechanisms.get_mut(i) {
        Some(Mechanism::LogSpiral { refine, .. }) => *refine = on,
        Some(Mechanism::MultiWedge { optimise, .. }) => *optimise = on,
        None => {}
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bound {
    From,
    To,
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpiralAxis {
    X,

    Z,

    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YieldField {
    Grid(SpiralAxis, Bound),

    Vertices,

    Interfaces,

    StartPoints,
}

impl YieldField {
    pub fn label(self, lang: Lang) -> String {
        match self {
            YieldField::Grid(a, b) => {
                let axis = tr(
                    lang,
                    match a {
                        SpiralAxis::X => Key::FYieldCentreX,
                        SpiralAxis::Z => Key::FYieldCentreZ,
                        SpiralAxis::Exit => Key::FYieldExit,
                    },
                );
                let part = tr(
                    lang,
                    match b {
                        Bound::From => Key::F3dFrom,
                        Bound::To => Key::F3dTo,
                        Bound::Count => Key::F3dCount,
                    },
                );
                if b == Bound::Count {
                    format!("{axis} — {part}")
                } else {
                    format!("{axis} — {part} [m]")
                }
            }
            YieldField::Vertices => tr(lang, Key::FYieldVertices).into(),
            YieldField::Interfaces => tr(lang, Key::FYieldInterfaces).into(),
            YieldField::StartPoints => tr(lang, Key::FYieldStartPoints).into(),
        }
    }
}

const BOUNDS: [Bound; 3] = [Bound::From, Bound::To, Bound::Count];

pub fn fields(mech: &Mechanism) -> Vec<YieldField> {
    match mech {
        Mechanism::LogSpiral { .. } => [SpiralAxis::X, SpiralAxis::Z, SpiralAxis::Exit]
            .into_iter()
            .flat_map(|a| BOUNDS.map(|b| YieldField::Grid(a, b)))
            .collect(),
        Mechanism::MultiWedge { start, .. } => {
            let mut v = Vec::new();
            match start {
                Search::Polyline { .. } => v.push(YieldField::StartPoints),
                _ => v.push(YieldField::Vertices),
            }
            v.push(YieldField::Interfaces);
            v
        }
    }
}

fn axis(mech: &mut Mechanism, a: SpiralAxis) -> Option<&mut (f64, f64, u32)> {
    match mech {
        Mechanism::LogSpiral { x, z, exit, .. } => Some(match a {
            SpiralAxis::X => x,
            SpiralAxis::Z => z,
            SpiralAxis::Exit => exit,
        }),
        Mechanism::MultiWedge { .. } => None,
    }
}

fn degrees(v: &[f64], lang: Lang) -> String {
    let sep = match lang {
        Lang::Fr => " ; ",
        Lang::En => "; ",
    };
    v.iter()
        .map(|a| format_plain(Unit::Angle.to_display(*a), lang))
        .collect::<Vec<_>>()
        .join(sep)
}

pub fn text(mech: &Mechanism, f: YieldField, lang: Lang) -> String {
    let mut m = mech.clone();
    match (f, &mut m) {
        (YieldField::Grid(a, b), _) => match axis(&mut m, a) {
            Some(r) => match b {
                Bound::Count => r.2.to_string(),
                Bound::From if r.0.is_nan() => auto_text(lang).into(),
                Bound::To if r.1.is_nan() => auto_text(lang).into(),
                Bound::From => format_plain(r.0, lang),
                Bound::To => format_plain(r.1, lang),
            },
            None => String::new(),
        },
        (YieldField::Vertices, Mechanism::MultiWedge { vertices, .. }) => vertices.to_string(),
        (YieldField::Interfaces, Mechanism::MultiWedge { interfaces, .. }) => match interfaces {
            None => tr(lang, Key::YieldVertical).into(),
            Some(v) => degrees(v, lang),
        },
        (
            YieldField::StartPoints,
            Mechanism::MultiWedge {
                start: Search::Polyline { points },
                ..
            },
        ) => format_pairs(points, lang),
        _ => String::new(),
    }
}

fn is_auto(text: &str, lang: Lang) -> bool {
    let t = text.trim();
    t.is_empty() || t.eq_ignore_ascii_case(auto_text(lang)) || t.eq_ignore_ascii_case("auto")
}

fn count(text: &str) -> Result<u32, CellError> {
    text.trim()
        .parse::<u32>()
        .ok()
        .filter(|n| *n >= 1)
        .ok_or_else(|| CellError::NotACount(text.trim().into()))
}

pub fn edited(
    mech: &Mechanism,
    f: YieldField,
    text: &str,
    lang: Lang,
) -> Result<Mechanism, CellError> {
    let mut out = mech.clone();
    match f {
        YieldField::Grid(a, b) => {
            let r = axis(&mut out, a).ok_or(CellError::NotApplicable)?;
            match b {
                Bound::Count => r.2 = count(text)?,
                _ if is_auto(text, lang) => {
                    r.0 = f64::NAN;
                    r.1 = f64::NAN;
                }
                _ => {
                    let v = parse_si(text, Unit::Length)?;
                    let (own, other) = if b == Bound::From {
                        (&mut r.0, &mut r.1)
                    } else {
                        (&mut r.1, &mut r.0)
                    };
                    *own = v;
                    if other.is_nan() {
                        *other = v;
                    }
                }
            }
        }
        YieldField::Vertices => match &mut out {
            Mechanism::MultiWedge { vertices, .. } => *vertices = count(text)?,
            _ => return Err(CellError::NotApplicable),
        },
        YieldField::Interfaces => match &mut out {
            Mechanism::MultiWedge { interfaces, .. } => {
                let t = text.trim();
                *interfaces =
                    if t.is_empty() || t.eq_ignore_ascii_case(tr(lang, Key::YieldVertical)) {
                        None
                    } else {
                        let v: Result<Vec<f64>, CellError> = t
                            .split(';')
                            .map(|a| {
                                parse_number(a)
                                    .map(|d| d.to_radians())
                                    .ok_or_else(|| CellError::BadList(t.into()))
                            })
                            .collect();
                        Some(v?)
                    };
            }
            _ => return Err(CellError::NotApplicable),
        },
        YieldField::StartPoints => match &mut out {
            Mechanism::MultiWedge {
                start: Search::Polyline { points },
                ..
            } => *points = parse_pairs(text)?,
            _ => return Err(CellError::NotApplicable),
        },
    }
    Ok(out)
}

pub fn set_field(
    m: &Model,
    i: usize,
    f: YieldField,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let new = edited(mechanism(m, i)?, f, text, lang)?;
    Ok(change(m, |y| y.mechanisms[i] = new))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartKind {
    Search,

    Polyline,
}

impl StartKind {
    pub const ALL: [StartKind; 2] = [StartKind::Search, StartKind::Polyline];

    pub fn of(s: &Search) -> StartKind {
        match s {
            Search::Polyline { .. } => StartKind::Polyline,
            _ => StartKind::Search,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                StartKind::Search => Key::YieldStartSearch,
                StartKind::Polyline => Key::YieldStartPolyline,
            },
        )
    }
}

pub fn start_choices(lang: Lang) -> Vec<String> {
    StartKind::ALL
        .iter()
        .map(|k| k.label(lang).to_string())
        .collect()
}

pub fn base_of(s: &SurfaceResult, n: usize) -> Vec<(f64, f64)> {
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(s.slices.len() + 1);
    if let Some(f) = s.slices.first() {
        pts.push((f.x_left, f.z_base_left));
    }
    pts.extend(s.slices.iter().map(|sl| (sl.x_right, sl.z_base_right)));
    let n = n.max(1);
    if pts.len() <= n + 1 {
        return pts;
    }
    let last = pts.len() - 1;
    (0..=n)
        .map(|k| pts[(k * last + n / 2) / n])
        .map(|(x, z)| ((x * 100.0).round() / 100.0, (z * 100.0).round() / 100.0))
        .collect()
}

pub fn set_start(
    m: &Model,
    i: usize,
    k: StartKind,
    critical: Option<&SurfaceResult>,
) -> Option<Command> {
    let Ok(Mechanism::MultiWedge {
        start, vertices, ..
    }) = mechanism(m, i)
    else {
        return None;
    };
    if StartKind::of(start) == k {
        return None;
    }
    let new = match k {
        StartKind::Search => m.calculation.search.clone(),
        StartKind::Polyline => Search::Polyline {
            points: base_of(critical?, *vertices as usize),
        },
    };
    change(m, |y| {
        if let Some(Mechanism::MultiWedge { start, .. }) = y.mechanisms.get_mut(i) {
            *start = new;
        }
    })
}

pub fn start_methods() -> &'static [Method] {
    &super::calc_form::METHODS
}

pub fn method_choices(lang: Lang) -> Vec<String> {
    start_methods()
        .iter()
        .map(|m| method_name(*m, lang).to_string())
        .collect()
}

pub fn set_method(
    m: &Model,
    i: usize,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let k = parse_choice(text, &method_choices(lang))
        .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))?;
    let meth = start_methods()[k];
    Ok(change(m, |y| {
        if let Some(Mechanism::MultiWedge { method, .. }) = y.mechanisms.get_mut(i) {
            *method = meth;
        }
    }))
}

pub fn diagnostics(m: &Model) -> Vec<Diagnostic> {
    let Some(y) = &m.yield_design else {
        return Vec::new();
    };
    let sits: Vec<&slope::Situation> = m.situations.iter().collect();
    let mut d = slope::yield_design::check(m, y, &sits);
    d.sort_by_key(|d| match d.level {
        slope::Level::Error => 0,
        slope::Level::Warning => 1,
        slope::Level::Info => 2,
    });
    d
}

pub fn mechanism_result(
    r: &YieldDesignReport,
    situation: u32,
    i: usize,
) -> Option<&MechanismResult> {
    r.situations
        .iter()
        .find(|s| s.situation == situation)
        .or_else(|| r.situations.first())?
        .mechanisms
        .get(i)
}

#[derive(Clone, Debug, PartialEq)]
pub struct YieldRow {
    pub name: String,
    pub fs: String,
    pub required: String,

    pub ratio: Option<f64>,

    pub counts: String,
}

fn fs_text(v: Option<f64>, lang: Lang) -> String {
    v.map_or_else(
        || super::tables::NOT_APPLICABLE.into(),
        |x| format_number(x, lang),
    )
}

pub fn rows(r: &YieldDesignReport, situation: u32, lang: Lang) -> Vec<YieldRow> {
    let Some(s) = r
        .situations
        .iter()
        .find(|s| s.situation == situation)
        .or_else(|| r.situations.first())
    else {
        return Vec::new();
    };
    s.mechanisms
        .iter()
        .enumerate()
        .map(|(i, x)| YieldRow {
            name: mechanism_title(i, x.kind, lang),
            fs: fs_text(x.fs, lang),
            required: format_number(x.required, lang),
            ratio: x.fs.map(|f| f / x.required),
            counts: trf(
                lang,
                Key::YieldCounts,
                &[
                    &x.n_tried.to_string(),
                    &x.n_valid.to_string(),
                    &x.n_failed.to_string(),
                ],
            ),
        })
        .collect()
}

pub fn critical_lines(c: &CriticalMechanism, lang: Lang) -> Vec<(String, String)> {
    let n = |v: f64| format_number(v, lang);
    let pt = |p: (f64, f64)| format!("({} ; {}) m", n(p.0), n(p.1));
    let l = |k: Key| tr(lang, k).to_string();
    let mut v = vec![
        (l(Key::NoteFs), n(c.fs)),
        (l(Key::NoteFsRaw), n(c.fs_raw)),
        (l(Key::NoteEntry), pt(c.entry)),
        (l(Key::NoteExit), pt(c.exit)),
    ];
    match &c.geometry {
        MechanismGeometry::LogSpiral {
            xc, zc, clockwise, ..
        } => {
            v.push((l(Key::YieldCentre), pt((*xc, *zc))));
            v.push((
                l(Key::YieldSense),
                l(if *clockwise {
                    Key::YieldClockwise
                } else {
                    Key::YieldCounterClockwise
                }),
            ));
        }
        MechanismGeometry::MultiWedge { base, angles, .. } => {
            v.push((
                l(Key::YieldBlocks),
                base.len().saturating_sub(1).to_string(),
            ));

            let vertices: Vec<String> = base
                .iter()
                .map(|p| format!("({} ; {})", n(p.0), n(p.1)))
                .collect();
            v.push((l(Key::NoteVertices), vertices.join(" ")));
            if !angles.is_empty() {
                let a: Vec<String> = angles.iter().map(|x| n(x.to_degrees())).collect();
                v.push((tr(lang, Key::FYieldInterfaces).to_string(), a.join(" ; ")));
            }
        }
    }
    v.push((
        l(Key::NoteWeight),
        super::format::format_quantity(c.weight, Unit::LineForce, lang),
    ));
    v.push((l(Key::NoteArea), format!("{} m²", n(c.area))));
    if c.kh != 0.0 || c.kv != 0.0 {
        v.push((
            l(Key::Res3dSeismic),
            format!("kh = {}, kv = {}", n(c.kh), n(c.kv)),
        ));
    }
    v
}

pub fn work_heading(c: &CriticalMechanism, lang: Lang) -> &'static str {
    tr(
        lang,
        match c.geometry {
            MechanismGeometry::LogSpiral { .. } => Key::YieldWorkSpiral,
            MechanismGeometry::MultiWedge { .. } => Key::YieldWorkWedge,
        },
    )
}

pub fn work_lines(w: &WorkRates, lang: Lang) -> Vec<(String, String)> {
    let n = |v: f64| format_number(v * 1e-3, lang);
    [
        (Key::WorkWeight, w.weight),
        (Key::WorkSeismic, w.seismic),
        (Key::WorkLoads, w.loads),
        (Key::WorkWater, w.water),
        (Key::WorkExternal, w.external),
        (Key::WorkDissBase, w.dissipation_base),
        (Key::WorkDissInterfaces, w.dissipation_interfaces),
        (Key::WorkDissipation, w.dissipation),
    ]
    .into_iter()
    .map(|(k, v)| (tr(lang, k).to_string(), n(v)))
    .collect()
}

pub fn note_blocks(
    m: &Model,
    r: Option<&YieldDesignReport>,
    lang: Lang,
) -> Vec<super::note::Block> {
    use super::note::{pairs_table, Block, NoteCell, NoteTable, FIGURE};
    use super::view::{section_list, situation_label, ViewOptions};
    let Some(yd) = &m.yield_design else {
        return Vec::new();
    };
    let mut out = vec![
        Block::Heading(tr(lang, Key::NoteYield).into()),
        Block::SubHeading(tr(lang, Key::NoteSettings).into()),
    ];
    for (i, mech) in yd.mechanisms.iter().enumerate() {
        out.push(Block::Para(mechanism_title(i, kind_of(mech), lang)));
        let mut lines: Vec<(String, String)> = fields(mech)
            .into_iter()
            .map(|f| (f.label(lang), text(mech, f, lang)))
            .collect();
        if let Mechanism::MultiWedge { start, method, .. } = mech {
            lines.push((
                tr(lang, Key::YieldStart).into(),
                StartKind::of(start).label(lang).into(),
            ));
            lines.push((
                tr(lang, Key::YieldMethod).into(),
                method_name(*method, lang).into(),
            ));
        }
        out.push(Block::Table(pairs_table(lines, lang)));
    }
    let Some(r) = r else {
        out.push(Block::Para(tr(lang, Key::NoteNoResults).into()));
        return out;
    };
    for s in &r.situations {
        let sit = m.situation(s.situation);
        let name = sit.map_or_else(|| s.name.clone(), |x| situation_label(x, lang));
        out.push(Block::SubHeading(trf(
            lang,
            Key::NoteSituationTitle,
            &[&s.situation.to_string(), &name],
        )));
        let headers = [
            Key::ColName,
            Key::ColFs,
            Key::ColFsRequired,
            Key::ColRatio,
            Key::ColValid,
        ]
        .iter()
        .map(|k| tr(lang, *k).to_string())
        .collect();
        let table = rows(r, s.situation, lang)
            .into_iter()
            .map(|x| {
                vec![
                    NoteCell::text(x.name),
                    NoteCell::num(x.fs),
                    NoteCell::num(x.required),
                    NoteCell::num(x.ratio.map_or_else(
                        || super::tables::NOT_APPLICABLE.into(),
                        |v| format_number(v, lang),
                    )),
                    NoteCell::text(x.counts),
                ]
            })
            .collect();
        out.push(Block::Table(NoteTable {
            headers,
            rows: table,
        }));
        for (i, x) in s.mechanisms.iter().enumerate() {
            let Some(c) = &x.critical else {
                continue;
            };
            let title = mechanism_title(i, x.kind, lang);
            out.push(Block::Para(format!(
                "{title} — {}",
                tr(lang, Key::YieldCritical)
            )));
            out.push(Block::Table(pairs_table(critical_lines(c, lang), lang)));
            out.push(Block::Para(work_heading(c, lang).into()));
            out.push(Block::Table(pairs_table(work_lines(&c.work, lang), lang)));
            let opts = ViewOptions {
                lang,
                situation: Some(s.situation),
                show_grid: false,
                traces: traces(c, lang),
                ..ViewOptions::default()
            };
            let (list, _) = section_list(FIGURE.0, FIGURE.1, m, None, &opts);
            out.push(Block::Figure {
                list,
                caption: trf(lang, Key::NoteFigYield, &[&name, &title]),
            });
        }
    }
    out
}

pub fn journal_lines(r: &YieldDesignReport, lang: Lang) -> Vec<String> {
    let mut out = Vec::new();
    for s in &r.situations {
        let sit = if s.name.trim().is_empty() {
            s.situation.to_string()
        } else {
            s.name.clone()
        };
        for (i, x) in s.mechanisms.iter().enumerate() {
            let name = mechanism_title(i, x.kind, lang);
            out.push(match x.fs {
                Some(f) => trf(
                    lang,
                    Key::JournalYieldF,
                    &[
                        &sit,
                        &name,
                        &format_number(f, lang),
                        &format_number(f / x.required, lang),
                    ],
                ),
                None => trf(lang, Key::JournalYieldNoF, &[&sit, &name]),
            });
        }
    }
    out
}

fn arrow(p: (f64, f64), d: (f64, f64), len: f64) -> Vec<(f64, f64)> {
    let norm = d.0.hypot(d.1);
    if !(norm > 0.0 && len > 0.0) {
        return Vec::new();
    }
    let (ux, uz) = (d.0 / norm, d.1 / norm);
    let tip = (p.0 + len * ux, p.1 + len * uz);
    let h = 0.35 * len;
    let (c, s) = (25f64.to_radians().cos(), 25f64.to_radians().sin());
    let back = |sg: f64| {
        let (bx, bz) = (-ux, -uz);
        (
            tip.0 + h * (bx * c - sg * bz * s),
            tip.1 + h * (sg * bx * s + bz * c),
        )
    };
    vec![p, tip, back(1.0), tip, back(-1.0)]
}

pub fn rotation_velocity(c: (f64, f64), clockwise: bool, p: (f64, f64)) -> (f64, f64) {
    let (rx, rz) = (p.0 - c.0, p.1 - c.1);
    if clockwise {
        (rz, -rx)
    } else {
        (-rz, rx)
    }
}

pub fn traces(c: &CriticalMechanism, lang: Lang) -> Vec<Trace> {
    let chord = (c.exit.0 - c.entry.0).hypot(c.exit.1 - c.entry.1).max(1e-6);
    let len = 0.08 * chord;
    let label = |k: MechanismKind| {
        trf(
            lang,
            Key::TraceMechanism,
            &[kind_label(k, lang), &format_number(c.fs, lang)],
        )
    };
    let mut out = Vec::new();
    let arrow_trace = |pts: Vec<(f64, f64)>| Trace {
        pts,
        colour: GREEN,
        dash: None,
        label: String::new(),
    };
    match &c.geometry {
        MechanismGeometry::LogSpiral {
            xc,
            zc,
            clockwise,
            points,
            ..
        } => {
            out.push(Trace {
                pts: points.clone(),
                colour: GREEN,
                dash: None,
                label: label(MechanismKind::LogSpiral),
            });

            let n = points.len();
            if n >= 3 {
                for k in 1..=5 {
                    let p = points[k * (n - 1) / 6];
                    let v = rotation_velocity((*xc, *zc), *clockwise, p);
                    let a = arrow(p, v, len);
                    if !a.is_empty() {
                        out.push(arrow_trace(a));
                    }
                }
            }
        }
        MechanismGeometry::MultiWedge {
            base,
            interfaces,
            velocities,
            ..
        } => {
            out.push(Trace {
                pts: base.clone(),
                colour: GREEN,
                dash: None,
                label: label(MechanismKind::MultiWedge),
            });
            for (a, b) in interfaces {
                out.push(Trace {
                    pts: vec![*a, *b],
                    colour: MUTED,
                    dash: Some((3, 2)),
                    label: String::new(),
                });
            }
            for (seg, v) in base.windows(2).zip(velocities) {
                let mid = (0.5 * (seg[0].0 + seg[1].0), 0.5 * (seg[0].1 + seg[1].1));
                let a = arrow(mid, *v, len);
                if !a.is_empty() {
                    out.push(arrow_trace(a));
                }
            }
        }
    }
    out
}
