use slope::grid::Field;
use slope::{GridQuantity, Model, PoreCondition, PoreGrid, Situation};

use super::commands::Command;
use super::format::{parse_number, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::palette::Rgb;
use super::tables::{display, parse_choice, parse_si, CellError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GridCol {
    X,
    Z,

    Value,
}

impl GridCol {
    pub const ALL: [GridCol; 3] = [GridCol::X, GridCol::Z, GridCol::Value];

    pub fn unit(self, q: GridQuantity) -> Unit {
        match (self, q) {
            (GridCol::Value, GridQuantity::Pressure) => Unit::Pressure,
            _ => Unit::Length,
        }
    }

    pub fn header(self, q: GridQuantity, lang: Lang) -> String {
        match (self, q) {
            (GridCol::X, _) => "x [m]".into(),
            (GridCol::Z, _) => "z [m]".into(),
            (GridCol::Value, GridQuantity::Pressure) => tr(lang, Key::GridColU).into(),
            (GridCol::Value, GridQuantity::Head) => tr(lang, Key::GridColH).into(),
        }
    }
}

pub const QUANTITIES: [GridQuantity; 2] = [GridQuantity::Pressure, GridQuantity::Head];

pub fn quantity_label(q: GridQuantity, lang: Lang) -> &'static str {
    tr(
        lang,
        match q {
            GridQuantity::Pressure => Key::GridPressure,
            GridQuantity::Head => Key::GridHead,
        },
    )
}

pub fn quantity_choices(lang: Lang) -> Vec<String> {
    QUANTITIES
        .iter()
        .map(|q| quantity_label(*q, lang).to_string())
        .collect()
}

pub fn grid_text(g: &PoreGrid) -> String {
    format!("{} — {}", g.id, g.name)
}

pub fn cell(g: &PoreGrid, row: usize, col: GridCol, lang: Lang) -> String {
    let Some(p) = g.points.get(row) else {
        return String::new();
    };
    let v = match col {
        GridCol::X => p.0,
        GridCol::Z => p.1,
        GridCol::Value => p.2,
    };
    display(v, col.unit(g.quantity), lang)
}

fn with_grids(m: &Model, gi: usize, label: Key, f: impl FnOnce(&mut PoreGrid)) -> Option<Command> {
    let mut grids = m.pore_grids.clone();
    let g = grids.get_mut(gi)?;
    f(g);
    let id = g.id.to_string();
    Command::set_pore_grids(m, grids, label, &[id])
}

pub fn add_grid(m: &Model, lang: Lang) -> Option<Command> {
    let id = Model::next_id(m.pore_grids.iter().map(|g| g.id));
    let (mut x0, mut x1, mut z0, mut z1) = (0.0f64, 10.0f64, 0.0f64, 10.0f64);
    if !m.points.is_empty() {
        x0 = m.points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        x1 = m
            .points
            .iter()
            .map(|p| p.x)
            .fold(f64::NEG_INFINITY, f64::max);
        z0 = m.points.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        z1 = m
            .points
            .iter()
            .map(|p| p.z)
            .fold(f64::NEG_INFINITY, f64::max);
    }
    if x1 - x0 <= 0.0 {
        x1 = x0 + 10.0;
    }
    if z1 - z0 <= 0.0 {
        z1 = z0 + 10.0;
    }
    let mut grids = m.pore_grids.clone();
    grids.push(PoreGrid {
        id,
        name: trf(lang, Key::GridDefaultName, &[&id.to_string()]),
        quantity: GridQuantity::Pressure,
        points: vec![(x0, z0, 0.0), (x1, z0, 0.0), (x0, z1, 0.0)],
    });
    Command::set_pore_grids(m, grids, Key::CmdGridAdd, &[id.to_string()])
}

pub fn delete_grid(m: &Model, gi: usize) -> Option<Command> {
    let id = m.pore_grids.get(gi)?.id;
    let mut after = m.clone();
    after.pore_grids.remove(gi);
    for s in &mut after.situations {
        unlink(s, id);
    }
    Command::set_model(m, after, Key::CmdGridDelete, &[id.to_string()])
}

fn unlink(s: &mut Situation, id: u32) {
    if s.water.grid == Some(id) {
        s.water.grid = None;
    }
    for w in &mut s.water.soils {
        if w.condition == (PoreCondition::Grid { grid: id }) {
            w.condition = PoreCondition::Dry;
        }
    }
}

pub fn set_name(m: &Model, gi: usize, name: &str) -> Option<Command> {
    let name = name.trim().to_string();
    with_grids(m, gi, Key::CmdGridEdit, |g| g.name = name)
}

pub fn set_quantity(m: &Model, gi: usize, text: &str, lang: Lang) -> Option<Command> {
    let q = QUANTITIES[parse_choice(text, &quantity_choices(lang))?];
    with_grids(m, gi, Key::CmdGridEdit, |g| g.quantity = q)
}

pub fn set_cell(
    m: &Model,
    gi: usize,
    row: usize,
    col: GridCol,
    text: &str,
) -> Result<Option<Command>, CellError> {
    let g = m.pore_grids.get(gi).ok_or(CellError::NotApplicable)?;
    let v = parse_si(text, col.unit(g.quantity))?;
    if row >= g.points.len() {
        return Err(CellError::NotApplicable);
    }
    Ok(with_grids(m, gi, Key::CmdGridEdit, |g| {
        let p = &mut g.points[row];
        match col {
            GridCol::X => p.0 = v,
            GridCol::Z => p.1 = v,
            GridCol::Value => p.2 = v,
        }
    }))
}

pub fn add_point(m: &Model, gi: usize) -> Option<Command> {
    with_grids(m, gi, Key::CmdGridEdit, |g| {
        let last = g.points.last().copied().unwrap_or((0.0, 0.0, 0.0));
        g.points.push((last.0 + 1.0, last.1, last.2));
    })
}

pub fn delete_point(m: &Model, gi: usize, row: usize) -> Option<Command> {
    if m.pore_grids.get(gi)?.points.len() <= row {
        return None;
    }
    with_grids(m, gi, Key::CmdGridEdit, |g| {
        g.points.remove(row);
    })
}

fn split_line(line: &str) -> Vec<&str> {
    let parts: Vec<&str> = if line.contains(';') {
        line.split(';').collect()
    } else if line.contains('\t') {
        line.split('\t').collect()
    } else if line.contains(',') {
        line.split(',').collect()
    } else {
        line.split_whitespace().collect()
    };
    parts
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn csv_rows(text: &str, columns: usize) -> Result<Vec<Vec<f64>>, CellError> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parts = split_line(line);
        let nums: Option<Vec<f64>> = parts.iter().map(|p| parse_number(p)).collect();
        match nums {
            Some(v) if v.len() >= columns => rows.push(v[..columns].to_vec()),
            _ if rows.is_empty() && parts.first().is_none_or(|p| parse_number(p).is_none()) => {}
            _ => return Err(CellError::BadList(line.to_string())),
        }
    }
    Ok(rows)
}

pub fn parse_points(text: &str, q: GridQuantity) -> Result<Vec<(f64, f64, f64)>, CellError> {
    let vu = GridCol::Value.unit(q);
    Ok(csv_rows(text, 3)?
        .into_iter()
        .map(|r| (r[0], r[1], vu.from_display(r[2])))
        .collect())
}

pub fn import_points(m: &Model, gi: usize, text: &str) -> Result<Option<Command>, CellError> {
    let g = m.pore_grids.get(gi).ok_or(CellError::NotApplicable)?;
    let pts = parse_points(text, g.quantity)?;
    if pts.is_empty() {
        return Err(CellError::BadList(text.lines().next().unwrap_or("").into()));
    }
    Ok(with_grids(m, gi, Key::CmdGridImport, |g| g.points = pts))
}

pub fn to_csv(g: &PoreGrid, lang: Lang) -> String {
    let mut out = GridCol::ALL
        .iter()
        .map(|c| c.header(g.quantity, lang))
        .collect::<Vec<_>>()
        .join(";");
    out.push('\n');
    for row in 0..g.points.len() {
        let line: Vec<String> = GridCol::ALL
            .iter()
            .map(|c| cell(g, row, *c, lang))
            .collect();
        out.push_str(&line.join(";"));
        out.push('\n');
    }
    out
}

pub fn situation_grid(s: &Situation) -> Option<u32> {
    s.water.grid.or_else(|| {
        s.water.soils.iter().find_map(|w| match w.condition {
            PoreCondition::Grid { grid } => Some(grid),
            _ => None,
        })
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct GridShape {
    pub edges: Vec<((f64, f64), (f64, f64))>,
    pub triangles: Vec<([(f64, f64); 3], f64)>,
    pub points: Vec<((f64, f64), f64)>,

    pub u_max: f64,
}

pub fn grid_shape(g: &PoreGrid, gamma_w: f64) -> GridShape {
    let f = Field::new(g);
    let mut edges: Vec<(usize, usize)> = Vec::new();
    let mut triangles = Vec::new();
    for t in &f.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let e = (a.min(b), a.max(b));
            if !edges.contains(&e) {
                edges.push(e);
            }
        }
        let v = [f.points[t[0]], f.points[t[1]], f.points[t[2]]];
        let cx = (v[0].0 + v[1].0 + v[2].0) / 3.0;
        let cz = (v[0].1 + v[1].1 + v[2].1) / 3.0;
        triangles.push((v, f.pore_pressure(cx, cz, gamma_w).value));
    }
    let points: Vec<((f64, f64), f64)> = f
        .points
        .iter()
        .map(|p| (*p, f.pore_pressure(p.0, p.1, gamma_w).value))
        .collect();
    let u_max = points
        .iter()
        .map(|p| p.1)
        .chain(triangles.iter().map(|t| t.1))
        .fold(0.0, f64::max);
    GridShape {
        edges: edges
            .into_iter()
            .map(|(a, b)| (f.points[a], f.points[b]))
            .collect(),
        triangles,
        points,
        u_max,
    }
}

pub fn pressure_colour(u: f64, u_max: f64) -> Rgb {
    let t = if u_max > 0.0 {
        (u / u_max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let t = (t * 7.0).round() / 7.0;
    Rgb::hex(0x1b2a40).mix(Rgb::hex(0x79c0ff), t)
}
