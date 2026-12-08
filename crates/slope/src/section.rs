use crate::geom::{self, P2};
use crate::grid::Field;
use crate::model::{Model, PoreCondition, Situation, Soil};

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub a: P2,
    pub b: P2,

    pub region: usize,
}

impl Edge {
    pub fn z_at(&self, x: f64) -> f64 {
        if self.b.0 == self.a.0 {
            return self.a.1.max(self.b.1);
        }
        self.a.1 + (self.b.1 - self.a.1) * (x - self.a.0) / (self.b.0 - self.a.0)
    }
}

#[derive(Clone, Debug)]
pub struct PRegion {
    pub id: u32,
    pub soil: usize,
    pub ring: Vec<P2>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub z_lo: f64,
    pub z_hi: f64,
    pub region: usize,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub soils: Vec<Soil>,
    pub regions: Vec<PRegion>,
    pub edges: Vec<Edge>,

    pub ground: Vec<P2>,

    pub vertex_xs: Vec<f64>,

    pub x_min: f64,
    pub x_max: f64,
    pub z_min: f64,
    pub z_max: f64,

    pub gaps: Vec<(f64, f64)>,
}

impl Section {
    pub fn new(model: &Model) -> Section {
        let soils = model.soils.clone();
        let mut regions = Vec::new();
        for r in &model.regions {
            let Some(ring) = model.region_polygon(r) else {
                continue;
            };
            let Some(soil) = soils.iter().position(|s| s.id == r.soil) else {
                continue;
            };
            if ring.len() < 3 {
                continue;
            }
            regions.push(PRegion {
                id: r.id,
                soil,
                ring,
            });
        }
        let mut edges = Vec::new();
        let mut xs = Vec::new();
        let (mut x_min, mut x_max, mut z_min, mut z_max) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for (k, r) in regions.iter().enumerate() {
            let n = r.ring.len();
            for i in 0..n {
                let (p, q) = (r.ring[i], r.ring[(i + 1) % n]);
                let (a, b) = if p.0 <= q.0 { (p, q) } else { (q, p) };
                edges.push(Edge { a, b, region: k });
                xs.push(p.0);
                x_min = x_min.min(p.0);
                x_max = x_max.max(p.0);
                z_min = z_min.min(p.1);
                z_max = z_max.max(p.1);
            }
        }
        let scale = (x_max - x_min).abs().max((z_max - z_min).abs()).max(1.0);
        geom::sort_dedup(&mut xs, 1e-12 * scale);

        let mut ground: Vec<P2> = Vec::new();
        let mut gaps = Vec::new();
        for w in xs.windows(2) {
            let (xa, xb) = (w[0], w[1]);
            let xm = 0.5 * (xa + xb);
            let mut best: Option<(f64, &Edge)> = None;
            for e in &edges {
                if e.a.0 < xm && e.b.0 > xm {
                    let z = e.z_at(xm);
                    if best.is_none_or(|(bz, _)| z > bz) {
                        best = Some((z, e));
                    }
                }
            }
            match best {
                None => gaps.push((xa, xb)),
                Some((_, e)) => {
                    let (za, zb) = (e.z_at(xa), e.z_at(xb));
                    match ground.last() {
                        Some(&(lx, lz)) if lx == xa && (lz - za).abs() <= 1e-12 * scale => {}
                        _ => ground.push((xa, za)),
                    }
                    ground.push((xb, zb));
                }
            }
        }
        Section {
            soils,
            regions,
            edges,
            ground,
            vertex_xs: xs,
            x_min,
            x_max,
            z_min,
            z_max,
            gaps,
        }
    }

    pub fn scale(&self) -> f64 {
        (self.x_max - self.x_min)
            .abs()
            .max((self.z_max - self.z_min).abs())
            .max(1e-3)
    }

    pub fn ground_z(&self, x: f64) -> Option<f64> {
        geom::polyline_z(&self.ground, x)
    }

    pub fn ground_z_side(&self, x: f64, right: bool) -> Option<f64> {
        geom::polyline_z_side(&self.ground, x, right)
    }

    pub fn column(&self, x: f64) -> Vec<Piece> {
        let mut out = Vec::new();
        for (k, r) in self.regions.iter().enumerate() {
            for (lo, hi) in geom::vertical_intervals(&r.ring, x) {
                out.push(Piece {
                    z_lo: lo,
                    z_hi: hi,
                    region: k,
                });
            }
        }
        out.sort_by(|a, b| b.z_hi.total_cmp(&a.z_hi));
        out
    }

    pub fn region_at(&self, x: f64, z: f64) -> Option<usize> {
        self.column(x)
            .into_iter()
            .find(|p| z >= p.z_lo && z <= p.z_hi)
            .map(|p| p.region)
    }

    pub fn soil_of(&self, region: usize) -> &Soil {
        &self.soils[self.regions[region].soil]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SoilPore {
    Dry,

    Line(usize),
    Ru(f64),

    Grid(usize),
}

#[derive(Clone, Debug)]
pub struct Conditions {
    pub gamma_w: f64,

    pub lines: Vec<Vec<P2>>,

    pub phreatic: Option<usize>,

    pub pore: Vec<SoilPore>,

    pub grids: Vec<Field>,
}

impl Conditions {
    pub fn new(model: &Model, section: &Section, situation: &Situation) -> Conditions {
        let mut lines: Vec<Vec<P2>> = Vec::new();
        let mut ids: Vec<u32> = Vec::new();
        let mut line_index = |id: u32, lines: &mut Vec<Vec<P2>>| -> Option<usize> {
            if let Some(k) = ids.iter().position(|i| *i == id) {
                return Some(k);
            }
            let w = model.water_line(id)?;
            ids.push(id);
            lines.push(w.points.clone());
            Some(lines.len() - 1)
        };
        let phreatic = situation
            .water
            .phreatic
            .and_then(|id| line_index(id, &mut lines));
        let mut grids: Vec<Field> = Vec::new();
        let mut grid_ids: Vec<u32> = Vec::new();
        let mut grid_index = |id: u32, grids: &mut Vec<Field>| -> Option<usize> {
            if let Some(k) = grid_ids.iter().position(|i| *i == id) {
                return Some(k);
            }
            let g = model.pore_grid(id)?;
            grid_ids.push(id);
            grids.push(Field::new(g));
            Some(grids.len() - 1)
        };
        let situation_grid = situation
            .water
            .grid
            .and_then(|id| grid_index(id, &mut grids));
        let mut pore = Vec::with_capacity(section.soils.len());
        for s in &section.soils {
            let ov = situation.water.soils.iter().find(|o| o.soil == s.id);
            let p = match ov.map(|o| &o.condition) {
                Some(PoreCondition::Dry) => SoilPore::Dry,
                Some(PoreCondition::Ru { ru }) => SoilPore::Ru(*ru),
                Some(PoreCondition::Line { line }) => match line_index(*line, &mut lines) {
                    Some(k) => SoilPore::Line(k),
                    None => SoilPore::Dry,
                },
                Some(PoreCondition::Grid { grid }) => match grid_index(*grid, &mut grids) {
                    Some(k) => SoilPore::Grid(k),
                    None => SoilPore::Dry,
                },
                None => match (situation_grid, phreatic) {
                    (Some(g), _) => SoilPore::Grid(g),
                    (None, Some(k)) => SoilPore::Line(k),
                    (None, None) => SoilPore::Dry,
                },
            };
            pore.push(p);
        }
        Conditions {
            gamma_w: model.gamma_w,
            lines,
            phreatic,
            pore,
            grids,
        }
    }

    pub fn water_level(&self, soil: usize, x: f64) -> Option<f64> {
        match self.pore[soil] {
            SoilPore::Line(k) => geom::head_at(&self.lines[k], x),
            SoilPore::Grid(_) => self.phreatic_head(x),
            _ => None,
        }
    }

    pub fn ponded_depth(&self, section: &Section, x: f64) -> f64 {
        let Some(k) = self.phreatic else {
            return 0.0;
        };
        match (geom::head_at(&self.lines[k], x), section.ground_z(x)) {
            (Some(h), Some(g)) => (h - g).max(0.0),
            _ => 0.0,
        }
    }

    pub fn phreatic_head(&self, x: f64) -> Option<f64> {
        self.phreatic.and_then(|k| geom::head_at(&self.lines[k], x))
    }

    pub fn column_weight(&self, section: &Section, x: f64, z_base: f64) -> (f64, f64) {
        let mut w = 0.0;
        let mut m = 0.0;
        for p in section.column(x) {
            let lo = p.z_lo.max(z_base);
            let hi = p.z_hi;
            if hi <= lo {
                continue;
            }
            let soil_idx = section.regions[p.region].soil;
            let soil = &section.soils[soil_idx];
            let level = self.water_level(soil_idx, x);
            let split = match level {
                Some(h) => h.clamp(lo, hi),
                None => lo,
            };
            let (g, gs) = (soil.gamma, soil.gamma_sat_or_gamma());

            w += g * (hi - split) + gs * (split - lo);
            m += 0.5 * g * (hi * hi - split * split) + 0.5 * gs * (split * split - lo * lo);
        }
        (w, m)
    }

    pub fn sigma_v(&self, section: &Section, x: f64, z: f64) -> f64 {
        self.column_weight(section, x, z).0 + self.gamma_w * self.ponded_depth(section, x)
    }

    pub fn pore_pressure(&self, section: &Section, soil: usize, x: f64, z: f64) -> f64 {
        match self.pore[soil] {
            SoilPore::Dry => 0.0,
            SoilPore::Line(k) => match geom::head_at(&self.lines[k], x) {
                Some(h) => self.gamma_w * (h - z).max(0.0),
                None => 0.0,
            },
            SoilPore::Ru(ru) => ru * self.sigma_v(section, x, z),
            SoilPore::Grid(k) => self.grids[k].pore_pressure(x, z, self.gamma_w).value,
        }
    }

    pub fn outside_grid(&self, soil: usize, x: f64, z: f64) -> bool {
        match self.pore[soil] {
            SoilPore::Grid(k) => self.grids[k].interpolate(x, z).outside,
            _ => false,
        }
    }
}
