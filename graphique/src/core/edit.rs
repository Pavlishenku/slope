use slope::{Load, LoadNature, Model, Point, Region, Reinforcement, WaterLine};

use super::commands::{Command, Edit, Item};
use super::display::{DisplayList, Marker, Prim, Role};
use super::entity::Target;
use super::format::{format_number, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::palette::{BG_TOP, YELLOW};
use super::pick::{segment_distance, LINE_RADIUS, POINT_RADIUS};
use super::raster::{pixel_of, text_width};
use super::snap::{Edge, Snap, SnapKind};
use super::view::{
    ground_surface, into_slope, line_load_shape, polyline_z, reinforcement_shape, strip_load_shape,
    ReinforcementShape, Transform,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Select,

    Point,

    Region,

    Water,

    Load,

    Reinforcement,
}

impl Tool {
    pub const ALL: [Tool; 6] = [
        Tool::Select,
        Tool::Point,
        Tool::Region,
        Tool::Water,
        Tool::Load,
        Tool::Reinforcement,
    ];

    pub fn key(self) -> char {
        match self {
            Tool::Select => 'S',
            Tool::Point => 'P',
            Tool::Region => 'R',
            Tool::Water => 'W',
            Tool::Load => 'L',
            Tool::Reinforcement => 'N',
        }
    }

    pub fn label(self) -> Key {
        match self {
            Tool::Select => Key::ToolSelect,
            Tool::Point => Key::ToolPoint,
            Tool::Region => Key::ToolRegion,
            Tool::Water => Key::ToolWater,
            Tool::Load => Key::ToolLoad,
            Tool::Reinforcement => Key::ToolReinforcement,
        }
    }

    pub fn hint(self) -> Key {
        match self {
            Tool::Select => Key::HintSelect,
            Tool::Point => Key::HintPoint,
            Tool::Region => Key::HintRegion,
            Tool::Water => Key::HintWater,
            Tool::Load => Key::HintLoad,
            Tool::Reinforcement => Key::HintReinforcement,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BarKind {
    #[default]
    Nail,
    Anchor,
    Geosynthetic,
    Pile,
}

impl BarKind {
    pub const ALL: [BarKind; 4] = [
        BarKind::Nail,
        BarKind::Anchor,
        BarKind::Geosynthetic,
        BarKind::Pile,
    ];

    pub fn label(self) -> Key {
        match self {
            BarKind::Nail => Key::ReinfNail,
            BarKind::Anchor => Key::ReinfAnchor,
            BarKind::Geosynthetic => Key::ReinfGeosynthetic,
            BarKind::Pile => Key::ReinfPile,
        }
    }

    pub fn by_clicks(self) -> bool {
        matches!(self, BarKind::Nail | BarKind::Anchor)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum EditError {
    NotIncreasing,

    RepeatedVertex,

    TooFewVertices(usize),

    ZeroLength,

    WrongSide,

    OutsideGround,
    NoSituation,
    NoSoil,

    Missing,
}

impl EditError {
    pub fn message(&self, lang: Lang) -> String {
        match self {
            EditError::NotIncreasing => tr(lang, Key::EditNotIncreasing).into(),
            EditError::RepeatedVertex => tr(lang, Key::EditRepeatedVertex).into(),
            EditError::TooFewVertices(n) => trf(lang, Key::EditTooFew, &[&n.to_string()]),
            EditError::ZeroLength => tr(lang, Key::EditZeroLength).into(),
            EditError::WrongSide => tr(lang, Key::EditWrongSide).into(),
            EditError::OutsideGround => tr(lang, Key::EditOutsideGround).into(),
            EditError::NoSituation => tr(lang, Key::EditNoSituation).into(),
            EditError::NoSoil => tr(lang, Key::EditNoSoil).into(),
            EditError::Missing => tr(lang, Key::EditMissing).into(),
        }
    }
}

pub const SAME: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionStep {
    Added,

    Closed,
}

pub fn region_click(verts: &mut Vec<Snap>, s: Snap) -> Result<RegionStep, EditError> {
    let same = |v: &Snap| {
        (s.point.is_some() && v.point == s.point)
            || ((v.x - s.x).abs() <= SAME && (v.z - s.z).abs() <= SAME)
    };
    let at = match s.draft {
        Some(i) => Some(i),
        None => verts.iter().position(same),
    };
    match at {
        Some(0) if verts.len() >= 3 => Ok(RegionStep::Closed),
        Some(_) => Err(EditError::RepeatedVertex),
        None => {
            verts.push(s);
            Ok(RegionStep::Added)
        }
    }
}

pub fn region_command(m: &Model, verts: &[Snap], soil: Option<u32>) -> Result<Command, EditError> {
    if verts.len() < 3 {
        return Err(EditError::TooFewVertices(3));
    }
    let soil = soil
        .filter(|id| m.soil(*id).is_some())
        .ok_or(EditError::NoSoil)?;
    let mut next = Model::next_id(m.points.iter().map(|p| p.id));
    let mut edits = Vec::new();
    let mut ids = Vec::new();
    let mut added: Vec<(u32, (f64, f64))> = Vec::new();
    let mut regions: Vec<Region> = m.regions.clone();
    let mut touched: Vec<usize> = Vec::new();
    for v in verts {
        let existing = v.point.filter(|id| m.point(*id).is_some()).or_else(|| {
            m.points
                .iter()
                .find(|p| (p.x - v.x).abs() <= SAME && (p.z - v.z).abs() <= SAME)
                .map(|p| p.id)
        });
        let id = match existing {
            Some(id) => id,
            None => {
                let id = next;
                next += 1;
                edits.push(Edit::Insert {
                    index: m.points.len() + added.len(),
                    item: Item::Point(Point { id, x: v.x, z: v.z }),
                });

                if let Some(Edge::Region { region, .. }) = v.edge {
                    let at = (v.x, v.z);
                    insert_on_edge(m, &added, &mut regions, &mut touched, region, id, at);
                }
                added.push((id, (v.x, v.z)));
                id
            }
        };
        ids.push(id);
    }
    if ids.iter().enumerate().any(|(i, a)| ids[..i].contains(a)) {
        return Err(EditError::RepeatedVertex);
    }
    touched.sort_unstable();
    touched.dedup();
    for i in touched {
        edits.push(Edit::Replace {
            index: i,
            before: Item::Region(m.regions[i].clone()),
            after: Item::Region(regions[i].clone()),
        });
    }
    let rid = Model::next_id(m.regions.iter().map(|r| r.id));
    edits.push(Edit::Insert {
        index: m.regions.len(),
        item: Item::Region(Region {
            id: rid,
            soil,
            points: ids,
        }),
    });
    Ok(Command::batch(
        Key::CmdDrawRegion,
        &[rid.to_string()],
        edits,
        Some(Target::Region(rid)),
        None,
    ))
}

fn insert_on_edge(
    m: &Model,
    added: &[(u32, (f64, f64))],
    regions: &mut [Region],
    touched: &mut Vec<usize>,
    region: u32,
    id: u32,
    p: (f64, f64),
) {
    let Some(ri) = regions.iter().position(|r| r.id == region) else {
        return;
    };

    let pos = |pid: u32| -> Option<(f64, f64)> {
        m.point(pid)
            .map(|q| (q.x, q.z))
            .or_else(|| added.iter().find(|a| a.0 == pid).map(|a| a.1))
    };
    let r = &mut regions[ri];
    let n = r.points.len();
    let mut best: Option<(f64, usize)> = None;
    for i in 0..n {
        let (Some(a), Some(b)) = (pos(r.points[i]), pos(r.points[(i + 1) % n])) else {
            continue;
        };
        let d = segment_distance(p, a, b);
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, i));
        }
    }
    if let Some((d, i)) = best {
        if d <= 1e-6 {
            r.points.insert(i + 1, id);
            touched.push(ri);
        }
    }
}

pub fn water_click(pts: &mut Vec<(f64, f64)>, x: f64, z: f64) -> Result<(), EditError> {
    if pts.last().is_some_and(|l| x <= l.0 + SAME) {
        return Err(EditError::NotIncreasing);
    }
    pts.push((x, z));
    Ok(())
}

pub fn water_command(m: &Model, pts: &[(f64, f64)], lang: Lang) -> Result<Command, EditError> {
    if pts.len() < 2 {
        return Err(EditError::TooFewVertices(2));
    }
    if pts.windows(2).any(|w| w[1].0 <= w[0].0) {
        return Err(EditError::NotIncreasing);
    }
    let id = Model::next_id(m.water_lines.iter().map(|w| w.id));
    Ok(Command::add(
        m,
        Item::WaterLine(WaterLine {
            id,
            name: trf(lang, Key::NameWaterLine, &[&id.to_string()]),
            points: pts.to_vec(),
        }),
    ))
}

pub fn insert_water_vertex(m: &Model, id: u32, x: f64, z: f64) -> Result<Command, EditError> {
    let w = m.water_line(id).ok_or(EditError::Missing)?;
    if w.points.iter().any(|p| (p.0 - x).abs() <= SAME) {
        return Err(EditError::NotIncreasing);
    }
    let at = w
        .points
        .iter()
        .position(|p| p.0 > x)
        .unwrap_or(w.points.len());
    let mut after = w.clone();
    after.points.insert(at, (x, z));
    Command::replace_with(
        m,
        Item::WaterLine(after),
        Key::CmdAddVertex,
        &[id.to_string()],
        None,
    )
    .ok_or(EditError::Missing)
}

pub fn move_water_vertex(
    m: &Model,
    id: u32,
    index: usize,
    x: f64,
    z: f64,
) -> Result<Option<Command>, EditError> {
    let w = m.water_line(id).ok_or(EditError::Missing)?;
    if index >= w.points.len() {
        return Err(EditError::Missing);
    }
    let left = index.checked_sub(1).map(|i| w.points[i].0);
    let right = w.points.get(index + 1).map(|p| p.0);
    if left.is_some_and(|l| x <= l + SAME) || right.is_some_and(|r| x >= r - SAME) {
        return Err(EditError::NotIncreasing);
    }
    let mut after = w.clone();
    after.points[index] = (x, z);
    Ok(Command::replace_with(
        m,
        Item::WaterLine(after),
        Key::CmdMoveVertex,
        &[id.to_string()],
        Some(Target::WaterLine(id)),
    ))
}

pub fn bar_geometry(head: (f64, f64), end: (f64, f64), side: f64) -> Result<(f64, f64), EditError> {
    let (dx, dz) = (end.0 - head.0, end.1 - head.1);
    let length = dx.hypot(dz);
    if length <= SAME {
        return Err(EditError::ZeroLength);
    }
    let along = side * dx;
    if along <= SAME {
        return Err(EditError::WrongSide);
    }
    Ok(((-dz).atan2(along), length))
}

pub fn bar_command(
    m: &Model,
    kind: BarKind,
    head: (f64, f64),
    end: (f64, f64),
    lang: Lang,
) -> Result<Command, EditError> {
    let side = into_slope(&ground_surface(m));
    let (angle, length) = bar_geometry(head, end, side)?;
    let id = Model::next_id(m.reinforcements.iter().map(|r| r.id()));
    let r = match kind {
        BarKind::Anchor => Reinforcement::Anchor {
            id,
            name: trf(lang, Key::NameAnchor, &[&id.to_string()]),
            head,
            angle,
            free_length: 0.5 * length,
            bond_length: 0.5 * length,
            spacing: 2.0,
            tensile: 500.0e3,
            bond: 150.0e3,
            diameter: 0.15,
            prestress: 0.0,
        },
        _ => Reinforcement::Nail {
            id,
            name: trf(lang, Key::NameNail, &[&id.to_string()]),
            head,
            angle,
            length,
            spacing: 1.5,
            tensile: 150.0e3,
            bond: 100.0e3,
            diameter: 0.1,
        },
    };
    Ok(Command::add(m, Item::Reinforcement(r)))
}

pub fn geosynthetic_command(
    m: &Model,
    a: (f64, f64),
    b: (f64, f64),
    lang: Lang,
) -> Result<Command, EditError> {
    let (x1, x2) = (a.0.min(b.0), a.0.max(b.0));
    if x2 - x1 <= SAME {
        return Err(EditError::ZeroLength);
    }
    let id = Model::next_id(m.reinforcements.iter().map(|r| r.id()));
    Ok(Command::add(
        m,
        Item::Reinforcement(Reinforcement::Geosynthetic {
            id,
            name: trf(lang, Key::NameGeosynthetic, &[&id.to_string()]),
            z: a.1,
            x1,
            x2,
            tensile: 40.0e3,
            interface: 0.8,
        }),
    ))
}

pub fn pile_command(
    m: &Model,
    a: (f64, f64),
    b: (f64, f64),
    lang: Lang,
) -> Result<Command, EditError> {
    let (top, bottom) = (a.1.max(b.1), a.1.min(b.1));
    if top - bottom <= SAME {
        return Err(EditError::ZeroLength);
    }
    let id = Model::next_id(m.reinforcements.iter().map(|r| r.id()));
    Ok(Command::add(
        m,
        Item::Reinforcement(Reinforcement::Pile {
            id,
            name: trf(lang, Key::NamePile, &[&id.to_string()]),
            x: a.0,
            z_top: top,
            z_bottom: bottom,
            spacing: 1.5,
            shear: 100.0e3,
            soil_pressure: None,
        }),
    ))
}

pub fn reinforcement_head(r: &Reinforcement) -> (f64, f64) {
    match r {
        Reinforcement::Nail { head, .. } | Reinforcement::Anchor { head, .. } => *head,
        Reinforcement::Geosynthetic { z, x1, .. } => (*x1, *z),
        Reinforcement::Pile { x, z_top, .. } => (*x, *z_top),
    }
}

pub fn move_reinforcement(
    m: &Model,
    id: u32,
    to: (f64, f64),
) -> Result<Option<Command>, EditError> {
    let r = m.reinforcement(id).ok_or(EditError::Missing)?;
    let mut after = r.clone();
    match &mut after {
        Reinforcement::Nail { head, .. } | Reinforcement::Anchor { head, .. } => *head = to,
        Reinforcement::Geosynthetic { z, x1, x2, .. } => {
            let w = *x2 - *x1;
            *x1 = to.0;
            *x2 = to.0 + w;
            *z = to.1;
        }
        Reinforcement::Pile {
            x, z_top, z_bottom, ..
        } => {
            let h = *z_top - *z_bottom;
            *x = to.0;
            *z_top = to.1;
            *z_bottom = to.1 - h;
        }
    }
    Ok(Command::replace_with(
        m,
        Item::Reinforcement(after),
        Key::CmdMoveReinforcement,
        &[id.to_string()],
        Some(Target::Reinforcement(id)),
    ))
}

fn ground_range(m: &Model) -> Option<(f64, f64)> {
    let g = ground_surface(m);
    Some((g.first()?.0, g.last()?.0))
}

fn situation_loads(
    m: &Model,
    sit: Option<u32>,
    label: Key,
    args: &[String],
    f: impl FnOnce(&mut Vec<Load>) -> Result<(), EditError>,
) -> Result<Command, EditError> {
    let s = sit
        .and_then(|id| m.situation(id))
        .ok_or(EditError::NoSituation)?;
    let mut after = s.clone();
    f(&mut after.loads)?;
    Command::replace_with(m, Item::Situation(after), label, args, None).ok_or(EditError::Missing)
}

pub const STRIP_Q: f64 = 10.0e3;

pub const LINE_F: f64 = 10.0e3;

pub fn strip_load_command(
    m: &Model,
    sit: Option<u32>,
    x1: f64,
    x2: f64,
) -> Result<Command, EditError> {
    let (a, b) = (x1.min(x2), x1.max(x2));
    if b - a <= SAME {
        return Err(EditError::ZeroLength);
    }
    let (g0, g1) = ground_range(m).ok_or(EditError::OutsideGround)?;
    if a < g0 - SAME || b > g1 + SAME {
        return Err(EditError::OutsideGround);
    }
    let sid = sit.unwrap_or(0).to_string();
    situation_loads(m, sit, Key::CmdAddLoad, &[sid], |loads| {
        loads.push(Load::Strip {
            x1: a,
            x2: b,
            q1: STRIP_Q,
            q2: STRIP_Q,
            nature: LoadNature::Variable,
        });
        Ok(())
    })
}

pub fn line_load_command(m: &Model, sit: Option<u32>, x: f64) -> Result<Command, EditError> {
    let (g0, g1) = ground_range(m).ok_or(EditError::OutsideGround)?;
    if x < g0 - SAME || x > g1 + SAME {
        return Err(EditError::OutsideGround);
    }
    let sid = sit.unwrap_or(0).to_string();
    situation_loads(m, sit, Key::CmdAddLoad, &[sid], |loads| {
        loads.push(Load::Line {
            x,
            fx: 0.0,
            fz: LINE_F,
            nature: LoadNature::Variable,
        });
        Ok(())
    })
}

pub fn delete_load(m: &Model, sit: Option<u32>, index: usize) -> Result<Command, EditError> {
    let args = [(index + 1).to_string(), sit.unwrap_or(0).to_string()];
    situation_loads(m, sit, Key::CmdDeleteLoad, &args, |loads| {
        if index >= loads.len() {
            return Err(EditError::Missing);
        }
        loads.remove(index);
        Ok(())
    })
}

pub fn set_load(
    m: &Model,
    sit: Option<u32>,
    index: usize,
    load: Load,
) -> Result<Option<Command>, EditError> {
    let s = sit
        .and_then(|id| m.situation(id))
        .ok_or(EditError::NoSituation)?;
    if s.loads.get(index) == Some(&load) {
        return Ok(None);
    }
    let args = [(index + 1).to_string(), s.id.to_string()];
    situation_loads(m, sit, Key::CmdModifyLoad, &args, |loads| {
        let l = loads.get_mut(index).ok_or(EditError::Missing)?;
        *l = load;
        Ok(())
    })
    .map(Some)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Point(u32),

    WaterVertex(u32, usize),

    ReinforcementHead(u32),
}

pub fn pick_handle(m: &Model, t: &Transform, at: (f64, f64), lines: &[u32]) -> Option<Handle> {
    let d = |p: (f64, f64)| {
        let a = t.to_art(p.0, p.1);
        (a.0 - at.0).hypot(a.1 - at.1)
    };
    let nearest = |cands: Vec<(f64, Handle)>| {
        cands
            .into_iter()
            .filter(|(dd, _)| *dd <= POINT_RADIUS)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|c| c.1)
    };
    let points = m
        .points
        .iter()
        .map(|p| (d((p.x, p.z)), Handle::Point(p.id)))
        .collect();
    if let Some(h) = nearest(points) {
        return Some(h);
    }
    let verts = m
        .water_lines
        .iter()
        .filter(|w| lines.contains(&w.id))
        .flat_map(|w| {
            w.points
                .iter()
                .enumerate()
                .map(move |(i, p)| (d(*p), Handle::WaterVertex(w.id, i)))
        })
        .collect();
    if let Some(h) = nearest(verts) {
        return Some(h);
    }
    let heads = m
        .reinforcements
        .iter()
        .map(|r| (d(reinforcement_head(r)), Handle::ReinforcementHead(r.id())))
        .collect();
    nearest(heads)
}

pub fn pick_load(m: &Model, sit: Option<u32>, t: &Transform, at: (f64, f64)) -> Option<usize> {
    let s = m.situation(sit?)?;
    let ground = ground_surface(m);
    let qmax = s
        .loads
        .iter()
        .filter_map(|l| match l {
            Load::Strip { q1, q2, .. } => Some(q1.abs().max(q2.abs())),
            Load::Line { .. } => None,
        })
        .fold(0.0, f64::max);
    for (i, l) in s.loads.iter().enumerate() {
        let shape = match *l {
            Load::Strip { x1, x2, q1, q2, .. } => {
                strip_load_shape((x1, x2, q1, q2), qmax, &ground, t, Lang::Fr)
            }
            Load::Line { x, fx, fz, .. } => line_load_shape((x, fx, fz), &ground, t, Lang::Fr),
        };
        let Some(shape) = shape else { continue };
        let near = shape
            .arrows
            .iter()
            .any(|(a, b)| segment_distance(at, *a, *b) <= LINE_RADIUS)
            || shape
                .top
                .windows(2)
                .any(|w| segment_distance(at, w[0], w[1]) <= LINE_RADIUS);
        if near {
            return Some(i);
        }
    }
    None
}

pub fn ground_z(m: &Model, x: f64) -> Option<f64> {
    polyline_z(&ground_surface(m), x)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub snap: Option<Snap>,

    pub path: Vec<(f64, f64)>,

    pub closing: bool,

    pub label: Option<String>,
}

fn centre_of(t: &Transform, p: (f64, f64)) -> (i32, i32) {
    let a = t.to_art(p.0, p.1);
    pixel_of(a.0, a.1)
}

pub fn glyph_segments(kind: SnapKind, (x, y): (i32, i32)) -> Vec<((i32, i32), (i32, i32))> {
    match kind {
        SnapKind::Grid => vec![((x - 4, y), (x + 4, y)), ((x, y - 4), (x, y + 4))],
        SnapKind::Point => vec![
            ((x - 3, y - 3), (x + 3, y - 3)),
            ((x + 3, y - 3), (x + 3, y + 3)),
            ((x + 3, y + 3), (x - 3, y + 3)),
            ((x - 3, y + 3), (x - 3, y - 3)),
        ],
        SnapKind::Crossing => vec![
            ((x - 4, y - 4), (x + 4, y + 4)),
            ((x - 4, y + 4), (x + 4, y - 4)),
        ],
        SnapKind::OnSegment => vec![
            ((x, y - 4), (x + 4, y)),
            ((x + 4, y), (x, y + 4)),
            ((x, y + 4), (x - 4, y)),
            ((x - 4, y), (x, y - 4)),
        ],
    }
}

pub fn overlay(l: &mut DisplayList, t: &Transform, o: &Overlay) {
    let art: Vec<(f64, f64)> = o.path.iter().map(|p| t.to_art(p.0, p.1)).collect();
    if art.len() >= 2 {
        l.push(
            Role::Edit,
            Prim::Polyline {
                pts: art.clone(),
                colour: YELLOW,
                width: 1,
                dash: None,
            },
        );
    }
    for a in &art {
        l.push(
            Role::Edit,
            Prim::Marker {
                at: *a,
                marker: Marker::Square { half: 1 },
                colour: YELLOW,
            },
        );
    }
    if let Some(s) = o.snap {
        let c = t.to_art(s.x, s.z);
        if let Some(last) = art.last() {
            let mut band = vec![*last, c];
            if o.closing && art.len() >= 2 {
                band.push(art[0]);
            }
            l.push(
                Role::Edit,
                Prim::Polyline {
                    pts: band,
                    colour: YELLOW,
                    width: 1,
                    dash: Some((2, 2)),
                },
            );
        }
        for (a, b) in glyph_segments(s.kind, centre_of(t, (s.x, s.z))) {
            l.pixel_line(Role::Edit, a, b, YELLOW);
        }
        if let Some(text) = &o.label {
            let (px, py) = centre_of(t, (s.x, s.z));
            let tw = text_width(text, 1);
            let x = (px + 8).min(l.width - tw - 2).max(2);
            let y = (py - 6).max(10);
            l.text(
                Role::Edit,
                (x, y),
                text,
                YELLOW,
                Some(BG_TOP),
                1,
                super::display::Align::Left,
            );
        }
    }
}

pub fn bar_label(angle: f64, length: f64, lang: Lang) -> String {
    trf(
        lang,
        Key::EditBarLabel,
        &[
            &format_number(length, lang),
            &format_number(Unit::Angle.to_display(angle), lang),
        ],
    )
}

pub fn bar_preview(m: &Model, head: (f64, f64), end: (f64, f64)) -> Option<(f64, f64)> {
    let side = into_slope(&ground_surface(m));
    let (angle, length) = bar_geometry(head, end, side).ok()?;
    let r = Reinforcement::Nail {
        id: 0,
        name: String::new(),
        head,
        angle,
        length,
        spacing: 1.0,
        tensile: 0.0,
        bond: 0.0,
        diameter: 0.0,
    };
    match reinforcement_shape(&r, side) {
        ReinforcementShape::Nail { end, .. } => Some(end),
        _ => None,
    }
}
