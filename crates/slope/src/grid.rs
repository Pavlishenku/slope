use crate::geom::P2;
use crate::model::{GridQuantity, PoreGrid};

#[derive(Clone, Debug)]
pub struct Field {
    pub quantity: GridQuantity,
    pub points: Vec<P2>,
    pub values: Vec<f64>,

    pub triangles: Vec<[usize; 3]>,

    boxes: Vec<[f64; 4]>,

    pub boundary: Vec<[usize; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub value: f64,

    pub outside: bool,
}

fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn in_circle(a: P2, b: P2, c: P2, d: P2) -> bool {
    let (ax, ay) = (a.0 - d.0, a.1 - d.1);
    let (bx, by) = (b.0 - d.0, b.1 - d.1);
    let (cx, cy) = (c.0 - d.0, c.1 - d.1);
    let det = (ax * ax + ay * ay) * (bx * cy - cx * by) - (bx * bx + by * by) * (ax * cy - cx * ay)
        + (cx * cx + cy * cy) * (ax * by - bx * ay);
    det > 0.0
}

pub fn delaunay(points: &[P2]) -> Vec<[usize; 3]> {
    let n = points.len();
    if n < 3 {
        return Vec::new();
    }
    let (mut x0, mut x1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in points {
        x0 = x0.min(p.0);
        x1 = x1.max(p.0);
        z0 = z0.min(p.1);
        z1 = z1.max(p.1);
    }
    let (cx, cz) = (0.5 * (x0 + x1), 0.5 * (z0 + z1));
    let ext = (x1 - x0).max(z1 - z0).max(f64::MIN_POSITIVE);

    let mut p: Vec<P2> = points
        .iter()
        .map(|q| ((q.0 - cx) / ext, (q.1 - cz) / ext))
        .collect();
    let m = 100.0;
    p.push((-3.0 * m, -3.0 * m));
    p.push((3.0 * m, -3.0 * m));
    p.push((0.0, 3.0 * m));
    let mut tris: Vec<[usize; 3]> = vec![[n, n + 1, n + 2]];
    for i in 0..n {
        let q = p[i];
        let (bad, keep): (Vec<[usize; 3]>, Vec<[usize; 3]>) = tris
            .into_iter()
            .partition(|t| in_circle(p[t[0]], p[t[1]], p[t[2]], q));

        let mut edges: Vec<[usize; 2]> = Vec::new();
        for t in &bad {
            for k in 0..3 {
                let e = [t[k], t[(k + 1) % 3]];
                if let Some(j) = edges.iter().position(|f| f[0] == e[1] && f[1] == e[0]) {
                    edges.remove(j);
                } else {
                    edges.push(e);
                }
            }
        }
        tris = keep;
        for e in edges {
            if orient(p[e[0]], p[e[1]], q) > 0.0 {
                tris.push([e[0], e[1], i]);
            } else if orient(p[e[0]], p[e[1]], q) < 0.0 {
                tris.push([e[1], e[0], i]);
            }
        }
    }
    tris.retain(|t| t.iter().all(|&v| v < n));
    tris
}

impl Field {
    pub fn new(grid: &PoreGrid) -> Field {
        let points: Vec<P2> = grid.points.iter().map(|p| (p.0, p.1)).collect();
        let values: Vec<f64> = grid.points.iter().map(|p| p.2).collect();
        let triangles = delaunay(&points);
        let boxes = triangles
            .iter()
            .map(|t| {
                let (a, b, c) = (points[t[0]], points[t[1]], points[t[2]]);
                [
                    a.0.min(b.0).min(c.0),
                    a.0.max(b.0).max(c.0),
                    a.1.min(b.1).min(c.1),
                    a.1.max(b.1).max(c.1),
                ]
            })
            .collect();
        let mut boundary: Vec<[usize; 2]> = Vec::new();
        for t in &triangles {
            for k in 0..3 {
                let e = [t[k], t[(k + 1) % 3]];
                if let Some(j) = boundary.iter().position(|f| f[0] == e[1] && f[1] == e[0]) {
                    boundary.remove(j);
                } else {
                    boundary.push(e);
                }
            }
        }
        Field {
            quantity: grid.quantity,
            points,
            values,
            triangles,
            boxes,
            boundary,
        }
    }

    pub fn interpolate(&self, x: f64, z: f64) -> Sample {
        let q = (x, z);
        let scale = self
            .boxes
            .iter()
            .fold(0.0f64, |s, b| s.max(b[1] - b[0]).max(b[3] - b[2]));
        let tol = 1e-12 * scale.max(1.0);
        for (t, b) in self.triangles.iter().zip(&self.boxes) {
            if x < b[0] - tol || x > b[1] + tol || z < b[2] - tol || z > b[3] + tol {
                continue;
            }
            let (a, bb, c) = (self.points[t[0]], self.points[t[1]], self.points[t[2]]);
            let area = orient(a, bb, c);
            let l0 = orient(bb, c, q) / area;
            let l1 = orient(c, a, q) / area;
            let l2 = 1.0 - l0 - l1;
            let eps = -1e-12;
            if l0 >= eps && l1 >= eps && l2 >= eps {
                return Sample {
                    value: l0 * self.values[t[0]] + l1 * self.values[t[1]] + l2 * self.values[t[2]],
                    outside: false,
                };
            }
        }

        let mut best: Option<(f64, f64)> = None;
        for e in &self.boundary {
            let (a, b) = (self.points[e[0]], self.points[e[1]]);
            let (dx, dz) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dz * dz;
            let t = if len2 > 0.0 {
                (((x - a.0) * dx + (z - a.1) * dz) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (px, pz) = (a.0 + t * dx, a.1 + t * dz);
            let d2 = (x - px).powi(2) + (z - pz).powi(2);
            let v = (1.0 - t) * self.values[e[0]] + t * self.values[e[1]];
            if best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, v));
            }
        }
        Sample {
            value: best.map_or(0.0, |b| b.1),
            outside: true,
        }
    }

    pub fn pore_pressure(&self, x: f64, z: f64, gamma_w: f64) -> Sample {
        let s = self.interpolate(x, z);
        let u = match self.quantity {
            GridQuantity::Pressure => s.value,
            GridQuantity::Head => gamma_w * (s.value - z),
        };
        Sample {
            value: u.max(0.0),
            outside: s.outside,
        }
    }
}
