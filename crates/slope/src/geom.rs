pub type P2 = (f64, f64);

pub fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

pub fn signed_area(ring: &[P2]) -> f64 {
    let n = ring.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        s += a.0 * b.1 - b.0 * a.1;
    }
    0.5 * s
}

pub fn point_in_polygon(p: P2, ring: &[P2]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (ring[i], ring[j]);
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1);
            if p.0 < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

pub fn polyline_z_side(poly: &[P2], x: f64, right: bool) -> Option<f64> {
    let n = poly.len();
    if n == 0 || x < poly[0].0 || x > poly[n - 1].0 {
        return None;
    }
    if right {
        let k = poly.iter().rposition(|p| p.0 <= x)?;
        if poly[k].0 == x || k == n - 1 {
            return Some(poly[k].1);
        }
        let (a, b) = (poly[k], poly[k + 1]);
        Some(a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0))
    } else {
        let k = poly.iter().position(|p| p.0 >= x)?;
        if poly[k].0 == x || k == 0 {
            return Some(poly[k].1);
        }
        let (a, b) = (poly[k - 1], poly[k]);
        Some(a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0))
    }
}

pub fn polyline_z(poly: &[P2], x: f64) -> Option<f64> {
    let r = polyline_z_side(poly, x, true)?;
    let l = polyline_z_side(poly, x, false)?;
    Some(r.max(l))
}

pub fn head_at(line: &[P2], x: f64) -> Option<f64> {
    let n = line.len();
    if n == 0 {
        return None;
    }
    if x <= line[0].0 {
        return Some(line[0].1);
    }
    if x >= line[n - 1].0 {
        return Some(line[n - 1].1);
    }
    polyline_z(line, x)
}

pub fn segment_intersection(a: P2, b: P2, c: P2, d: P2) -> Option<(f64, f64, P2)> {
    let r = (b.0 - a.0, b.1 - a.1);
    let q = (d.0 - c.0, d.1 - c.1);
    let den = r.0 * q.1 - r.1 * q.0;
    let scale = (r.0.abs() + r.1.abs()) * (q.0.abs() + q.1.abs());
    if den.abs() <= 1e-14 * scale || scale == 0.0 {
        return None;
    }
    let w = (c.0 - a.0, c.1 - a.1);
    let t = (w.0 * q.1 - w.1 * q.0) / den;
    let s = (w.0 * r.1 - w.1 * r.0) / den;
    let eps = 1e-12;
    if t < -eps || t > 1.0 + eps || s < -eps || s > 1.0 + eps {
        return None;
    }
    let t = t.clamp(0.0, 1.0);
    let s = s.clamp(0.0, 1.0);
    Some((t, s, (a.0 + t * r.0, a.1 + t * r.1)))
}

pub fn segments_cross_properly(a: P2, b: P2, c: P2, d: P2) -> bool {
    match segment_intersection(a, b, c, d) {
        Some((t, s, _)) => {
            let e = 1e-9;
            t > e && t < 1.0 - e && s > e && s < 1.0 - e
        }
        None => false,
    }
}

pub fn collinear_overlap(a: P2, b: P2, c: P2, d: P2) -> f64 {
    let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    if len == 0.0 {
        return 0.0;
    }
    let tol = 1e-9 * len;
    if orient(a, b, c).abs() / len > tol || orient(a, b, d).abs() / len > tol {
        return 0.0;
    }
    let u = ((b.0 - a.0) / len, (b.1 - a.1) / len);
    let pc = (c.0 - a.0) * u.0 + (c.1 - a.1) * u.1;
    let pd = (d.0 - a.0) * u.0 + (d.1 - a.1) * u.1;
    let (lo, hi) = (pc.min(pd), pc.max(pd));
    (hi.min(len) - lo.max(0.0)).max(0.0)
}

pub fn segment_circle(a: P2, b: P2, centre: P2, r: f64) -> Vec<f64> {
    let d = (b.0 - a.0, b.1 - a.1);
    let f = (a.0 - centre.0, a.1 - centre.1);
    let aa = d.0 * d.0 + d.1 * d.1;
    if aa == 0.0 {
        return Vec::new();
    }
    let bb = 2.0 * (f.0 * d.0 + f.1 * d.1);
    let cc = f.0 * f.0 + f.1 * f.1 - r * r;
    let disc = bb * bb - 4.0 * aa * cc;
    if disc < 0.0 {
        return Vec::new();
    }
    let sq = disc.sqrt();

    let q = -0.5 * (bb + bb.signum() * sq);
    let mut roots = if q == 0.0 {
        vec![0.0]
    } else {
        vec![q / aa, cc / q]
    };
    roots.sort_by(f64::total_cmp);
    roots.dedup_by(|x, y| (*x - *y).abs() <= 1e-15);
    let eps = 1e-12;
    roots
        .into_iter()
        .filter(|t| *t >= -eps && *t <= 1.0 + eps)
        .map(|t| t.clamp(0.0, 1.0))
        .collect()
}

pub fn lower_arc_z(centre: P2, r: f64, x: f64) -> Option<f64> {
    let dx = x - centre.0;
    let h = r * r - dx * dx;
    if h < 0.0 {
        if h > -1e-12 * r * r {
            return Some(centre.1);
        }
        return None;
    }
    Some(centre.1 - h.sqrt())
}

pub fn vertical_intervals(ring: &[P2], x: f64) -> Vec<(f64, f64)> {
    let n = ring.len();
    let mut zs = Vec::new();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if a.0 == b.0 {
            continue;
        }
        let (lo, hi) = if a.0 < b.0 { (a, b) } else { (b, a) };
        if x >= lo.0 && x < hi.0 {
            zs.push(lo.1 + (hi.1 - lo.1) * (x - lo.0) / (hi.0 - lo.0));
        }
    }
    zs.sort_by(f64::total_cmp);
    zs.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

pub fn linspace(a: f64, b: f64, n: u32) -> Vec<f64> {
    if n <= 1 {
        return vec![a];
    }
    (0..n)
        .map(|i| a + (b - a) * f64::from(i) / f64::from(n - 1))
        .collect()
}

pub fn point_segment_distance(p: P2, a: P2, b: P2) -> f64 {
    let d = (b.0 - a.0, b.1 - a.1);
    let l2 = d.0 * d.0 + d.1 * d.1;
    let t = if l2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / l2).clamp(0.0, 1.0)
    };
    let q = (a.0 + t * d.0, a.1 + t * d.1);
    ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()
}

pub fn sort_dedup(v: &mut Vec<f64>, tol: f64) {
    v.sort_by(f64::total_cmp);
    v.dedup_by(|b, a| (*b - *a).abs() <= tol);
}
