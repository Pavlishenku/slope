use super::palette::{Rgb, BG_TOP, BLUE};
use super::raster::{line_pixels, pixel_of, text_width, Canvas, Pattern};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Background,
    FsMap,
    Region,
    RegionOutline,
    Pond,
    WaterLine,
    WaterMarker,
    Ground,
    Trial,
    Reinforcement,
    Point,
    Grid,
    Slice,

    CriticalCentre,
    Critical,

    Crack,
    SlideArrow,
    Load,
    LoadLabel,
    FsLabel,
    Legend,
    ScaleBar,
    Triad,
    Title,
    Welcome,

    Edit,

    Ghost,

    HistogramBar,

    Axis,

    Threshold,

    Curve,

    PoreGrid,

    Trace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Centre,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Marker {
    Square { half: i32 },

    Cross { half: i32 },

    Dot,

    Tick { half: i32 },

    WaterTable,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Prim {
    Background {
        top: Rgb,
        bottom: Rgb,
        band: i32,
    },

    Rect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        colour: Rgb,
        pattern: Pattern,
    },

    Polygon {
        pts: Vec<(f64, f64)>,
        colour: Rgb,
        pattern: Pattern,
    },

    Polyline {
        pts: Vec<(f64, f64)>,
        colour: Rgb,
        width: u8,
        dash: Option<(i32, i32)>,
    },

    Arrow {
        tail: (f64, f64),
        tip: (f64, f64),
        colour: Rgb,
    },
    Marker {
        at: (f64, f64),
        marker: Marker,
        colour: Rgb,
    },

    Text {
        x: i32,
        baseline: i32,
        width: i32,
        text: String,
        colour: Rgb,
        outline: Option<Rgb>,
        scale: i32,
        align: Align,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub role: Role,
    pub prim: Prim,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextBlock {
    pub items: Vec<usize>,
    pub x: i32,
    pub width: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
    pub width: i32,
    pub height: i32,
    pub items: Vec<Item>,
    pub blocks: Vec<TextBlock>,
}

pub fn coverage(p: Pattern) -> f64 {
    match p {
        Pattern::Solid => 1.0,
        Pattern::Hatch | Pattern::Checker => 0.5,
        Pattern::Dots => 0.125,
    }
}

impl DisplayList {
    pub fn new(w: i32, h: i32) -> DisplayList {
        DisplayList {
            width: w.max(1),
            height: h.max(1),
            items: Vec::new(),
            blocks: Vec::new(),
        }
    }

    pub fn push(&mut self, role: Role, prim: Prim) {
        self.items.push(Item { role, prim });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        role: Role,
        (x, baseline): (i32, i32),
        text: &str,
        colour: Rgb,
        outline: Option<Rgb>,
        scale: i32,
        align: Align,
    ) {
        self.push(
            role,
            Prim::Text {
                x,
                baseline,
                width: text_width(text, scale.max(1)),
                text: text.to_string(),
                colour,
                outline,
                scale,
                align,
            },
        );
    }

    pub fn pixel_line(&mut self, role: Role, a: (i32, i32), b: (i32, i32), colour: Rgb) {
        self.push(
            role,
            Prim::Polyline {
                pts: vec![centre(a), centre(b)],
                colour,
                width: 1,
                dash: None,
            },
        );
    }

    pub fn of(&self, role: Role) -> impl Iterator<Item = &Prim> {
        self.items
            .iter()
            .filter(move |i| i.role == role)
            .map(|i| &i.prim)
    }

    pub fn count(&self, role: Role) -> usize {
        self.of(role).count()
    }

    pub fn paint(&self, c: &mut Canvas) {
        for item in &self.items {
            paint_prim(c, &item.prim);
        }
    }

    pub fn render(&self) -> Canvas {
        let mut c = Canvas::new(self.width, self.height, BG_TOP);
        self.paint(&mut c);
        c
    }
}

pub fn centre((x, y): (i32, i32)) -> (f64, f64) {
    (x as f64 + 0.5, y as f64 + 0.5)
}

fn pixels(pts: &[(f64, f64)], dy: i32) -> Vec<(i32, i32)> {
    pts.iter()
        .map(|p| {
            let q = pixel_of(p.0, p.1);
            (q.0, q.1 + dy)
        })
        .collect()
}

pub fn arrow_pixels(tail: (f64, f64), tip: (f64, f64)) -> Vec<(i32, i32)> {
    let (t0, t1) = (pixel_of(tail.0, tail.1), pixel_of(tip.0, tip.1));
    let mut out = line_pixels(t0.0, t0.1, t1.0, t1.1);
    let (dx, dy) = (tip.0 - tail.0, tip.1 - tail.1);
    let l = (dx * dx + dy * dy).sqrt();
    if l <= 0.0 {
        return out;
    }
    let (ux, uy) = (dx / l, dy / l);
    for (bx, by) in arrow_barbs(ux, uy) {
        let end = (tip.0 + 3.0 * bx, tip.1 + 3.0 * by);
        let e = pixel_of(end.0, end.1);
        out.extend(line_pixels(t1.0, t1.1, e.0, e.1));
    }
    out
}

pub fn arrow_barbs(ux: f64, uy: f64) -> [(f64, f64); 2] {
    let c = std::f64::consts::FRAC_1_SQRT_2;
    [-1.0, 1.0].map(|sgn| (-ux * c - sgn * uy * c, -uy * c + sgn * ux * c))
}

fn water_marker(c: &mut Canvas, (x, y): (i32, i32)) {
    for (row, half) in [(3, 2), (2, 1), (1, 0)] {
        c.fill_rect(x - half, y - row, 2 * half + 1, 1, BLUE);
    }
    for (dx, dy) in [
        (-3, -3),
        (3, -3),
        (-2, -2),
        (2, -2),
        (-1, -1),
        (1, -1),
        (0, 0),
    ] {
        if c.pixel(x + dx, y + dy) != Some(BLUE) {
            c.set(x + dx, y + dy, BG_TOP);
        }
    }
    c.set(x, y, BLUE);
}

fn paint_prim(c: &mut Canvas, p: &Prim) {
    match p {
        Prim::Background { top, bottom, band } => c.gradient(*top, *bottom, *band),
        Prim::Rect {
            x,
            y,
            w,
            h,
            colour,
            pattern,
        } => {
            if *pattern == Pattern::Solid {
                c.fill_rect(*x, *y, *w, *h, *colour);
            } else {
                let (x0, y0, x1, y1) = (*x as f64, *y as f64, (x + w) as f64, (y + h) as f64);
                c.fill_polygon(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], *colour, *pattern);
            }
        }
        Prim::Polygon {
            pts,
            colour,
            pattern,
        } => c.fill_polygon(pts, *colour, *pattern),
        Prim::Polyline {
            pts,
            colour,
            width,
            dash,
        } => {
            let rows: &[i32] = if *width >= 3 { &[-1, 0, 1] } else { &[0] };
            for dy in rows {
                let px = pixels(pts, *dy);
                match dash {
                    None => c.polyline(&px, *colour),
                    Some(d) => c.dashed_polyline(&px, *colour, *d),
                }
            }
        }
        Prim::Arrow { tail, tip, colour } => {
            for (x, y) in arrow_pixels(*tail, *tip) {
                c.set(x, y, *colour);
            }
        }
        Prim::Marker { at, marker, colour } => {
            let (x, y) = pixel_of(at.0, at.1);
            match *marker {
                Marker::Square { half } => {
                    c.fill_rect(x - half, y - half, 2 * half + 1, 2 * half + 1, *colour)
                }
                Marker::Cross { half } => {
                    c.line(x - half, y, x + half, y, *colour);
                    c.line(x, y - half, x, y + half, *colour);
                }
                Marker::Dot => c.set(x, y, *colour),
                Marker::Tick { half } => c.fill_rect(x, y - half, 1, 2 * half + 1, *colour),
                Marker::WaterTable => water_marker(c, (x, y)),
            }
        }
        Prim::Text {
            x,
            baseline,
            text,
            colour,
            outline,
            scale,
            ..
        } => match outline {
            Some(o) => {
                c.text_outlined(*x, *baseline, text, *colour, *o, *scale);
            }
            None => {
                c.text(*x, *baseline, text, *colour, *scale);
            }
        },
    }
}

pub fn aligned_left(x: f64, width: f64, drawn: f64, align: Align) -> f64 {
    match align {
        Align::Left => x,
        Align::Centre => x + 0.5 * (width - drawn),
        Align::Right => x + width - drawn,
    }
}

pub fn trapezoids(poly: &[(f64, f64)]) -> Vec<[(f64, f64); 4]> {
    let n = poly.len();
    let mut out = Vec::new();
    if n < 3 || !poly.iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
        return out;
    }
    let edges: Vec<((f64, f64), (f64, f64))> = (0..n)
        .map(|i| (poly[i], poly[(i + 1) % n]))
        .filter(|(a, b)| a.1 != b.1)
        .collect();
    let mut ys: Vec<f64> = poly.iter().map(|p| p.1).collect();

    for i in 0..edges.len() {
        for j in i + 1..edges.len() {
            if let Some(y) = crossing_y(edges[i], edges[j]) {
                ys.push(y);
            }
        }
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    let x_at = |e: &((f64, f64), (f64, f64)), y: f64| {
        let ((x0, y0), (x1, y1)) = *e;
        x0 + (y - y0) * (x1 - x0) / (y1 - y0)
    };
    for w in ys.windows(2) {
        let (ya, yb) = (w[0], w[1]);
        if yb - ya <= 0.0 {
            continue;
        }
        let ym = 0.5 * (ya + yb);
        let mut spans: Vec<(f64, f64, f64)> = edges
            .iter()
            .filter(|e| {
                let (lo, hi) = (e.0 .1.min(e.1 .1), e.0 .1.max(e.1 .1));
                lo <= ya && hi >= yb
            })
            .map(|e| (x_at(e, ym), x_at(e, ya), x_at(e, yb)))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in spans.chunks_exact(2) {
            let (l, r) = (pair[0], pair[1]);
            out.push([(l.1, ya), (r.1, ya), (r.2, yb), (l.2, yb)]);
        }
    }
    out
}

fn crossing_y(s: ((f64, f64), (f64, f64)), t: ((f64, f64), (f64, f64))) -> Option<f64> {
    let (p, r) = (s.0, (s.1 .0 - s.0 .0, s.1 .1 - s.0 .1));
    let (q, u) = (t.0, (t.1 .0 - t.0 .0, t.1 .1 - t.0 .1));
    let den = r.0 * u.1 - r.1 * u.0;
    if den.abs() < 1e-15 {
        return None;
    }
    let qp = (q.0 - p.0, q.1 - p.1);
    let a = (qp.0 * u.1 - qp.1 * u.0) / den;
    let b = (qp.0 * r.1 - qp.1 * r.0) / den;
    (a > 0.0 && a < 1.0 && b > 0.0 && b < 1.0).then_some(p.1 + a * r.1)
}

pub fn trapezoids_area(t: &[[(f64, f64); 4]]) -> f64 {
    t.iter()
        .map(|q| 0.5 * ((q[1].0 - q[0].0) + (q[2].0 - q[3].0)) * (q[3].1 - q[0].1))
        .sum()
}
