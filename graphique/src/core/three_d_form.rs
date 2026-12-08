use slope::{
    Calculation3d, Columns, CylinderEnds, Diagnostic, Extent, Method, Method3dResult, Model,
    Report3d, Search3d, Surface3d, Surface3dResult,
};

use super::format::{format_number, parse_number, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::project::{Project, Setting3d, StudyEdit};
use super::tables::{format_plain, CellError, NOT_APPLICABLE};
use super::view::{ground_surface, method_name};

pub const METHODS_3D: [Method; 2] = [Method::Fellenius, Method::Bishop];

pub fn default_setting(m: &Model) -> Setting3d {
    let g = ground_surface(m);
    let (mut x0, mut x1, mut z0, mut z1) = (0.0f64, 10.0f64, 0.0f64, 1.0f64);
    if let (Some(a), Some(b)) = (g.first(), g.last()) {
        x0 = a.0;
        x1 = b.0;
        z0 = g.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        z1 = g.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    }
    let w = (x1 - x0).max(1.0);
    let h = (z1 - z0).max(1.0);
    let r = |v: f64| (v * 100.0).round() / 100.0;
    Setting3d {
        extent: Extent::default(),
        calculation: Calculation3d {
            methods: vec![Method::Bishop],
            search: Search3d::EllipsoidGrid {
                x: (r(x0 + 0.25 * w), r(x0 + 0.75 * w), 5),
                z: (r(z1 + 0.25 * h), r(z1 + 1.5 * h), 4),
                r: (r(1.2 * h), r(3.0 * h), 4),
                ratio: (2.0, 2.0, 1),
                yc: 0.0,
                refine: false,
            },
            columns: Columns { nx: 30, ny: 30 },
        },
    }
}

fn change(p: &Project, label: Key, f: impl FnOnce(&mut Setting3d)) -> Option<StudyEdit> {
    let id = p.section_id();
    let mut t = p.setting_3d()?.clone();
    f(&mut t);
    if Some(&t) == p.setting_3d() {
        return None;
    }
    let mut after = p.state().clone();
    after.set_setting(id, Some(t));
    Some(StudyEdit {
        label,
        args: vec![id.to_string()],
        after,
        focus: None,
    })
}

pub fn set_enabled(p: &Project, on: bool) -> Option<StudyEdit> {
    if on == p.setting_3d().is_some() {
        return None;
    }
    let id = p.section_id();
    let mut after = p.state().clone();
    after.set_setting(id, on.then(|| default_setting(p.model())));
    Some(StudyEdit {
        label: if on { Key::Cmd3dOn } else { Key::Cmd3dOff },
        args: vec![id.to_string()],
        after,
        focus: None,
    })
}

pub fn set_method(p: &Project, m: Method, on: bool) -> Option<StudyEdit> {
    change(p, Key::Cmd3dEdit, |t| {
        let ms = &mut t.calculation.methods;
        if on && !ms.contains(&m) {
            ms.push(m);
            ms.sort_by_key(|x| METHODS_3D.iter().position(|y| y == x));
        } else if !on {
            ms.retain(|x| *x != m);
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchKind {
    Ellipsoid,
    Cylinder,
    Grid,
}

impl SearchKind {
    pub const ALL: [SearchKind; 3] = [
        SearchKind::Grid,
        SearchKind::Ellipsoid,
        SearchKind::Cylinder,
    ];

    pub fn of(s: &Search3d) -> SearchKind {
        match s {
            Search3d::Surface {
                surface: Surface3d::Ellipsoid { .. },
            } => SearchKind::Ellipsoid,
            Search3d::Surface {
                surface: Surface3d::Cylinder { .. },
            } => SearchKind::Cylinder,
            Search3d::EllipsoidGrid { .. } => SearchKind::Grid,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                SearchKind::Ellipsoid => Key::Search3dEllipsoid,
                SearchKind::Cylinder => Key::Search3dCylinder,
                SearchKind::Grid => Key::Search3dGrid,
            },
        )
    }
}

pub fn search_choices(lang: Lang) -> Vec<String> {
    SearchKind::ALL
        .iter()
        .map(|k| k.label(lang).to_string())
        .collect()
}

fn mid(a: (f64, f64, u32)) -> f64 {
    0.5 * (a.0 + a.1)
}

fn representative(s: &Search3d) -> Surface3d {
    match s {
        Search3d::Surface { surface } => *surface,
        Search3d::EllipsoidGrid {
            x, z, r, ratio, yc, ..
        } => {
            let rr = mid(*r);
            Surface3d::Ellipsoid {
                xc: mid(*x),
                yc: *yc,
                zc: mid(*z),
                ax: rr,
                ay: mid(*ratio) * rr,
                az: rr,
            }
        }
    }
}

pub fn set_search_kind(p: &Project, k: SearchKind) -> Option<StudyEdit> {
    change(p, Key::Cmd3dEdit, |t| {
        if SearchKind::of(&t.calculation.search) == k {
            return;
        }
        let s = representative(&t.calculation.search);
        let (xc, yc, zc, r, ay) = match s {
            Surface3d::Ellipsoid {
                xc, yc, zc, ax, ay, ..
            } => (xc, yc, zc, ax, ay),
            Surface3d::Cylinder {
                xc, zc, r, y1, y2, ..
            } => (xc, 0.5 * (y1 + y2), zc, r, 0.5 * (y2 - y1) + r),
        };
        let rd = |v: f64| (v * 100.0).round() / 100.0;
        t.calculation.search = match k {
            SearchKind::Ellipsoid => Search3d::Surface {
                surface: Surface3d::Ellipsoid {
                    xc,
                    yc,
                    zc,
                    ax: r,
                    ay,
                    az: r,
                },
            },
            SearchKind::Cylinder => Search3d::Surface {
                surface: Surface3d::Cylinder {
                    xc,
                    zc,
                    r,
                    y1: rd(yc - 0.5 * ay),
                    y2: rd(yc + 0.5 * ay),
                    ends: CylinderEnds::Ellipsoidal {
                        length: rd(0.25 * ay),
                    },
                },
            },
            SearchKind::Grid => Search3d::EllipsoidGrid {
                x: (rd(xc - 0.5 * r), rd(xc + 0.5 * r), 3),
                z: (rd(zc - 0.5 * r), rd(zc + 0.5 * r), 3),
                r: (rd(0.75 * r), rd(1.25 * r), 3),
                ratio: (rd(ay / r), rd(ay / r), 1),
                yc,
                refine: false,
            },
        };
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndsKind {
    Ellipsoidal,
    PlanarSmooth,
    PlanarResisting,
}

impl EndsKind {
    pub const ALL: [EndsKind; 3] = [
        EndsKind::Ellipsoidal,
        EndsKind::PlanarSmooth,
        EndsKind::PlanarResisting,
    ];

    pub fn of(e: &CylinderEnds) -> EndsKind {
        match e {
            CylinderEnds::Ellipsoidal { .. } => EndsKind::Ellipsoidal,
            CylinderEnds::Planar { resisting: false } => EndsKind::PlanarSmooth,
            CylinderEnds::Planar { resisting: true } => EndsKind::PlanarResisting,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                EndsKind::Ellipsoidal => Key::Ends3dEllipsoidal,
                EndsKind::PlanarSmooth => Key::Ends3dSmooth,
                EndsKind::PlanarResisting => Key::Ends3dResisting,
            },
        )
    }
}

pub fn ends_choices(lang: Lang) -> Vec<String> {
    EndsKind::ALL
        .iter()
        .map(|k| k.label(lang).to_string())
        .collect()
}

pub fn set_ends(p: &Project, k: EndsKind) -> Option<StudyEdit> {
    change(p, Key::Cmd3dEdit, |t| {
        if let Search3d::Surface {
            surface: Surface3d::Cylinder { r, ends, .. },
        } = &mut t.calculation.search
        {
            if EndsKind::of(ends) != k {
                *ends = match k {
                    EndsKind::Ellipsoidal => CylinderEnds::Ellipsoidal {
                        length: (*r * 50.0).round() / 100.0,
                    },
                    EndsKind::PlanarSmooth => CylinderEnds::Planar { resisting: false },
                    EndsKind::PlanarResisting => CylinderEnds::Planar { resisting: true },
                };
            }
        }
    })
}

pub fn set_refine(p: &Project, on: bool) -> Option<StudyEdit> {
    change(p, Key::Cmd3dEdit, |t| {
        if let Search3d::EllipsoidGrid { refine, .. } = &mut t.calculation.search {
            *refine = on;
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    From,
    To,
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Z,
    R,
    Ratio,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field3d {
    YMin,
    YMax,
    Nx,
    Ny,
    Xc,
    Yc,
    Zc,
    Ax,
    Ay,
    Az,
    Radius,
    Y1,
    Y2,
    EndLength,
    Grid(Axis, Part),
}

impl Field3d {
    pub fn label(self, lang: Lang) -> String {
        let k = match self {
            Field3d::YMin => Key::F3dYMin,
            Field3d::YMax => Key::F3dYMax,
            Field3d::Nx => Key::F3dNx,
            Field3d::Ny => Key::F3dNy,
            Field3d::Xc => Key::F3dXc,
            Field3d::Yc => Key::F3dYc,
            Field3d::Zc => Key::F3dZc,
            Field3d::Ax => Key::F3dAx,
            Field3d::Ay => Key::F3dAy,
            Field3d::Az => Key::F3dAz,
            Field3d::Radius => Key::F3dR,
            Field3d::Y1 => Key::F3dY1,
            Field3d::Y2 => Key::F3dY2,
            Field3d::EndLength => Key::F3dEndLength,
            Field3d::Grid(a, part) => {
                let axis = tr(
                    lang,
                    match a {
                        Axis::X => Key::F3dGridX,
                        Axis::Z => Key::F3dGridZ,
                        Axis::R => Key::F3dGridR,
                        Axis::Ratio => Key::F3dGridRatio,
                    },
                );
                let p = tr(
                    lang,
                    match part {
                        Part::From => Key::F3dFrom,
                        Part::To => Key::F3dTo,
                        Part::Count => Key::F3dCount,
                    },
                );
                return format!("{axis} {p}");
            }
        };
        tr(lang, k).to_string()
    }
}

pub fn fields(t: &Setting3d) -> Vec<Field3d> {
    use Field3d as F;
    let mut v = vec![F::YMin, F::YMax];
    match &t.calculation.search {
        Search3d::Surface {
            surface: Surface3d::Ellipsoid { .. },
        } => v.extend([F::Xc, F::Yc, F::Zc, F::Ax, F::Ay, F::Az]),
        Search3d::Surface {
            surface: Surface3d::Cylinder { ends, .. },
        } => {
            v.extend([F::Xc, F::Zc, F::Radius, F::Y1, F::Y2]);
            if matches!(ends, CylinderEnds::Ellipsoidal { .. }) {
                v.push(F::EndLength);
            }
        }
        Search3d::EllipsoidGrid { .. } => {
            for a in [Axis::X, Axis::Z, Axis::R, Axis::Ratio] {
                for part in [Part::From, Part::To, Part::Count] {
                    v.push(F::Grid(a, part));
                }
            }
            v.push(F::Yc);
        }
    }
    v.extend([F::Nx, F::Ny]);
    v
}

fn axis_mut(s: &mut Search3d, a: Axis) -> Option<&mut (f64, f64, u32)> {
    match s {
        Search3d::EllipsoidGrid { x, z, r, ratio, .. } => Some(match a {
            Axis::X => x,
            Axis::Z => z,
            Axis::R => r,
            Axis::Ratio => ratio,
        }),
        _ => None,
    }
}

fn value(t: &Setting3d, f: Field3d) -> Option<Option<f64>> {
    let s = &t.calculation.search;
    Some(Some(match (f, s) {
        (Field3d::YMin, _) => return Some(t.extent.y_min),
        (Field3d::YMax, _) => return Some(t.extent.y_max),
        (Field3d::Grid(a, part), Search3d::EllipsoidGrid { .. }) => {
            let mut s = s.clone();
            let ax = *axis_mut(&mut s, a)?;
            match part {
                Part::From => ax.0,
                Part::To => ax.1,
                Part::Count => return None,
            }
        }
        (Field3d::Yc, Search3d::EllipsoidGrid { yc, .. }) => *yc,
        (f, Search3d::Surface { surface }) => match (f, *surface) {
            (Field3d::Xc, Surface3d::Ellipsoid { xc, .. } | Surface3d::Cylinder { xc, .. }) => xc,
            (Field3d::Zc, Surface3d::Ellipsoid { zc, .. } | Surface3d::Cylinder { zc, .. }) => zc,
            (Field3d::Yc, Surface3d::Ellipsoid { yc, .. }) => yc,
            (Field3d::Ax, Surface3d::Ellipsoid { ax, .. }) => ax,
            (Field3d::Ay, Surface3d::Ellipsoid { ay, .. }) => ay,
            (Field3d::Az, Surface3d::Ellipsoid { az, .. }) => az,
            (Field3d::Radius, Surface3d::Cylinder { r, .. }) => r,
            (Field3d::Y1, Surface3d::Cylinder { y1, .. }) => y1,
            (Field3d::Y2, Surface3d::Cylinder { y2, .. }) => y2,
            (
                Field3d::EndLength,
                Surface3d::Cylinder {
                    ends: CylinderEnds::Ellipsoidal { length },
                    ..
                },
            ) => length,
            _ => return None,
        },
        _ => return None,
    }))
}

pub fn text(t: &Setting3d, f: Field3d, lang: Lang) -> String {
    match f {
        Field3d::Nx => return t.calculation.columns.nx.to_string(),
        Field3d::Ny => return t.calculation.columns.ny.to_string(),
        Field3d::Grid(a, Part::Count) => {
            let mut s = t.calculation.search.clone();
            return axis_mut(&mut s, a).map_or_else(|| NOT_APPLICABLE.into(), |x| x.2.to_string());
        }
        _ => {}
    }
    match value(t, f) {
        Some(Some(v)) => format_plain(v, lang),
        _ => NOT_APPLICABLE.into(),
    }
}

pub fn set(p: &Project, f: Field3d, text: &str) -> Result<Option<StudyEdit>, CellError> {
    let Some(t0) = p.setting_3d() else {
        return Ok(None);
    };
    let s = text.trim();
    let count = || -> Result<u32, CellError> {
        s.parse::<u32>()
            .map_err(|_| CellError::NotANumber(s.to_string()))
    };
    let num = || -> Result<f64, CellError> {
        parse_number(s)
            .map(|v| Unit::Length.from_display(v))
            .ok_or_else(|| CellError::NotANumber(s.to_string()))
    };
    let mut t = t0.clone();
    match f {
        Field3d::YMin | Field3d::YMax => {
            let v = if s.is_empty() || s == NOT_APPLICABLE {
                None
            } else {
                Some(num()?)
            };
            if f == Field3d::YMin {
                t.extent.y_min = v;
            } else {
                t.extent.y_max = v;
            }
        }
        Field3d::Nx => t.calculation.columns.nx = count()?,
        Field3d::Ny => t.calculation.columns.ny = count()?,
        Field3d::Grid(a, part) => {
            let ax = axis_mut(&mut t.calculation.search, a).ok_or(CellError::NotApplicable)?;
            match part {
                Part::From => ax.0 = num()?,
                Part::To => ax.1 = num()?,
                Part::Count => ax.2 = count()?,
            }
        }
        _ => {
            let v = num()?;
            match &mut t.calculation.search {
                Search3d::EllipsoidGrid { yc, .. } if f == Field3d::Yc => *yc = v,
                Search3d::Surface { surface } => match (f, surface) {
                    (
                        Field3d::Xc,
                        Surface3d::Ellipsoid { xc, .. } | Surface3d::Cylinder { xc, .. },
                    ) => *xc = v,
                    (
                        Field3d::Zc,
                        Surface3d::Ellipsoid { zc, .. } | Surface3d::Cylinder { zc, .. },
                    ) => *zc = v,
                    (Field3d::Yc, Surface3d::Ellipsoid { yc, .. }) => *yc = v,
                    (Field3d::Ax, Surface3d::Ellipsoid { ax, .. }) => *ax = v,
                    (Field3d::Ay, Surface3d::Ellipsoid { ay, .. }) => *ay = v,
                    (Field3d::Az, Surface3d::Ellipsoid { az, .. }) => *az = v,
                    (Field3d::Radius, Surface3d::Cylinder { r, .. }) => *r = v,
                    (Field3d::Y1, Surface3d::Cylinder { y1, .. }) => *y1 = v,
                    (Field3d::Y2, Surface3d::Cylinder { y2, .. }) => *y2 = v,
                    (
                        Field3d::EndLength,
                        Surface3d::Cylinder {
                            ends: CylinderEnds::Ellipsoidal { length },
                            ..
                        },
                    ) => *length = v,
                    _ => return Err(CellError::NotApplicable),
                },
                _ => return Err(CellError::NotApplicable),
            }
        }
    }
    Ok(change(p, Key::Cmd3dEdit, |x| *x = t))
}

pub fn diagnostics(p: &Project) -> Vec<Diagnostic> {
    let Some(sp) = p.slope3d() else {
        return Vec::new();
    };
    let mut d = slope::validate_3d(&sp);
    d.sort_by_key(|d| match d.level {
        slope::Level::Error => 0,
        slope::Level::Warning => 1,
        slope::Level::Info => 2,
    });
    d
}

pub fn method_result_3d(
    r: &Report3d,
    situation: u32,
    m: Option<Method>,
) -> Option<&Method3dResult> {
    let s = r
        .situations
        .iter()
        .find(|s| s.situation == situation)
        .or_else(|| r.situations.first())?;
    match m {
        Some(m) => s
            .methods
            .iter()
            .find(|x| x.method == m)
            .or_else(|| s.methods.first()),
        None => s.methods.first(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row3d {
    pub method: Method,
    pub name: String,
    pub fs: String,
    pub required: String,

    pub ratio: Option<f64>,
    pub valid: String,
}

pub fn rows(r: &Report3d, situation: u32, lang: Lang) -> Vec<Row3d> {
    let Some(s) = r
        .situations
        .iter()
        .find(|s| s.situation == situation)
        .or_else(|| r.situations.first())
    else {
        return Vec::new();
    };
    s.methods
        .iter()
        .map(|m| Row3d {
            method: m.method,
            name: method_name(m.method, lang).to_string(),
            fs: m
                .fs
                .map_or_else(|| NOT_APPLICABLE.into(), |v| format_number(v, lang)),
            required: format_number(m.required, lang),
            ratio: m.ratio(),
            valid: trf(
                lang,
                Key::Res3dSurfaces,
                &[
                    &m.trials.len().to_string(),
                    &m.n_valid.to_string(),
                    &m.n_failed.to_string(),
                ],
            ),
        })
        .collect()
}

pub fn surface_lines(s: &Surface3d, lang: Lang) -> Vec<(String, String)> {
    let n = |v: f64| format_number(v, lang);
    let l = |k: Key| tr(lang, k).to_string();
    match *s {
        Surface3d::Ellipsoid {
            xc,
            yc,
            zc,
            ax,
            ay,
            az,
        } => vec![
            (l(Key::Res3dKind), l(Key::Search3dEllipsoid)),
            (
                l(Key::Res3dCentre),
                format!("({} ; {} ; {}) m", n(xc), n(yc), n(zc)),
            ),
            (
                l(Key::Res3dAxes),
                format!("{} ; {} ; {} m", n(ax), n(ay), n(az)),
            ),
        ],
        Surface3d::Cylinder {
            xc,
            zc,
            r,
            y1,
            y2,
            ends,
        } => vec![
            (l(Key::Res3dKind), l(Key::Search3dCylinder)),
            (l(Key::Res3dAxis), format!("({} ; {}) m", n(xc), n(zc))),
            (l(Key::F3dR), format!("{} m", n(r))),
            (l(Key::Res3dSpan), format!("{} → {} m", n(y1), n(y2))),
            (
                l(Key::Res3dEnds),
                match ends {
                    CylinderEnds::Ellipsoidal { length } => {
                        format!("{} ({} m)", EndsKind::Ellipsoidal.label(lang), n(length))
                    }
                    e => EndsKind::of(&e).label(lang).to_string(),
                },
            ),
        ],
    }
}

pub fn critical_lines(c: &Surface3dResult, lang: Lang) -> Vec<(String, String)> {
    let n = |v: f64| format_number(v, lang);
    let l = |k: Key| tr(lang, k).to_string();
    let mut v = surface_lines(&c.surface, lang);
    v.push((
        l(Key::Res3dXRange),
        format!("{} → {} m", n(c.x_range.0), n(c.x_range.1)),
    ));
    v.push((
        l(Key::Res3dYRange),
        format!("{} → {} m", n(c.y_range.0), n(c.y_range.1)),
    ));
    v.push((l(Key::Res3dVolume), format!("{} m³", n(c.volume))));
    v.push((
        l(Key::Res3dWeight),
        format!("{} kN", n(Unit::Force.to_display(c.weight))),
    ));
    v.push((
        l(Key::Res3dDirection),
        l(if c.direction > 0.0 {
            Key::Res3dTowardPlus
        } else {
            Key::Res3dTowardMinus
        }),
    ));
    v.push((
        l(Key::Res3dColumns),
        trf(
            lang,
            Key::Res3dColumnsValue,
            &[&c.columns.len().to_string(), &c.iterations.to_string()],
        ),
    ));
    if c.seismic != (0.0, 0.0) {
        v.push((
            l(Key::Res3dSeismic),
            format!("kh = {} ; kv = {}", n(c.seismic.0), n(c.seismic.1)),
        ));
    }
    if c.end_moment != 0.0 {
        v.push((
            l(Key::Res3dEndMoment),
            format!("{} kN·m", n(Unit::Force.to_display(c.end_moment))),
        ));
    }
    v
}

pub fn note_blocks(
    m: &Model,
    t: &Setting3d,
    r: Option<&Report3d>,
    lang: Lang,
) -> Vec<super::note::Block> {
    use super::note::{pairs_table, Block, NoteCell, NoteTable, FIGURE};
    let mut out = vec![
        Block::Heading(tr(lang, Key::Note3d).into()),
        Block::SubHeading(tr(lang, Key::NoteSettings).into()),
        Block::Table(pairs_table(
            fields(t)
                .into_iter()
                .map(|f| (f.label(lang), text(t, f, lang)))
                .collect(),
            lang,
        )),
    ];
    let Some(r) = r else {
        out.push(Block::Para(tr(lang, Key::NoteNoResults).into()));
        return out;
    };
    for s in &r.situations {
        let name = m
            .situation(s.situation)
            .map_or_else(|| s.name.clone(), |x| super::view::situation_label(x, lang));
        out.push(Block::SubHeading(trf(
            lang,
            Key::NoteSituationTitle,
            &[&s.situation.to_string(), &name],
        )));
        let headers = [
            Key::ColMethod,
            Key::ColFs,
            Key::ColFsRequired,
            Key::ColRatio,
            Key::ColValid,
        ]
        .iter()
        .map(|k| tr(lang, *k).to_string())
        .collect();
        let rows = rows(r, s.situation, lang)
            .into_iter()
            .map(|x| {
                vec![
                    NoteCell::text(x.name),
                    NoteCell::num(x.fs),
                    NoteCell::num(x.required),
                    NoteCell::num(
                        x.ratio
                            .map_or_else(|| NOT_APPLICABLE.into(), |v| format_number(v, lang)),
                    ),
                    NoteCell::text(x.valid),
                ]
            })
            .collect();
        out.push(Block::Table(NoteTable { headers, rows }));
        let Some(mr) = s.methods.iter().find(|x| x.critical.is_some()) else {
            continue;
        };
        if let Some(c) = &mr.critical {
            out.push(Block::Table(pairs_table(critical_lines(c, lang), lang)));
        }
        out.push(Block::Figure {
            list: super::view3d::axonometric_list(
                FIGURE,
                m,
                t,
                Some(mr),
                &super::view3d::Camera::default(),
                super::view3d::Colouring::default(),
                lang,
            ),
            caption: trf(lang, Key::NoteFig3d, &[&name, method_name(mr.method, lang)]),
        });
    }
    out
}

pub fn journal_lines(r: &Report3d, lang: Lang) -> Vec<String> {
    let mut out = Vec::new();
    for s in &r.situations {
        for m in &s.methods {
            out.push(match m.fs {
                Some(fs) => trf(
                    lang,
                    Key::Journal3dFs,
                    &[
                        &format!("{} — {}", s.situation, s.name),
                        method_name(m.method, lang),
                        &format_number(fs, lang),
                        &format_number(fs / m.required, lang),
                        &m.n_valid.to_string(),
                    ],
                ),
                None => trf(
                    lang,
                    Key::Journal3dNoFs,
                    &[
                        &format!("{} — {}", s.situation, s.name),
                        method_name(m.method, lang),
                    ],
                ),
            });
        }
    }
    out
}
