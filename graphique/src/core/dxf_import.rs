use slope::{Model, Point, Region, WaterLine};

use super::commands::{Command, Edit, Item};
use super::entity::Family;
use super::i18n::{Key, Lang};
use super::pick::{point_in_polygon, segment_distance};
use super::tables::new_item;

#[derive(Clone, Debug, PartialEq)]
pub struct DxfEntity {
    pub layer: String,

    pub pts: Vec<(f64, f64)>,
    pub closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DxfText {
    pub at: (f64, f64),
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DxfDrawing {
    pub entities: Vec<DxfEntity>,
    pub texts: Vec<DxfText>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DxfError {
    Binary,

    Syntax(usize),

    NoEntity,
}

impl DxfError {
    pub fn message(&self, file: &str, lang: Lang) -> String {
        use super::i18n::trf;
        match self {
            DxfError::Binary => trf(lang, Key::DxfBinary, &[file]),
            DxfError::Syntax(l) => trf(lang, Key::DxfSyntax, &[file, &l.to_string()]),
            DxfError::NoEntity => trf(lang, Key::DxfNoEntity, &[file]),
        }
    }
}

pub fn decode_text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("\\U+") {
        out.push_str(&rest[..i]);
        let hex = rest.get(i + 3..i + 7).unwrap_or("");
        match u32::from_str_radix(hex, 16).ok().and_then(char::from_u32) {
            Some(c) if hex.len() == 4 => {
                out.push(c);
                rest = &rest[i + 7..];
            }
            _ => {
                out.push_str("\\U+");
                rest = &rest[i + 3..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn pairs(text: &str) -> Result<Vec<(i32, &str, usize)>, DxfError> {
    if text.starts_with("AutoCAD Binary DXF") {
        return Err(DxfError::Binary);
    }
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).collect();
    let mut out = Vec::with_capacity(lines.len() / 2);
    let mut i = 0;
    while i < lines.len() {
        let code = lines[i].trim();
        if code.is_empty() && i + 1 == lines.len() {
            break;
        }
        let c: i32 = code.parse().map_err(|_| DxfError::Syntax(i + 1))?;
        let v = lines.get(i + 1).ok_or(DxfError::Syntax(i + 2))?;
        out.push((c, *v, i + 1));
        i += 2;
    }
    Ok(out)
}

fn real(v: &str) -> f64 {
    v.trim().parse().unwrap_or(f64::NAN)
}

pub fn parse(text: &str) -> Result<DxfDrawing, DxfError> {
    let p = pairs(text)?;

    let mut ents: Vec<(&str, Vec<(i32, &str)>)> = Vec::new();
    let mut in_entities = false;
    let mut i = 0;
    while i < p.len() {
        let (c, v, _) = p[i];
        if c == 0 && v.trim() == "SECTION" {
            in_entities = p
                .get(i + 1)
                .is_some_and(|n| n.0 == 2 && n.1.trim() == "ENTITIES");
        } else if c == 0 && v.trim() == "ENDSEC" {
            in_entities = false;
        } else if c == 0 && in_entities {
            ents.push((v.trim(), Vec::new()));
        } else if in_entities {
            if let Some(e) = ents.last_mut() {
                e.1.push((c, v));
            }
        }
        i += 1;
    }
    let layer = |g: &[(i32, &str)]| {
        g.iter()
            .find(|x| x.0 == 8)
            .map_or_else(|| "0".to_string(), |x| x.1.trim().to_string())
    };
    let flag = |g: &[(i32, &str)]| {
        g.iter()
            .find(|x| x.0 == 70)
            .and_then(|x| x.1.trim().parse::<i32>().ok())
            .unwrap_or(0)
    };
    let get = |g: &[(i32, &str)], code: i32| g.iter().find(|x| x.0 == code).map(|x| real(x.1));
    let mut d = DxfDrawing::default();
    let mut open_poly: Option<DxfEntity> = None;
    for (kind, g) in &ents {
        match *kind {
            "LINE" => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                    (get(g, 10), get(g, 20), get(g, 11), get(g, 21))
                {
                    d.entities.push(DxfEntity {
                        layer: layer(g),
                        pts: vec![(x1, y1), (x2, y2)],
                        closed: false,
                    });
                }
            }
            "LWPOLYLINE" => {
                let mut pts: Vec<(f64, f64)> = Vec::new();
                for (c, v) in g {
                    match c {
                        10 => pts.push((real(v), f64::NAN)),
                        20 => {
                            if let Some(last) = pts.last_mut() {
                                last.1 = real(v);
                            }
                        }
                        _ => {}
                    }
                }
                d.entities.push(DxfEntity {
                    layer: layer(g),
                    pts,
                    closed: flag(g) & 1 == 1,
                });
            }
            "POLYLINE" => {
                if let Some(e) = open_poly.take() {
                    d.entities.push(e);
                }
                open_poly = Some(DxfEntity {
                    layer: layer(g),
                    pts: Vec::new(),
                    closed: flag(g) & 1 == 1,
                });
            }
            "VERTEX" => {
                if let (Some(e), Some(x), Some(y)) = (&mut open_poly, get(g, 10), get(g, 20)) {
                    if flag(g) & 16 == 0 {
                        e.pts.push((x, y));
                    }
                }
            }
            "SEQEND" => {
                if let Some(e) = open_poly.take() {
                    d.entities.push(e);
                }
            }
            "TEXT" | "MTEXT" => {
                let s = g
                    .iter()
                    .filter(|x| x.0 == 3 || x.0 == 1)
                    .map(|x| x.1)
                    .collect::<String>();

                let aligned = *kind == "TEXT"
                    && (get(g, 72).unwrap_or(0.0) != 0.0 || get(g, 73).unwrap_or(0.0) != 0.0);
                let at = if aligned {
                    get(g, 11).zip(get(g, 21))
                } else {
                    get(g, 10).zip(get(g, 20))
                };
                if let Some(at) = at {
                    d.texts.push(DxfText {
                        at,
                        text: decode_text(s.trim()),
                    });
                }
            }
            _ => {}
        }
    }
    if let Some(e) = open_poly.take() {
        d.entities.push(e);
    }
    d.entities
        .retain(|e| e.pts.len() >= 2 && e.pts.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
    if d.entities.is_empty() {
        return Err(DxfError::NoEntity);
    }
    Ok(d)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerInfo {
    pub name: String,
    pub closed: usize,
    pub open: usize,
}

pub fn layers(d: &DxfDrawing) -> Vec<LayerInfo> {
    let mut out: Vec<LayerInfo> = Vec::new();
    for e in &d.entities {
        let i = match out.iter().position(|l| l.name == e.layer) {
            Some(i) => i,
            None => {
                out.push(LayerInfo {
                    name: e.layer.clone(),
                    closed: 0,
                    open: 0,
                });
                out.len() - 1
            }
        };
        if e.closed {
            out[i].closed += 1;
        } else {
            out[i].open += 1;
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerRole {
    Ignore,
    WaterLines,

    Regions(Option<u32>),
}

pub fn default_role(l: &LayerInfo) -> LayerRole {
    let n = l.name.to_uppercase();
    if ["NAPPE", "EAU", "WATER", "PIEZO"]
        .iter()
        .any(|k| n.contains(k))
    {
        return LayerRole::WaterLines;
    }
    let other = [
        "CHARGE",
        "RENFORCEMENT",
        "SURFACE",
        "TRANCHE",
        "ETIQUETTE",
        "TEXT",
        "COTE",
        "DIM",
    ];
    if other.iter().any(|k| n.contains(k)) {
        return LayerRole::Ignore;
    }
    if l.closed > 0 || n.contains("REGION") || n.contains("SOL") || n.contains("SOIL") {
        LayerRole::Regions(None)
    } else {
        LayerRole::Ignore
    }
}

pub fn role_choices(m: &Model, lang: Lang) -> Vec<(LayerRole, String)> {
    use super::i18n::{tr, trf};
    let mut v = vec![
        (LayerRole::Ignore, tr(lang, Key::DxfIgnore).to_string()),
        (LayerRole::WaterLines, tr(lang, Key::DxfWater).to_string()),
        (
            LayerRole::Regions(None),
            tr(lang, Key::DxfRegionsNew).to_string(),
        ),
    ];
    v.extend(m.soils.iter().map(|s| {
        (
            LayerRole::Regions(Some(s.id)),
            trf(
                lang,
                Key::DxfRegionsSoil,
                &[&format!("{} — {}", s.id, s.name)],
            ),
        )
    }));
    v
}

pub fn summary(p: &Plan, lang: Lang) -> String {
    super::i18n::trf(
        lang,
        Key::DxfSummary,
        &[
            &p.regions.to_string(),
            &p.points.to_string(),
            &p.water_lines.to_string(),
            &p.soils.to_string(),
            &p.left_out.to_string(),
        ],
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportOptions {
    pub roles: Vec<(String, LayerRole)>,

    pub tolerance: f64,

    pub replace: bool,
}

pub const DEFAULT_TOLERANCE: f64 = 0.01;

pub fn default_options(d: &DxfDrawing, m: &Model) -> ImportOptions {
    ImportOptions {
        roles: layers(d)
            .iter()
            .map(|l| (l.name.clone(), default_role(l)))
            .collect(),
        tolerance: DEFAULT_TOLERANCE,
        replace: m.regions.is_empty(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub model: Model,
    pub regions: usize,
    pub points: usize,
    pub water_lines: usize,
    pub soils: usize,

    pub left_out: usize,
}

fn near(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) <= tol
}

pub fn chain(pieces: &[Vec<(f64, f64)>], tol: f64) -> Vec<Vec<(f64, f64)>> {
    let mut used = vec![false; pieces.len()];
    let mut out = Vec::new();
    for i in 0..pieces.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut c = pieces[i].clone();
        loop {
            let mut grew = false;
            for j in 0..pieces.len() {
                if used[j] {
                    continue;
                }
                let p = &pieces[j];
                let (head, tail) = (c[0], c[c.len() - 1]);
                let (p0, p1) = (p[0], p[p.len() - 1]);
                if near(tail, p0, tol) {
                    c.extend(p.iter().skip(1));
                } else if near(tail, p1, tol) {
                    c.extend(p.iter().rev().skip(1));
                } else if near(head, p1, tol) {
                    let mut n = p.clone();
                    n.extend(c.iter().skip(1));
                    c = n;
                } else if near(head, p0, tol) {
                    let mut n: Vec<_> = p.iter().rev().copied().collect();
                    n.extend(c.iter().skip(1));
                    c = n;
                } else {
                    continue;
                }
                used[j] = true;
                grew = true;
            }
            if !grew {
                break;
            }
        }
        out.push(c);
    }
    out
}

pub fn plan(m: &Model, d: &DxfDrawing, o: &ImportOptions, lang: Lang) -> Plan {
    let tol = o.tolerance.max(0.0);
    let mut model = m.clone();
    if o.replace {
        model.points.clear();
        model.regions.clear();
    }
    let role = |layer: &str| {
        o.roles
            .iter()
            .find(|r| r.0 == layer)
            .map_or(LayerRole::Ignore, |r| r.1)
    };
    let mut left_out = 0;
    let (mut n_regions, mut n_points, mut n_water, mut n_soils) = (0, 0, 0, 0);

    for info in layers(d) {
        let r = role(&info.name);
        if r == LayerRole::Ignore {
            continue;
        }
        let ents: Vec<&DxfEntity> = d.entities.iter().filter(|e| e.layer == info.name).collect();
        let mut closed: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut open: Vec<Vec<(f64, f64)>> = Vec::new();
        for e in ents {
            let mut pts = e.pts.clone();
            let ends_meet = pts.len() >= 3 && near(pts[0], pts[pts.len() - 1], tol);
            if e.closed || ends_meet {
                if ends_meet {
                    pts.pop();
                }
                closed.push(pts);
            } else {
                open.push(pts);
            }
        }
        match r {
            LayerRole::Ignore => {}
            LayerRole::WaterLines => {
                let chains = chain(&open, tol);
                left_out += closed.len();
                for (k, mut c) in chains.into_iter().enumerate() {
                    if c.first().map(|p| p.0) > c.last().map(|p| p.0) {
                        c.reverse();
                    }
                    if !c.windows(2).all(|w| w[1].0 > w[0].0) {
                        left_out += 1;
                        continue;
                    }
                    let id = Model::next_id(model.water_lines.iter().map(|w| w.id));
                    let name = if k == 0 {
                        info.name.clone()
                    } else {
                        format!("{} {}", info.name, k + 1)
                    };
                    model.water_lines.push(WaterLine {
                        id,
                        name,
                        points: c,
                    });
                    n_water += 1;
                }
            }
            LayerRole::Regions(soil) => {
                for c in chain(&open, tol) {
                    if c.len() >= 4 && near(c[0], c[c.len() - 1], tol) {
                        let mut c = c;
                        c.pop();
                        closed.push(c);
                    } else {
                        left_out += 1;
                    }
                }
                let mut layer_soil = soil.filter(|id| model.soil(*id).is_some());
                for poly in closed {
                    let named = d
                        .texts
                        .iter()
                        .filter(|t| point_in_polygon(&poly, t.at))
                        .find_map(|t| model.soils.iter().find(|s| s.name == t.text))
                        .map(|s| s.id);
                    let sid = match named.or(layer_soil) {
                        Some(id) => id,
                        None => {
                            let Some(Item::Soil(mut s)) =
                                new_item(&model, Family::Soils, &[], lang)
                            else {
                                continue;
                            };
                            s.name = info.name.clone();
                            let id = s.id;
                            model.soils.push(s);
                            n_soils += 1;
                            layer_soil = Some(id);
                            id
                        }
                    };
                    let mut ids: Vec<u32> = Vec::new();
                    for p in &poly {
                        let id = match model.points.iter().find(|q| near((q.x, q.z), *p, tol)) {
                            Some(q) => q.id,
                            None => {
                                let id = Model::next_id(model.points.iter().map(|q| q.id));
                                model.points.push(Point { id, x: p.0, z: p.1 });
                                n_points += 1;
                                id
                            }
                        };
                        if ids.last() != Some(&id) {
                            ids.push(id);
                        }
                    }
                    while ids.len() > 1 && ids.first() == ids.last() {
                        ids.pop();
                    }
                    let mut distinct = ids.clone();
                    distinct.sort_unstable();
                    distinct.dedup();
                    if distinct.len() < 3 || distinct.len() != ids.len() {
                        left_out += 1;
                        continue;
                    }
                    let id = Model::next_id(model.regions.iter().map(|r| r.id));
                    model.regions.push(Region {
                        id,
                        soil: sid,
                        points: ids,
                    });
                    n_regions += 1;
                }
            }
        }
    }
    insert_junctions(&mut model, m.regions.len() * usize::from(!o.replace), tol);
    Plan {
        model,
        regions: n_regions,
        points: n_points,
        water_lines: n_water,
        soils: n_soils,
        left_out,
    }
}

fn insert_junctions(m: &mut Model, first: usize, tol: f64) {
    let pts: Vec<(u32, (f64, f64))> = m.points.iter().map(|p| (p.id, (p.x, p.z))).collect();
    let pos = |id: u32| pts.iter().find(|p| p.0 == id).map(|p| p.1);
    for r in m.regions.iter_mut().skip(first) {
        let mut out: Vec<u32> = Vec::with_capacity(r.points.len());
        let n = r.points.len();
        for i in 0..n {
            let (a_id, b_id) = (r.points[i], r.points[(i + 1) % n]);
            out.push(a_id);
            let (Some(a), Some(b)) = (pos(a_id), pos(b_id)) else {
                continue;
            };
            let len = (b.0 - a.0).hypot(b.1 - a.1);
            if len <= 0.0 {
                continue;
            }
            let mut on: Vec<(f64, u32)> = pts
                .iter()
                .filter(|(id, p)| {
                    *id != a_id
                        && *id != b_id
                        && !r.points.contains(id)
                        && segment_distance(*p, a, b) <= tol
                        && !near(*p, a, tol)
                        && !near(*p, b, tol)
                })
                .map(|(id, p)| {
                    (
                        ((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / len,
                        *id,
                    )
                })
                .collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            out.extend(on.into_iter().map(|x| x.1));
        }
        r.points = out;
    }
}

pub fn command(m: &Model, p: &Plan, file: &str) -> Command {
    Command::batch(
        Key::CmdImportDxf,
        &[file.to_string()],
        vec![Edit::Whole {
            before: Box::new(m.clone()),
            after: Box::new(p.model.clone()),
        }],
        None,
        None,
    )
}
