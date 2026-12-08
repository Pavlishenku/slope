use slope::{ColumnResult, CylinderEnds, Method3dResult, Model, Search3d, Surface3d};

use super::display::{Align, DisplayList, Prim, Role};
use super::format::{format_number, format_round, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::palette::{Rgb, BG_BOTTOM, BG_TOP, BLUE, MUTED, ORANGE, STEEL, TEXT, TEXT_SOFT, YELLOW};
use super::project::Setting3d;
use super::raster::{text_width, Pattern};
use super::view::{ground_surface, method_name, Trace};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub azimuth: f64,

    pub elevation: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            azimuth: -35.0,
            elevation: 25.0,
        }
    }
}

pub const ELEVATION: (f64, f64) = (0.0, 89.0);

impl Camera {
    pub fn dragged(self, dx: f64, dy: f64) -> Camera {
        let mut a = self.azimuth - 0.5 * dx;
        a = (a + 180.0).rem_euclid(360.0) - 180.0;
        if a == -180.0 {
            a = 180.0;
        }
        Camera {
            azimuth: a,
            elevation: (self.elevation + 0.5 * dy).clamp(ELEVATION.0, ELEVATION.1),
        }
    }

    pub fn project(&self, (x, y, z): (f64, f64, f64)) -> (f64, f64, f64) {
        let (sa, ca) = self.azimuth.to_radians().sin_cos();
        let (se, ce) = self.elevation.to_radians().sin_cos();
        let x1 = x * ca + y * sa;
        let y1 = -x * sa + y * ca;
        (x1, y1 * se + z * ce, y1 * ce - z * se)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Colouring {
    #[default]
    Normal,

    Shear,
}

impl Colouring {
    pub const ALL: [Colouring; 2] = [Colouring::Normal, Colouring::Shear];

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                Colouring::Normal => Key::View3dNormal,
                Colouring::Shear => Key::View3dShear,
            },
        )
    }

    pub fn value(self, c: &ColumnResult) -> f64 {
        let f = match self {
            Colouring::Normal => c.normal,
            Colouring::Shear => c.shear,
        };
        if c.base_area > 0.0 {
            f / c.base_area
        } else {
            0.0
        }
    }
}

pub const RAMP_STEPS: usize = 8;

pub fn ramp(v: f64, lo: f64, hi: f64) -> Rgb {
    let t = if hi > lo {
        ((v - lo) / (hi - lo)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let k = (t * (RAMP_STEPS - 1) as f64).round() / (RAMP_STEPS - 1) as f64;
    Rgb::hex(0x23395b).mix(ORANGE, k)
}

pub fn value_range(cols: &[ColumnResult], c: Colouring) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for col in cols {
        let v = c.value(col);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    if lo.is_finite() {
        (lo, hi)
    } else {
        (0.0, 0.0)
    }
}

pub fn base_corners(c: &ColumnResult) -> [(f64, f64, f64); 4] {
    let (p, q) = (c.alpha_x.tan(), c.alpha_y.tan());
    let (hx, hy) = (0.5 * c.dx, 0.5 * c.dy);
    [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)]
        .map(|(a, b)| (c.x + a, c.y + b, c.z_base + p * a + q * b))
}

pub fn setting_surface(t: &Setting3d) -> Surface3d {
    match &t.calculation.search {
        Search3d::Surface { surface } => *surface,
        Search3d::EllipsoidGrid {
            x, z, r, ratio, yc, ..
        } => {
            let rr = 0.5 * (r.0 + r.1);
            Surface3d::Ellipsoid {
                xc: 0.5 * (x.0 + x.1),
                yc: *yc,
                zc: 0.5 * (z.0 + z.1),
                ax: rr,
                ay: 0.5 * (ratio.0 + ratio.1) * rr,
                az: rr,
            }
        }
    }
}

fn half_length(s: &Surface3d) -> f64 {
    match *s {
        Surface3d::Ellipsoid { ay, .. } => ay,
        Surface3d::Cylinder { y1, y2, ends, .. } => {
            0.5 * (y2 - y1)
                + match ends {
                    CylinderEnds::Ellipsoidal { length } => length,
                    CylinderEnds::Planar { .. } => 0.0,
                }
        }
    }
}

pub fn y_span(t: &Setting3d, critical: Option<&slope::Surface3dResult>) -> (f64, f64) {
    if let (Some(a), Some(b)) = (t.extent.y_min, t.extent.y_max) {
        return (a, b);
    }
    let (a, b) = match critical {
        Some(c) => c.y_range,
        None => {
            let s = setting_surface(t);
            let h = half_length(&s);
            (s.y_mid() - h, s.y_mid() + h)
        }
    };
    let w = 0.5 * (b - a).max(1.0);
    (
        t.extent.y_min.unwrap_or(a - w).max(a - w),
        t.extent.y_max.unwrap_or(b + w).min(b + w),
    )
}

pub fn trace(s: &Surface3d, y: f64, n: usize) -> Vec<(f64, f64)> {
    let (xc, _) = s.axis();
    let a = match *s {
        Surface3d::Ellipsoid { ax, .. } => ax,
        Surface3d::Cylinder { r, .. } => r,
    };
    let n = n.max(2);
    (0..=n)
        .filter_map(|i| {
            let x = xc - a + 2.0 * a * i as f64 / n as f64;
            s.z(x, y).map(|z| (x, z))
        })
        .collect()
}

pub fn section_trace(t: &Setting3d, result: Option<&Method3dResult>, lang: Lang) -> Trace {
    let s = result
        .and_then(|r| r.critical.as_ref())
        .map_or_else(|| setting_surface(t), |c| c.surface);
    let y = s.y_mid();
    Trace {
        pts: trace(&s, y, 64),
        colour: ORANGE,
        dash: Some((3, 2)),
        label: trf(lang, Key::View3dSection, &[&format_number(y, lang)]),
    }
}

fn meridian(s: &Surface3d, n: usize) -> Vec<(f64, f64, f64)> {
    let (xc, _) = s.axis();
    let (ym, h) = (s.y_mid(), half_length(s));
    (0..=n)
        .filter_map(|i| {
            let y = ym - h + 2.0 * h * i as f64 / n as f64;
            s.z(xc, y).map(|z| (xc, y, z))
        })
        .collect()
}

fn rim(s: &Surface3d, n: usize) -> Vec<(f64, f64, f64)> {
    let (xc, zc) = s.axis();
    let mut out = Vec::new();
    match *s {
        Surface3d::Ellipsoid { yc, ax, ay, .. } => {
            for i in 0..=n {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                out.push((xc + ax * t.cos(), yc + ay * t.sin(), zc));
            }
        }
        Surface3d::Cylinder {
            r, y1, y2, ends, ..
        } => {
            let l = match ends {
                CylinderEnds::Ellipsoidal { length } => length,
                CylinderEnds::Planar { .. } => 0.0,
            };
            let half = n / 2;

            for i in 0..=half {
                let t = std::f64::consts::PI * i as f64 / half as f64;
                out.push((xc + r * t.cos(), y2 + l * t.sin(), zc));
            }
            for i in 0..=half {
                let t = std::f64::consts::PI * (1.0 + i as f64 / half as f64);
                out.push((xc + r * t.cos(), y1 + l * t.sin(), zc));
            }
            out.push(out[0]);
        }
    }
    out
}

pub fn footprint(cols: &[ColumnResult]) -> Vec<(f64, f64, f64)> {
    let mut strips: Vec<(f64, f64, f64, f64)> = Vec::new();
    for c in cols {
        let (lo, hi) = (c.y - 0.5 * c.dy, c.y + 0.5 * c.dy);
        match strips.iter_mut().find(|s| s.0 == c.x) {
            Some(s) => {
                s.1 = s.1.min(lo);
                s.2 = s.2.max(hi);
            }
            None => strips.push((c.x, lo, hi, c.z_top)),
        }
    }
    strips.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64, f64)> = strips.iter().map(|s| (s.0, s.1, s.3)).collect();
    out.extend(strips.iter().rev().map(|s| (s.0, s.2, s.3)));
    if let Some(f) = out.first().copied() {
        out.push(f);
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub pts: Vec<(f64, f64)>,
    pub depth: f64,
    pub colour: Rgb,
}

pub fn sorted_faces(cols: &[ColumnResult], cam: &Camera, colouring: Colouring) -> Vec<Face> {
    let (lo, hi) = value_range(cols, colouring);
    let mut faces: Vec<Face> = cols
        .iter()
        .map(|c| {
            let pr: Vec<(f64, f64, f64)> =
                base_corners(c).iter().map(|p| cam.project(*p)).collect();
            Face {
                pts: pr.iter().map(|p| (p.0, p.1)).collect(),
                depth: pr.iter().map(|p| p.2).sum::<f64>() / 4.0,
                colour: ramp(colouring.value(c), lo, hi),
            }
        })
        .collect();
    faces.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    faces
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub scale: f64,
    pub u0: f64,
    pub v1: f64,
    pub left: f64,
    pub top: f64,
}

impl Fit {
    pub fn new(pts: &[(f64, f64)], (left, top, right, bottom): (f64, f64, f64, f64)) -> Fit {
        let (mut u0, mut u1, mut v0, mut v1) = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for (u, v) in pts.iter().filter(|p| p.0.is_finite() && p.1.is_finite()) {
            u0 = u0.min(*u);
            u1 = u1.max(*u);
            v0 = v0.min(*v);
            v1 = v1.max(*v);
        }
        if !u0.is_finite() {
            (u0, u1, v0, v1) = (0.0, 1.0, 0.0, 1.0);
        }
        let (du, dv) = ((u1 - u0).max(1e-9), (v1 - v0).max(1e-9));
        let (bw, bh) = ((right - left).max(1.0), (bottom - top).max(1.0));
        let scale = (bw / du).min(bh / dv);
        Fit {
            scale,
            u0,
            v1,
            left: left + 0.5 * (bw - du * scale),
            top: top + 0.5 * (bh - dv * scale),
        }
    }

    pub fn art(&self, (u, v): (f64, f64)) -> (f64, f64) {
        (
            self.left + (u - self.u0) * self.scale,
            self.top + (self.v1 - v) * self.scale,
        )
    }
}

fn background(l: &mut DisplayList) {
    l.push(
        Role::Background,
        Prim::Background {
            top: BG_TOP,
            bottom: BG_BOTTOM,
            band: 4,
        },
    );
}

fn poly(
    l: &mut DisplayList,
    role: Role,
    pts: Vec<(f64, f64)>,
    colour: Rgb,
    dash: Option<(i32, i32)>,
) {
    if pts.len() >= 2 {
        l.push(
            role,
            Prim::Polyline {
                pts,
                colour,
                width: 1,
                dash,
            },
        );
    }
}

pub type Polyline3 = Vec<(f64, f64, f64)>;

pub fn wireframe(model: &Model, (y0, y1): (f64, f64)) -> (Vec<Polyline3>, Vec<Polyline3>) {
    let g = ground_surface(model);
    let mut ground = Vec::new();
    let mut outlines = Vec::new();
    for y in [y0, y1] {
        ground.push(g.iter().map(|p| (p.0, y, p.1)).collect());
        for r in &model.regions {
            if let Some(mut pts) = model.region_polygon(r) {
                if let Some(f) = pts.first().copied() {
                    pts.push(f);
                }
                outlines.push(pts.iter().map(|p| (p.0, y, p.1)).collect());
            }
        }
    }
    for p in &g {
        ground.push(vec![(p.0, y0, p.1), (p.0, y1, p.1)]);
    }
    (ground, outlines)
}

fn legend(l: &mut DisplayList, (lo, hi): (f64, f64), colouring: Colouring, lang: Lang) {
    let h = l.height;
    let x0 = 6;
    let y = h - 12;
    let name = trf(lang, Key::View3dLegend, &[colouring.label(lang)]);
    l.text(
        Role::Legend,
        (x0, y - 4),
        &name,
        TEXT_SOFT,
        None,
        1,
        Align::Left,
    );
    let mut x = x0;
    let lo_t = format_number(Unit::Pressure.to_display(lo), lang);
    l.text(Role::Legend, (x, y + 8), &lo_t, MUTED, None, 1, Align::Left);
    x += text_width(&lo_t, 1) + 3;
    for k in 0..RAMP_STEPS {
        let v = lo + (hi - lo) * k as f64 / (RAMP_STEPS - 1) as f64;
        l.push(
            Role::Legend,
            Prim::Rect {
                x,
                y: y + 2,
                w: 6,
                h: 6,
                colour: ramp(v, lo, hi),
                pattern: Pattern::Solid,
            },
        );
        x += 6;
    }
    let hi_t = format!("{} kPa", format_number(Unit::Pressure.to_display(hi), lang));
    l.text(
        Role::Legend,
        (x + 3, y + 8),
        &hi_t,
        MUTED,
        None,
        1,
        Align::Left,
    );
}

fn triad(l: &mut DisplayList, cam: &Camera) {
    let (w, h) = (l.width, l.height);
    let o = ((w - 26) as f64 + 0.5, (h - 22) as f64 + 0.5);
    for (axis, name) in [
        ((1.0, 0.0, 0.0), "x"),
        ((0.0, 1.0, 0.0), "y"),
        ((0.0, 0.0, 1.0), "z"),
    ] {
        let (u, v, _) = cam.project(axis);
        let tip = (o.0 + 12.0 * u, o.1 - 12.0 * v);
        l.push(
            Role::Triad,
            Prim::Arrow {
                tail: o,
                tip,
                colour: STEEL,
            },
        );
        let (tx, ty) = (o.0 + 17.0 * u, o.1 - 17.0 * v);
        l.text(
            Role::Triad,
            (tx.round() as i32 - 2, ty.round() as i32 + 3),
            name,
            TEXT_SOFT,
            None,
            1,
            Align::Left,
        );
    }
}

pub fn title(result: Option<&Method3dResult>, t: &Setting3d, lang: Lang) -> String {
    match result {
        Some(r) => match r.fs {
            Some(fs) => trf(
                lang,
                Key::View3dTitle,
                &[method_name(r.method, lang), &format_number(fs, lang)],
            ),
            None => trf(lang, Key::View3dTitleNoFs, &[method_name(r.method, lang)]),
        },
        None => trf(
            lang,
            Key::View3dTitleSetting,
            &[super::three_d_form::SearchKind::of(&t.calculation.search).label(lang)],
        ),
    }
}

pub fn axonometric_list(
    (w, h): (i32, i32),
    model: &Model,
    t: &Setting3d,
    result: Option<&Method3dResult>,
    cam: &Camera,
    colouring: Colouring,
    lang: Lang,
) -> DisplayList {
    let mut l = DisplayList::new(w, h);
    let (w, h) = (l.width, l.height);
    background(&mut l);
    let critical = result.and_then(|r| r.critical.as_ref());
    let span = y_span(t, critical);
    let (ground, outlines) = wireframe(model, span);
    let faces = critical.map_or_else(Vec::new, |c| sorted_faces(&c.columns, cam, colouring));
    let surf = critical.map_or_else(|| setting_surface(t), |c| c.surface);

    type Curve = (Polyline3, Rgb, Option<(i32, i32)>);
    let mut curves: Vec<Curve> = Vec::new();
    let mid = surf.y_mid();
    let tr_mid: Vec<(f64, f64, f64)> = trace(&surf, mid, 48)
        .into_iter()
        .map(|(x, z)| (x, mid, z))
        .collect();
    match critical {
        Some(c) => {
            curves.push((tr_mid, YELLOW, None));
            curves.push((footprint(&c.columns), YELLOW, None));
        }
        None => {
            curves.push((rim(&surf, 64), ORANGE, Some((3, 2))));
            curves.push((tr_mid, ORANGE, None));
            curves.push((meridian(&surf, 48), ORANGE, None));
        }
    }

    let mut all: Vec<(f64, f64)> = Vec::new();
    for c in ground
        .iter()
        .chain(&outlines)
        .chain(curves.iter().map(|c| &c.0))
    {
        all.extend(c.iter().map(|p| {
            let q = cam.project(*p);
            (q.0, q.1)
        }));
    }
    for f in &faces {
        all.extend(f.pts.iter().copied());
    }
    let fit = Fit::new(&all, (8.0, 16.0, (w - 8) as f64, (h - 30) as f64));
    let art = |p: (f64, f64, f64)| {
        let q = cam.project(p);
        fit.art((q.0, q.1))
    };
    for f in &faces {
        l.push(
            Role::Region,
            Prim::Polygon {
                pts: f.pts.iter().map(|p| fit.art(*p)).collect(),
                colour: f.colour,
                pattern: Pattern::Solid,
            },
        );
    }
    for o in &outlines {
        poly(
            &mut l,
            Role::RegionOutline,
            o.iter().map(|p| art(*p)).collect(),
            MUTED,
            Some((2, 2)),
        );
    }
    for g in &ground {
        poly(
            &mut l,
            Role::Ground,
            g.iter().map(|p| art(*p)).collect(),
            TEXT_SOFT,
            None,
        );
    }
    for (c, col, dash) in &curves {
        poly(
            &mut l,
            Role::Critical,
            c.iter().map(|p| art(*p)).collect(),
            *col,
            *dash,
        );
    }
    l.text(
        Role::Title,
        (6, 10),
        &title(result, t, lang),
        TEXT,
        None,
        1,
        Align::Left,
    );
    if let Some(c) = critical {
        legend(&mut l, value_range(&c.columns, colouring), colouring, lang);
    }
    triad(&mut l, cam);
    l
}

pub fn plan_list(
    (w, h): (i32, i32),
    model: &Model,
    t: &Setting3d,
    result: Option<&Method3dResult>,
    colouring: Colouring,
    lang: Lang,
) -> DisplayList {
    let mut l = DisplayList::new(w, h);
    let (w, h) = (l.width, l.height);
    background(&mut l);
    let critical = result.and_then(|r| r.critical.as_ref());
    let (y0, y1) = y_span(t, critical);
    let g = ground_surface(model);
    let (x0, x1) = match (g.first(), g.last()) {
        (Some(a), Some(b)) => (a.0, b.0),
        _ => (0.0, 1.0),
    };
    let fit = Fit::new(
        &[(x0, y0), (x1, y1)],
        (24.0, 16.0, (w - 8) as f64, (h - 14) as f64),
    );
    let at = |x: f64, y: f64| fit.art((x, y));

    let frame = vec![at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1), at(x0, y0)];
    poly(&mut l, Role::Axis, frame, MUTED, None);
    for p in &g {
        poly(
            &mut l,
            Role::Ground,
            vec![at(p.0, y0), at(p.0, y1)],
            STEEL,
            Some((1, 2)),
        );
    }
    if let Some(c) = critical {
        let (lo, hi) = value_range(&c.columns, colouring);
        for col in &c.columns {
            let (a, b) = (
                at(col.x - 0.5 * col.dx, col.y + 0.5 * col.dy),
                at(col.x + 0.5 * col.dx, col.y - 0.5 * col.dy),
            );
            l.push(
                Role::Region,
                Prim::Polygon {
                    pts: vec![a, (b.0, a.1), b, (a.0, b.1)],
                    colour: ramp(colouring.value(col), lo, hi),
                    pattern: Pattern::Solid,
                },
            );
        }
        let fp: Vec<(f64, f64)> = footprint(&c.columns).iter().map(|p| at(p.0, p.1)).collect();
        poly(&mut l, Role::Critical, fp, YELLOW, None);
    } else {
        let s = setting_surface(t);
        let r: Vec<(f64, f64)> = rim(&s, 64).iter().map(|p| at(p.0, p.1)).collect();
        poly(&mut l, Role::Critical, r, ORANGE, Some((3, 2)));
    }
    for (plane, v) in [(t.extent.y_min, y0), (t.extent.y_max, y1)] {
        if plane.is_some() {
            poly(
                &mut l,
                Role::Reinforcement,
                vec![at(x0, v), at(x1, v)],
                BLUE,
                None,
            );
        }
    }
    let lab = |l: &mut DisplayList, (x, y): (f64, f64), s: &str, a: Align| {
        let tw = text_width(s, 1);
        let xx = match a {
            Align::Right => x.round() as i32 - tw,
            _ => x.round() as i32,
        };
        l.text(Role::Axis, (xx, y.round() as i32), s, MUTED, None, 1, a);
    };
    let (ax0, ay0) = at(x0, y0);
    let (ax1, ay1) = at(x1, y1);
    lab(
        &mut l,
        (ax0, ay0 + 9.0),
        &format_round(x0, lang),
        Align::Left,
    );
    lab(
        &mut l,
        (ax1, ay0 + 9.0),
        &format_round(x1, lang),
        Align::Right,
    );
    lab(
        &mut l,
        (ax0 - 2.0, ay0),
        &format_round(y0, lang),
        Align::Right,
    );
    lab(
        &mut l,
        (ax0 - 2.0, ay1 + 6.0),
        &format_round(y1, lang),
        Align::Right,
    );
    l.text(
        Role::Title,
        (6, 10),
        tr(lang, Key::View3dPlan),
        TEXT,
        None,
        1,
        Align::Left,
    );
    let _ = ax1;
    l
}
