use crate::geom::{self, P2};
use crate::model::{Factors, Load, LoadNature, Reinforcement, Seismic, Strength, TensionCrack};
use crate::results::{Governing, PileForce, SurfaceGeometry};
use crate::section::{Conditions, Section};

const MIN_DEPTH_REL: f64 = 1e-6;

const X_TOL_REL: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    Circle { xc: f64, zc: f64, r: f64 },
    Polyline(Vec<P2>),
}

impl Surface {
    pub fn z(&self, x: f64) -> Option<f64> {
        match self {
            Surface::Circle { xc, zc, r } => geom::lower_arc_z((*xc, *zc), *r, x),
            Surface::Polyline(p) => geom::polyline_z(p, x),
        }
    }

    pub fn domain(&self) -> (f64, f64) {
        match self {
            Surface::Circle { xc, r, .. } => (xc - r, xc + r),
            Surface::Polyline(p) => (p[0].0, p[p.len() - 1].0),
        }
    }

    pub fn geometry(&self) -> SurfaceGeometry {
        match self {
            Surface::Circle { xc, zc, r } => SurfaceGeometry::Circle {
                xc: *xc,
                zc: *zc,
                r: *r,
            },
            Surface::Polyline(p) => SurfaceGeometry::Polyline { points: p.clone() },
        }
    }

    pub fn crossings_with_segment(&self, a: P2, b: P2) -> Vec<P2> {
        match self {
            Surface::Circle { xc, zc, r } => geom::segment_circle(a, b, (*xc, *zc), *r)
                .into_iter()
                .map(|t| (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)))
                .filter(|p| p.1 <= zc + 1e-12 * r.max(1.0))
                .collect(),
            Surface::Polyline(pts) => pts
                .windows(2)
                .filter_map(|w| geom::segment_intersection(w[0], w[1], a, b).map(|(_, _, p)| p))
                .collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointForce {
    pub fx: f64,
    pub fz: f64,
    pub x: f64,
    pub z: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BaseForce {
    pub reinforcement: u32,
    pub at: P2,
    pub fx: f64,
    pub fz: f64,

    pub force: f64,
    pub governing: Governing,

    pub resisting: bool,

    pub pile: Option<PileForce>,

    pub row: Option<crate::piles::PileRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub x_left: f64,
    pub x_right: f64,
    pub z_top_left: f64,
    pub z_top_right: f64,
    pub z_base_left: f64,
    pub z_base_right: f64,

    pub alpha: f64,
    pub base_length: f64,

    pub weight: f64,
    pub x_g: f64,
    pub z_g: f64,

    pub area: f64,

    pub forces: Vec<PointForce>,

    pub top_load: f64,

    pub u: f64,

    pub u_shift: f64,

    pub c: f64,

    pub tan_phi: f64,
    pub undrained: bool,

    pub soil: u32,

    pub envelope: Option<crate::strength::DesignEnvelope>,
}

impl Slice {
    pub fn width(&self) -> f64 {
        self.x_right - self.x_left
    }

    pub fn base_mid(&self) -> P2 {
        (
            0.5 * (self.x_left + self.x_right),
            0.5 * (self.z_base_left + self.z_base_right),
        )
    }
}

#[derive(Clone, Debug)]
pub struct Sliced {
    pub surface: Surface,

    pub entry: P2,

    pub exit: P2,
    pub slices: Vec<Slice>,

    pub direction: f64,

    pub axis: P2,

    pub base_forces: Vec<BaseForce>,

    pub crack: Option<Crack>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crack {
    pub x: f64,

    pub z_bottom: f64,
    pub z_top: f64,

    pub water_level: f64,

    pub water_force: f64,

    pub right: bool,
}

impl Sliced {
    pub fn is_circle(&self) -> bool {
        matches!(self.surface, Surface::Circle { .. })
    }
    pub fn weight(&self) -> f64 {
        self.slices.iter().map(|s| s.weight).sum()
    }
    pub fn area(&self) -> f64 {
        self.slices.iter().map(|s| s.area).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    NoMass,

    TooSmall,

    BaseOutsideSoil,

    InCrackZone,
}

impl Invalid {
    pub fn message(self) -> &'static str {
        match self {
            Invalid::NoMass => "the surface does not cut the ground into a closed sliding mass",
            Invalid::TooSmall => "the sliding mass is too thin",
            Invalid::BaseOutsideSoil => "the surface passes outside the soil regions",
            Invalid::InCrackZone => {
                "the surface lies within the tension-crack depth everywhere (no sliding base)"
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Context<'a> {
    pub section: &'a Section,
    pub cond: Conditions,
    pub factors: Factors,
    pub loads: Vec<Load>,
    pub seismic: Option<Seismic>,

    pub count: u32,

    pub reinforcements: Vec<(u32, P2, P2)>,

    pub crack: Option<TensionCrack>,

    pub break_lines: Vec<Vec<P2>>,
}

impl<'a> Context<'a> {
    fn water_breaks(&self, surface: &Surface, out: &mut Vec<f64>) {
        let s = self.section;
        let pad = s.scale();
        for line in self.cond.lines.iter().chain(&self.break_lines) {
            let ext = extended(line, s.x_min - pad, s.x_max + pad);
            for p in &ext {
                out.push(p.0);
            }
            for w in ext.windows(2) {
                for g in s.ground.windows(2) {
                    if let Some((_, _, p)) = geom::segment_intersection(w[0], w[1], g[0], g[1]) {
                        out.push(p.0);
                    }
                }
                for p in surface.crossings_with_segment(w[0], w[1]) {
                    out.push(p.0);
                }
            }
        }
    }
}

fn extended(line: &[P2], x0: f64, x1: f64) -> Vec<P2> {
    let mut v = Vec::with_capacity(line.len() + 2);
    if line[0].0 > x0 {
        v.push((x0, line[0].1));
    }
    v.extend_from_slice(line);
    let last = line[line.len() - 1];
    if last.0 < x1 {
        v.push((x1, last.1));
    }
    v
}

pub fn mass(section: &Section, surface: &Surface) -> Result<(f64, f64), Invalid> {
    let g = &section.ground;
    if g.len() < 2 {
        return Err(Invalid::NoMass);
    }
    let (da, db) = surface.domain();
    let lo = da.max(g[0].0);
    let hi = db.min(g[g.len() - 1].0);
    let scale = section.scale();
    let tol = X_TOL_REL * scale;
    if hi - lo <= tol {
        return Err(Invalid::NoMass);
    }
    let mut ev = vec![lo, hi];
    for w in g.windows(2) {
        if w[0].0 == w[1].0 {
            ev.push(w[0].0);
        }
        for p in surface.crossings_with_segment(w[0], w[1]) {
            ev.push(p.0);
        }
    }
    ev.retain(|x| *x >= lo && *x <= hi);
    geom::sort_dedup(&mut ev, tol);
    let ztol = 1e-9 * scale;
    let diff = |x: f64| -> Option<f64> { Some(surface.z(x)? - section.ground_z(x)?) };

    let inside: Vec<bool> = ev
        .windows(2)
        .map(|w| diff(0.5 * (w[0] + w[1])).is_some_and(|d| d < -ztol))
        .collect();
    let mut best: Option<(f64, f64, f64)> = None;
    let mut k = 0;
    while k < inside.len() {
        if !inside[k] {
            k += 1;
            continue;
        }
        let start = k;
        while k < inside.len() && inside[k] {
            k += 1;
        }
        let (xa, xb) = (ev[start], ev[k]);

        let closed = |x: f64, right_side: bool| -> bool {
            if (x - lo).abs() > tol && (x - hi).abs() > tol {
                return true;
            }
            let zs = surface.z(x);
            let zg = section.ground_z_side(x, right_side);
            matches!((zs, zg), (Some(a), Some(b)) if (a - b).abs() <= 1e-7 * scale || a >= b)
        };
        if !closed(xa, true) || !closed(xb, false) {
            continue;
        }

        let mut area = 0.0;
        for w in ev[start..=k].windows(2) {
            area += gauss2(w[0], w[1], |x| -diff(x).unwrap_or(0.0));
        }
        if best.is_none_or(|b| area > b.2) {
            best = Some((xa, xb, area));
        }
    }
    let (xa, xb, _) = best.ok_or(Invalid::NoMass)?;
    Ok((xa, xb))
}

pub fn gauss2(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    let h = 0.5 * (b - a);
    let m = 0.5 * (a + b);
    let g = h / 3f64.sqrt();
    h * (f(m - g) + f(m + g))
}

pub fn slice(
    ctx: &Context,
    surface: &Surface,
    base_forces: &[BaseForce],
) -> Result<Sliced, Invalid> {
    let section = ctx.section;
    let scale = section.scale();
    let tol = X_TOL_REL * scale;
    let (xa, xb) = mass(section, surface)?;
    let (xa, xb, crack) = match &ctx.crack {
        Some(tc) => truncate_at_crack(ctx, surface, xa, xb, tc)?,
        None => (xa, xb, None),
    };
    let za = surface.z(xa).ok_or(Invalid::NoMass)?;
    let zb = surface.z(xb).ok_or(Invalid::NoMass)?;

    let mut br = vec![xa, xb];
    br.extend(section.ground.iter().map(|p| p.0));
    br.extend(section.vertex_xs.iter().copied());
    if let Surface::Polyline(p) = surface {
        br.extend(p.iter().map(|q| q.0));
    }
    for e in &section.edges {
        for p in surface.crossings_with_segment(e.a, e.b) {
            br.push(p.0);
        }
    }
    ctx.water_breaks(surface, &mut br);
    for l in &ctx.loads {
        match *l {
            Load::Strip { x1, x2, .. } => br.extend([x1, x2]),
            Load::Line { x, .. } => br.push(x),
        }
    }
    for (_, a, b) in &ctx.reinforcements {
        for p in surface.crossings_with_segment(*a, *b) {
            br.push(p.0);
        }
    }
    br.extend(base_forces.iter().map(|f| f.at.0));
    br.retain(|x| *x >= xa && *x <= xb);
    geom::sort_dedup(&mut br, tol);

    if let Some(f) = br.first_mut() {
        *f = xa;
    }
    if let Some(l) = br.last_mut() {
        *l = xb;
    }
    let h = (xb - xa) / f64::from(ctx.count.max(1));
    let mut edges = vec![xa];
    for w in br.windows(2) {
        let k = (((w[1] - w[0]) / h) - 1e-9).ceil().max(1.0) as usize;
        for i in 1..k {
            edges.push(w[0] + (w[1] - w[0]) * i as f64 / k as f64);
        }
        edges.push(w[1]);
    }

    let base_at = |x: f64| -> f64 {
        if x == xa {
            za
        } else if x == xb {
            zb
        } else {
            surface.z(x).unwrap_or(za)
        }
    };

    let gg = ctx.factors.gamma_gamma;
    let mut slices = Vec::with_capacity(edges.len());
    let mut max_depth = 0.0f64;
    for w in edges.windows(2) {
        let (xl, xr) = (w[0], w[1]);
        let (zbl, zbr) = (base_at(xl), base_at(xr));
        let ztl = section.ground_z_side(xl, true).ok_or(Invalid::NoMass)?;
        let ztr = section.ground_z_side(xr, false).ok_or(Invalid::NoMass)?;
        max_depth = max_depth.max(ztl - zbl).max(ztr - zbr);
        let b = xr - xl;
        let base = |x: f64| zbl + (zbr - zbl) * (x - xl) / b;

        let mut lines: Vec<(f64, f64)> = vec![(zbl, zbr)];
        for line in &ctx.cond.lines {
            if let (Some(a), Some(c)) = (geom::head_at(line, xl), geom::head_at(line, xr)) {
                lines.push((a, c));
            }
        }
        let n_lines = lines.len();
        for e in &section.edges {
            if e.a.0 <= xl + tol && e.b.0 >= xr - tol && e.b.0 > e.a.0 {
                lines.push((e.z_at(xl), e.z_at(xr)));
            }
        }
        let mut sub = vec![xl, xr];
        for i in 0..n_lines {
            for j in i + 1..lines.len() {
                let dl = lines[i].0 - lines[j].0;
                let dr = lines[i].1 - lines[j].1;
                if dl * dr < 0.0 {
                    sub.push(xl + b * dl / (dl - dr));
                }
            }
        }
        geom::sort_dedup(&mut sub, 1e-12 * scale);
        let (mut w_int, mut wx, mut wz) = (0.0, 0.0, 0.0);
        for s in sub.windows(2) {
            let hh = 0.5 * (s[1] - s[0]);
            let m = 0.5 * (s[0] + s[1]);
            let g = hh / 3f64.sqrt();
            for xq in [m - g, m + g] {
                let (cw, cm) = ctx.cond.column_weight(section, xq, base(xq));
                w_int += hh * cw;
                wx += hh * cw * xq;
                wz += hh * cm;
            }
        }
        let weight = gg * w_int;
        let (x_g, z_g) = if w_int > 0.0 {
            (wx / w_int, wz / w_int)
        } else {
            (0.5 * (xl + xr), 0.25 * (zbl + zbr + ztl + ztr))
        };
        let area = 0.5 * b * ((ztl - zbl) + (ztr - zbr));
        let alpha = (zbr - zbl).atan2(b);
        let base_length = (b * b + (zbr - zbl).powi(2)).sqrt();

        let (xm, zm) = (0.5 * (xl + xr), 0.5 * (zbl + zbr));
        let eps = 1e-9 * scale;
        let region = section
            .region_at(xm, zm + eps)
            .or_else(|| section.region_at(xm, zm - eps))
            .ok_or(Invalid::BaseOutsideSoil)?;
        let soil_idx = section.regions[region].soil;
        let soil = &section.soils[soil_idx];
        let u = ctx.cond.pore_pressure(section, soil_idx, xm, zm);
        let ul = ctx.cond.pore_pressure(section, soil_idx, xl, zbl);
        let ur = ctx.cond.pore_pressure(section, soil_idx, xr, zbr);
        let u_shift = if ul + ur > 0.0 {
            ((ul + 2.0 * ur) / (3.0 * (ul + ur)) - 0.5) * base_length
        } else {
            0.0
        };
        let f = &ctx.factors;
        let mut envelope = None;
        let (c, tan_phi, undrained) = match soil.strength {
            Strength::MohrCoulomb { c, phi } => (c / f.gamma_c, phi.tan() / f.gamma_phi, false),
            Strength::Undrained {
                cu,
                gradient,
                z_ref,
            } => (
                (cu + gradient * (z_ref - zm).max(0.0)) / f.gamma_cu,
                0.0,
                true,
            ),
            Strength::PowerLaw { .. } | Strength::HoekBrown { .. } => {
                let e = crate::strength::DesignEnvelope {
                    envelope: crate::strength::Envelope::of(&soil.strength)
                        .expect("an envelope law"),
                    factor: f.gamma_phi,
                };

                let sigma = (weight / b) * alpha.cos().powi(2) - u;
                let (c, k, _) = e.linearise(sigma);
                envelope = Some(e);
                (c, k, false)
            }
            Strength::Anisotropic { .. } | Strength::AnisotropicTable { .. } => {
                let (c, phi) =
                    crate::strength::anisotropic(&soil.strength, alpha).unwrap_or((0.0, 0.0));
                if crate::strength::anisotropic_undrained(&soil.strength) {
                    (c / f.gamma_cu, 0.0, true)
                } else {
                    (c / f.gamma_c, phi.tan() / f.gamma_phi, false)
                }
            }
        };
        slices.push(Slice {
            x_left: xl,
            x_right: xr,
            z_top_left: ztl,
            z_top_right: ztr,
            z_base_left: zbl,
            z_base_right: zbr,
            alpha,
            base_length,
            weight,
            x_g,
            z_g,
            area,
            forces: Vec::new(),
            top_load: 0.0,
            u,
            u_shift,
            c,
            tan_phi,
            undrained,
            soil: soil.id,
            envelope,
        });
    }
    if slices.is_empty() || max_depth < MIN_DEPTH_REL * scale {
        return Err(Invalid::TooSmall);
    }

    let drive: f64 = slices.iter().map(|s| -s.weight * s.alpha.sin()).sum();
    let direction = if drive >= 0.0 { 1.0 } else { -1.0 };
    let axis = match surface {
        Surface::Circle { xc, zc, .. } => (*xc, *zc),
        Surface::Polyline(_) => polyline_axis((xa, za), (xb, zb), &slices),
    };
    let mut sliced = Sliced {
        surface: surface.clone(),
        entry: (xa, za),
        exit: (xb, zb),
        slices,
        direction,
        axis,
        base_forces: Vec::new(),
        crack,
    };
    add_water(ctx, &mut sliced);
    add_crack_water(ctx, &mut sliced);
    add_loads(ctx, &mut sliced);
    attach_base_forces(&mut sliced, base_forces);
    Ok(sliced)
}

pub fn rankine_crack_depth(strength: &Strength, gamma: f64, z: f64) -> f64 {
    match *strength {
        Strength::MohrCoulomb { c, phi } => {
            let ka = (1.0 - phi.sin()) / (1.0 + phi.sin());
            2.0 * c / (gamma * ka.sqrt())
        }
        Strength::Undrained {
            cu,
            gradient,
            z_ref,
        } => 2.0 * (cu + gradient * (z_ref - z).max(0.0)) / gamma,

        Strength::PowerLaw { .. }
        | Strength::HoekBrown { .. }
        | Strength::Anisotropic { .. }
        | Strength::AnisotropicTable { .. } => 0.0,
    }
}

const CRACK_SAMPLES: usize = 512;

fn truncate_at_crack(
    ctx: &Context,
    surface: &Surface,
    xa: f64,
    xb: f64,
    tc: &TensionCrack,
) -> Result<(f64, f64, Option<Crack>), Invalid> {
    let section = ctx.section;
    let scale = section.scale();
    let (ga, gb) = (
        section.ground_z(xa).ok_or(Invalid::NoMass)?,
        section.ground_z(xb).ok_or(Invalid::NoMass)?,
    );

    let right = if (gb - ga).abs() > 1e-9 * scale {
        gb > ga
    } else {
        into_slope(section) > 0.0
    };
    let depth = match tc.depth {
        Some(d) => d,
        None => {
            let eps = 1e-6 * scale;
            let x_in = if right { xb - eps } else { xa + eps };
            let zg = section.ground_z(x_in).ok_or(Invalid::NoMass)?;
            match section.region_at(x_in, zg - eps) {
                Some(k) => {
                    let soil = section.soil_of(k);
                    rankine_crack_depth(&soil.strength, soil.gamma, zg)
                }
                None => 0.0,
            }
        }
    };
    if depth.is_nan() || depth <= 0.0 {
        return Ok((xa, xb, None));
    }

    let gap = |x: f64| -> Option<f64> { Some(section.ground_z(x)? - surface.z(x)? - depth) };
    let mut xs: Vec<f64> = (0..=CRACK_SAMPLES)
        .map(|i| xa + (xb - xa) * i as f64 / CRACK_SAMPLES as f64)
        .collect();
    xs.extend(section.ground.iter().map(|p| p.0));
    if let Surface::Polyline(p) = surface {
        xs.extend(p.iter().map(|q| q.0));
    }
    xs.retain(|x| *x >= xa && *x <= xb);
    geom::sort_dedup(&mut xs, X_TOL_REL * scale);
    if right {
        xs.reverse();
    }

    let mut prev: Option<f64> = None;
    let mut hit: Option<(f64, f64)> = None;
    for &x in &xs {
        if gap(x).is_some_and(|g| g >= 0.0) {
            hit = Some((prev.unwrap_or(x), x));
            break;
        }
        prev = Some(x);
    }
    let (mut a, mut b) = hit.ok_or(Invalid::InCrackZone)?;

    for _ in 0..80 {
        let m = 0.5 * (a + b);
        if m == a || m == b {
            break;
        }
        if gap(m).is_some_and(|g| g >= 0.0) {
            b = m;
        } else {
            a = m;
        }
    }
    let x = b;
    let z_top = section.ground_z(x).ok_or(Invalid::NoMass)?;
    let z_bottom = surface.z(x).ok_or(Invalid::NoMass)?;
    let crack = Crack {
        x,
        z_bottom,
        z_top,
        water_level: z_bottom,
        water_force: 0.0,
        right,
    };
    let (na, nb) = if right { (xa, x) } else { (x, xb) };
    if nb - na <= X_TOL_REL * scale {
        return Err(Invalid::InCrackZone);
    }
    Ok((na, nb, Some(crack)))
}

fn add_crack_water(ctx: &Context, sl: &mut Sliced) {
    let (Some(mut c), Some(tc)) = (sl.crack, ctx.crack.as_ref()) else {
        return;
    };
    let mut h = c.z_bottom + tc.fill.clamp(0.0, 1.0) * (c.z_top - c.z_bottom);
    if let Some(hp) = ctx.cond.phreatic_head(c.x) {
        h = h.max(hp);
    }
    c.water_level = h.max(c.z_bottom);
    let (bot, top) = (c.z_bottom, c.z_top.min(h));
    if top > bot {
        let gw = ctx.cond.gamma_w;
        let force = 0.5 * gw * ((h - bot).powi(2) - (h - top).powi(2));
        let mom = gw * (0.5 * h * (top * top - bot * bot) - (top.powi(3) - bot.powi(3)) / 3.0);
        c.water_force = force;
        let i = if c.right { sl.slices.len() - 1 } else { 0 };
        sl.slices[i].forces.push(PointForce {
            fx: if c.right { -force } else { force },
            fz: 0.0,
            x: c.x,
            z: mom / force,
        });
    }
    sl.crack = Some(c);
}

pub fn attach_base_forces(sliced: &mut Sliced, base_forces: &[BaseForce]) {
    let xb = sliced.exit.0;
    for bf in base_forces {
        if bf.resisting {
            sliced.base_forces.push(*bf);
            continue;
        }
        if let Some(s) = slice_containing(&sliced.slices, bf.at.0, xb) {
            sliced.slices[s].forces.push(PointForce {
                fx: bf.fx,
                fz: bf.fz,
                x: bf.at.0,
                z: bf.at.1,
            });
        }
        sliced.base_forces.push(*bf);
    }
}

pub fn has_resisting(sliced: &Sliced) -> bool {
    sliced.base_forces.iter().any(|b| b.resisting)
}

pub fn resisting_force(ctx: &Context, bf: &BaseForce, f: f64) -> (f64, Option<PileForce>) {
    match &bf.row {
        Some(row) if row.mobilized => {
            let p = crate::piles::row_force(ctx, row, f);
            (p.resistance / row.spacing, Some(p))
        }
        _ => (bf.force, bf.pile),
    }
}

pub fn with_resisting(ctx: &Context, sliced: &Sliced, slices: &[Slice], f: f64) -> Vec<Slice> {
    let mut out = slices.to_vec();
    for bf in sliced.base_forces.iter().filter(|b| b.resisting) {
        if let Some(s) = slice_containing(&out, bf.at.0, sliced.exit.0) {
            let (fx, fz) = match &bf.row {
                Some(row) if row.mobilized => (-row.direction * resisting_force(ctx, bf, f).0, 0.0),
                _ => (bf.fx, bf.fz),
            };
            out[s].forces.push(PointForce {
                fx: fx / f,
                fz: fz / f,
                x: bf.at.0,
                z: bf.at.1,
            });
        }
    }
    out
}

pub fn inside_mass(section: &Section, sliced: &Sliced, p: P2) -> bool {
    if !(p.0 > sliced.entry.0 && p.0 < sliced.exit.0) {
        return false;
    }
    match (sliced.surface.z(p.0), section.ground_z(p.0)) {
        (Some(zs), Some(zg)) => p.1 > zs && p.1 < zg,
        _ => false,
    }
}

fn slice_containing(slices: &[Slice], x: f64, x_exit: f64) -> Option<usize> {
    if x == x_exit {
        return slices.len().checked_sub(1);
    }
    slices.iter().position(|s| x >= s.x_left && x < s.x_right)
}

fn polyline_axis(e: P2, x: P2, slices: &[Slice]) -> P2 {
    let (cx, cz) = (x.0 - e.0, x.1 - e.1);
    let c = (cx * cx + cz * cz).sqrt();
    let m = (0.5 * (e.0 + x.0), 0.5 * (e.1 + x.1));

    let mut n = (-cz / c, cx / c);
    if n.1 < 0.0 {
        n = (-n.0, -n.1);
    }
    let mut deepest = None;
    let mut sag = 0.0;
    for s in slices {
        let p = (s.x_right, s.z_base_right);
        let d = -((p.0 - m.0) * n.0 + (p.1 - m.1) * n.1);
        if d > sag {
            sag = d;
            deepest = Some(p);
        }
    }
    let fallback = (m.0 + c * n.0, m.1 + c * n.1);
    let Some(d) = deepest else {
        return fallback;
    };
    if sag <= 0.01 * c {
        return fallback;
    }

    let (ax, az) = (e.0 - d.0, e.1 - d.1);
    let (bx, bz) = (x.0 - d.0, x.1 - d.1);
    let den = 2.0 * (ax * bz - az * bx);
    if den == 0.0 {
        return fallback;
    }
    let a2 = ax * ax + az * az;
    let b2 = bx * bx + bz * bz;
    let ox = d.0 + (bz * a2 - az * b2) / den;
    let oz = d.1 + (ax * b2 - bx * a2) / den;
    if (ox - m.0) * n.0 + (oz - m.1) * n.1 <= 0.0 {
        return fallback;
    }
    (ox, oz)
}

fn add_water(ctx: &Context, sl: &mut Sliced) {
    let Some(k) = ctx.cond.phreatic else {
        return;
    };
    let line = &ctx.cond.lines[k];
    let gw = ctx.cond.gamma_w;
    let section = ctx.section;
    let n = sl.slices.len();
    for i in 0..n {
        let s = &sl.slices[i];
        let (xl, xr) = (s.x_left, s.x_right);
        let (gl, gr) = (s.z_top_left, s.z_top_right);
        let hl = geom::head_at(line, xl).unwrap_or(f64::NEG_INFINITY);
        let hr = geom::head_at(line, xr).unwrap_or(f64::NEG_INFINITY);
        let (pl, pr) = (gw * (hl - gl).max(0.0), gw * (hr - gr).max(0.0));
        let mut new = Vec::new();
        let mut top = 0.0;
        if pl + pr > 0.0 {
            let m = 0.5 * (pl + pr);
            let t = (pl + 2.0 * pr) / (3.0 * (pl + pr));
            new.push(PointForce {
                fx: m * (gr - gl),
                fz: -m * (xr - xl),
                x: xl + t * (xr - xl),
                z: gl + t * (gr - gl),
            });
            top += m * (xr - xl);
        }

        for (x, z_base, g_mass, right_edge) in [
            (xl, s.z_base_left, gl, false),
            (xr, s.z_base_right, gr, true),
        ] {
            let g_other = section
                .ground_z_side(x, right_edge)
                .unwrap_or(f64::NEG_INFINITY);
            let bot = z_base.max(g_other);
            let h = geom::head_at(line, x).unwrap_or(f64::NEG_INFINITY);
            if g_mass > bot && h > bot {
                let z2 = h.min(g_mass);
                let (d1, d2) = (h - bot, h - z2);
                let force = 0.5 * gw * (d1 * d1 - d2 * d2);
                if force > 0.0 {
                    let mom =
                        gw * (0.5 * h * (z2 * z2 - bot * bot) - (z2.powi(3) - bot.powi(3)) / 3.0);
                    let zc = mom / force;
                    let sign = if right_edge { -1.0 } else { 1.0 };
                    new.push(PointForce {
                        fx: sign * force,
                        fz: 0.0,
                        x,
                        z: zc,
                    });
                }
            }
        }
        let s = &mut sl.slices[i];
        s.forces.extend(new);
        s.top_load += top;
    }
}

fn load_pieces(load: &Load, sl: &Sliced) -> Vec<(usize, PointForce)> {
    let mut out = Vec::new();
    match *load {
        Load::Strip { x1, x2, q1, q2, .. } => {
            let q = |x: f64| q1 + (q2 - q1) * (x - x1) / (x2 - x1);
            for (i, s) in sl.slices.iter().enumerate() {
                let a = s.x_left.max(x1);
                let b = s.x_right.min(x2);
                if b <= a {
                    continue;
                }
                let (qa, qb) = (q(a), q(b));
                let f = 0.5 * (qa + qb) * (b - a);
                if f == 0.0 {
                    continue;
                }

                let xc = a + (b - a) * (qa + 2.0 * qb) / (3.0 * (qa + qb));
                let xc = if xc.is_finite() { xc } else { 0.5 * (a + b) };
                let t = (xc - s.x_left) / s.width();
                out.push((
                    i,
                    PointForce {
                        fx: 0.0,
                        fz: -f,
                        x: xc,
                        z: s.z_top_left + t * (s.z_top_right - s.z_top_left),
                    },
                ));
            }
        }
        Load::Line { x, fx, fz, .. } => {
            if let Some(i) = slice_containing(&sl.slices, x, sl.exit.0) {
                let s = &sl.slices[i];
                let t = (x - s.x_left) / s.width();
                out.push((
                    i,
                    PointForce {
                        fx,
                        fz: -fz,
                        x,
                        z: s.z_top_left + t * (s.z_top_right - s.z_top_left),
                    },
                ));
            }
        }
    }
    out
}

pub fn motion_moment(f: &PointForce, axis: P2, direction: f64) -> f64 {
    direction * ((f.x - axis.0) * f.fz - (f.z - axis.1) * f.fx)
}

fn add_loads(ctx: &Context, sl: &mut Sliced) {
    for load in &ctx.loads {
        let pieces = load_pieces(load, sl);
        if pieces.is_empty() {
            continue;
        }
        let m: f64 = pieces
            .iter()
            .map(|(_, f)| motion_moment(f, sl.axis, sl.direction))
            .sum();
        let nature = match load {
            Load::Strip { nature, .. } | Load::Line { nature, .. } => *nature,
        };
        let favourable = m < 0.0;
        let factor = match (nature, favourable) {
            (LoadNature::Permanent, false) => ctx.factors.gamma_g,
            (LoadNature::Permanent, true) => 1.0,
            (LoadNature::Variable, false) => ctx.factors.gamma_q,
            (LoadNature::Variable, true) => 0.0,
        };
        if factor == 0.0 {
            continue;
        }
        for (i, f) in pieces {
            let s = &mut sl.slices[i];
            s.forces.push(PointForce {
                fx: f.fx * factor,
                fz: f.fz * factor,
                ..f
            });
            s.top_load += -f.fz * factor;
        }
    }
}

pub fn into_slope(section: &Section) -> f64 {
    match (section.ground.first(), section.ground.last()) {
        (Some(a), Some(b)) if b.1 < a.1 => -1.0,
        _ => 1.0,
    }
}

pub fn reinforcement_segments(
    section: &Section,
    reinforcements: &[Reinforcement],
    inactive: &[u32],
) -> Vec<(u32, P2, P2)> {
    let side = into_slope(section);
    let mut out = Vec::new();
    for r in reinforcements {
        if inactive.contains(&r.id()) {
            continue;
        }
        let (a, b) = match *r {
            Reinforcement::Nail {
                head,
                angle,
                length,
                ..
            } => (head, bar_point(head, angle, side, length)),
            Reinforcement::Anchor {
                head,
                angle,
                free_length,
                bond_length,
                ..
            } => (
                head,
                bar_point(head, angle, side, free_length + bond_length),
            ),
            Reinforcement::Geosynthetic { z, x1, x2, .. } => ((x1, z), (x2, z)),
            Reinforcement::Pile {
                x, z_top, z_bottom, ..
            } => ((x, z_top), (x, z_bottom)),
        };
        out.push((r.id(), a, b));
    }
    out
}

pub fn bar_point(head: P2, angle: f64, side: f64, t: f64) -> P2 {
    (head.0 + side * t * angle.cos(), head.1 - t * angle.sin())
}
