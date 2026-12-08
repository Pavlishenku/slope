use crate::geom::{self, P2};
use crate::model::{Reinforcement, Strength};
use crate::piles::PileRow;
use crate::results::Governing;
use crate::slicing::{self, BaseForce, Context, Sliced, Surface};

pub fn governing(tensile: f64, pull_outs: &[f64], spacing: f64, gamma: f64) -> (f64, Governing) {
    let p = pull_outs.iter().copied().fold(f64::INFINITY, f64::min);
    let (r, g) = if tensile <= p {
        (tensile, Governing::Tensile)
    } else {
        (p, Governing::PullOut)
    };
    (r / spacing / gamma, g)
}

pub fn bar_pull_out(bond: f64, diameter: f64, l: f64) -> f64 {
    bond * std::f64::consts::PI * diameter * l.max(0.0)
}

pub fn forces(
    ctx: &Context,
    reinforcements: &[Reinforcement],
    inactive: &[u32],
    sl: &Sliced,
) -> Vec<BaseForce> {
    let section = ctx.section;
    let gamma = ctx.factors.gamma_reinforcement;
    let side = slicing::into_slope(section);
    let eps = 1e-6 * section.scale();
    let mut out = Vec::new();
    for r in reinforcements {
        if inactive.contains(&r.id()) {
            continue;
        }
        let id = r.id();
        match *r {
            Reinforcement::Nail {
                head,
                angle,
                length,
                spacing,
                tensile,
                bond,
                diameter,
                ..
            } => {
                let Some(c) = bar_crossing(ctx, sl, head, angle, side, length, eps) else {
                    continue;
                };
                let (front, stable) = if c.head_in_mass {
                    (c.t, length - c.t)
                } else {
                    (length - c.t, c.t)
                };
                let (f, g) = governing(
                    tensile,
                    &[
                        bar_pull_out(bond, diameter, stable),
                        bar_pull_out(bond, diameter, front),
                    ],
                    spacing,
                    gamma,
                );
                out.push(c.force(id, f, g));
            }
            Reinforcement::Anchor {
                head,
                angle,
                free_length,
                bond_length,
                spacing,
                tensile,
                bond,
                diameter,
                ..
            } => {
                let total = free_length + bond_length;
                let Some(c) = bar_crossing(ctx, sl, head, angle, side, total, eps) else {
                    continue;
                };
                let (s0, s1) = if c.head_in_mass {
                    (c.t, total)
                } else {
                    (0.0, c.t)
                };
                let bonded = (s1.min(total) - s0.max(free_length)).max(0.0);
                if bonded <= 0.0 {
                    continue;
                }
                let (f, g) = governing(
                    tensile,
                    &[bar_pull_out(bond, diameter, bonded)],
                    spacing,
                    gamma,
                );
                out.push(c.force(id, f, g));
            }
            Reinforcement::Geosynthetic {
                z,
                x1,
                x2,
                tensile,
                interface,
                ..
            } => {
                let d = sl.direction;
                let crossing = sl
                    .surface
                    .crossings_with_segment((x1, z), (x2, z))
                    .into_iter()
                    .map(|p| p.0)
                    .filter(|&x| x > sl.entry.0 && x < sl.exit.0)
                    .filter(|&x| {
                        slicing::inside_mass(section, sl, (x + d * eps, z))
                            && !slicing::inside_mass(section, sl, (x - d * eps, z))
                    })
                    .fold(None, |a: Option<f64>, x| Some(a.map_or(x, |b| b.min(x))));
                let Some(xc) = crossing else {
                    continue;
                };
                let (a, b) = if d > 0.0 { (x1, xc) } else { (xc, x2) };
                let p = 2.0 * interface * friction_integral(ctx, z, a, b);
                let (f, g) = governing(tensile, &[p], 1.0, gamma);
                out.push(BaseForce {
                    reinforcement: id,
                    at: (xc, z),
                    fx: -d * f,
                    fz: 0.0,
                    force: f,
                    governing: g,
                    resisting: false,
                    pile: None,
                    row: None,
                });
            }
            Reinforcement::Pile {
                x,
                z_top,
                z_bottom,
                spacing,
                shear,
                soil_pressure,
                ..
            } => {
                if !(x > sl.entry.0 && x < sl.exit.0) {
                    continue;
                }
                let Some(zs) = sl.surface.z(x) else {
                    continue;
                };
                if !(zs > z_bottom && zs < z_top) {
                    continue;
                }
                if let Some(sp) = soil_pressure {
                    let row = PileRow {
                        x,
                        head: section.ground_z(x).map_or(z_top, |g| g.min(z_top)),
                        z_slip: zs,
                        spacing,
                        d2: spacing - sp.diameter,
                        shear: sp.shear_limit.then_some(shear / gamma),
                        moment: sp.moment.map(|m| m / gamma),
                        mobilized: sp.mobilized,
                        direction: sl.direction,
                    };

                    let p = crate::piles::row_force(ctx, &row, 1.0);
                    let f = p.resistance / spacing;
                    out.push(BaseForce {
                        reinforcement: id,
                        at: (x, zs),
                        fx: -row.direction * f,
                        fz: 0.0,
                        force: f,
                        governing: Governing::Shear,
                        resisting: true,
                        pile: Some(p),
                        row: Some(row),
                    });
                    continue;
                }
                let slope = surface_slope(&sl.surface, x);
                let n = (1.0 + slope * slope).sqrt();
                let f = shear / spacing / gamma;
                let d = sl.direction;
                out.push(BaseForce {
                    reinforcement: id,
                    at: (x, zs),
                    fx: -d * f / n,
                    fz: -d * f * slope / n,
                    force: f,
                    governing: Governing::Shear,
                    resisting: false,
                    pile: None,
                    row: None,
                });
            }
        }
    }
    out
}

struct BarCrossing {
    t: f64,
    at: P2,

    dir: P2,
    head_in_mass: bool,
}

impl BarCrossing {
    fn force(&self, id: u32, f: f64, g: Governing) -> BaseForce {
        let s = if self.head_in_mass { 1.0 } else { -1.0 };
        BaseForce {
            reinforcement: id,
            at: self.at,
            fx: s * f * self.dir.0,
            fz: s * f * self.dir.1,
            force: f,
            governing: g,
            resisting: false,
            pile: None,
            row: None,
        }
    }
}

fn bar_crossing(
    ctx: &Context,
    sl: &Sliced,
    head: P2,
    angle: f64,
    side: f64,
    length: f64,
    eps: f64,
) -> Option<BarCrossing> {
    if length <= 0.0 {
        return None;
    }
    let end = slicing::bar_point(head, angle, side, length);
    let dir = ((end.0 - head.0) / length, (end.1 - head.1) / length);
    let dist = |p: P2| ((p.0 - head.0).powi(2) + (p.1 - head.1).powi(2)).sqrt();
    let mut cands: Vec<(f64, P2)> = sl
        .surface
        .crossings_with_segment(head, end)
        .into_iter()
        .filter(|p| p.0 > sl.entry.0 && p.0 < sl.exit.0)
        .map(|p| (dist(p), p))
        .collect();
    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (t, at) = *cands.first()?;
    let probe = |s: f64| {
        let tt = (t + s * eps).clamp(0.0, length);
        (head.0 + dir.0 * tt, head.1 + dir.1 * tt)
    };
    let before = slicing::inside_mass(ctx.section, sl, probe(-1.0));
    let after = slicing::inside_mass(ctx.section, sl, probe(1.0));
    let head_in_mass = match (before, after) {
        (true, false) => true,
        (false, true) => false,
        _ => return None,
    };
    Some(BarCrossing {
        t,
        at,
        dir,
        head_in_mass,
    })
}

fn surface_slope(surface: &Surface, x: f64) -> f64 {
    match surface {
        Surface::Circle { xc, r, .. } => {
            let dx = x - xc;
            dx / (r * r - dx * dx).max(1e-300).sqrt()
        }
        Surface::Polyline(p) => {
            let slope = |w: &[P2]| (w[1].1 - w[0].1) / (w[1].0 - w[0].0);
            let mut sum = 0.0;
            let mut k = 0.0;
            for w in p.windows(2) {
                if x >= w[0].0 && x <= w[1].0 {
                    sum += slope(w);
                    k += 1.0;
                }
            }
            if k > 0.0 {
                sum / k
            } else {
                0.0
            }
        }
    }
}

pub fn friction_integral(ctx: &Context, z: f64, a: f64, b: f64) -> f64 {
    if b <= a {
        return 0.0;
    }
    let section = ctx.section;
    let cond = &ctx.cond;
    let mut br = vec![a, b];
    br.extend(section.vertex_xs.iter().copied());
    for e in &section.edges {
        if let Some((_, _, p)) = geom::segment_intersection(e.a, e.b, (a, z), (b, z)) {
            br.push(p.0);
        }
    }
    for line in &cond.lines {
        br.extend(line.iter().map(|p| p.0));
        for w in line.windows(2) {
            if let Some((_, _, p)) = geom::segment_intersection(w[0], w[1], (a, z), (b, z)) {
                br.push(p.0);
            }
        }
    }
    br.retain(|x| *x >= a && *x <= b);
    geom::sort_dedup(&mut br, 1e-12 * section.scale());
    let gg = ctx.factors.gamma_gamma;
    let gphi = ctx.factors.gamma_phi;
    let integrand = |x: f64| -> f64 {
        let Some(k) = section.region_at(x, z) else {
            return 0.0;
        };
        let soil_idx = section.regions[k].soil;
        let strength = &section.soils[soil_idx].strength;
        if matches!(strength, Strength::Undrained { .. }) {
            return 0.0;
        }
        let sv =
            gg * cond.column_weight(section, x, z).0 + cond.gamma_w * cond.ponded_depth(section, x);
        let u = cond.pore_pressure(section, soil_idx, x, z);
        crate::strength::friction_stress(strength, (sv - u).max(0.0), gphi)
    };
    let mut total = 0.0;
    for w in br.windows(2) {
        for i in 0..4 {
            let lo = w[0] + (w[1] - w[0]) * f64::from(i) / 4.0;
            let hi = w[0] + (w[1] - w[0]) * f64::from(i + 1) / 4.0;
            total += slicing::gauss2(lo, hi, integrand);
        }
    }
    total
}
