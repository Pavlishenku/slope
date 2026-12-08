use super::display::{Align, DisplayList, Prim, Role};
use super::format::format_round;
use super::i18n::Lang;
use super::palette::{Rgb, BG_BOTTOM, BG_TOP, BORDER, MUTED, TEXT_SOFT};
use super::proba::ticks;
use super::raster::text_width;

#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub pts: Vec<(f64, f64)>,
    pub colour: Rgb,

    pub label: String,
    pub dash: Option<(i32, i32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlotSpec {
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    pub curves: Vec<Curve>,

    pub marks: Vec<(f64, Rgb, String)>,

    pub y_from_zero: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotFrame {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PlotFrame {
    pub fn x(&self, v: f64) -> f64 {
        self.left as f64 + (v - self.x0) / (self.x1 - self.x0) * (self.right - self.left) as f64
    }

    pub fn y(&self, v: f64) -> f64 {
        self.bottom as f64 - (v - self.y0) / (self.y1 - self.y0) * (self.bottom - self.top) as f64
    }
}

fn range(lo: f64, hi: f64, n: usize) -> (f64, f64) {
    let (lo, hi) = if hi > lo {
        (lo, hi)
    } else {
        (lo - 0.5, hi + 0.5)
    };
    let t = ticks(lo, hi, n);
    let step = match t.as_slice() {
        [a, b, ..] => b - a,
        _ => (hi - lo) / n.max(1) as f64,
    };
    let a = (lo / step).floor() * step;
    let b = (hi / step).ceil() * step;
    (a, if b > a { b } else { a + step })
}

pub fn line_plot(spec: &PlotSpec, (w, h): (i32, i32), lang: Lang) -> (DisplayList, PlotFrame) {
    let mut l = DisplayList::new(w, h);
    let (w, h) = (l.width, l.height);
    l.push(
        Role::Background,
        Prim::Background {
            top: BG_TOP,
            bottom: BG_BOTTOM,
            band: 4,
        },
    );
    let all = spec.curves.iter().flat_map(|c| c.pts.iter().copied());
    let (mut xa, mut xb, mut ya, mut yb) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for (x, y) in all.filter(|p| p.0.is_finite() && p.1.is_finite()) {
        xa = xa.min(x);
        xb = xb.max(x);
        ya = ya.min(y);
        yb = yb.max(y);
    }
    for (y, _, _) in &spec.marks {
        ya = ya.min(*y);
        yb = yb.max(*y);
    }
    if !xa.is_finite() {
        (xa, xb, ya, yb) = (0.0, 1.0, 0.0, 1.0);
    }
    if spec.y_from_zero {
        ya = ya.min(0.0);
        yb = yb.max(0.0);
    }
    let (y0, y1) = range(ya, yb, 4);
    let yt = ticks(y0, y1, 4);
    let label_w = yt
        .iter()
        .map(|t| text_width(&format_round(*t, lang), 1))
        .max()
        .unwrap_or(6);
    let (x0, x1) = (xa, if xb > xa { xb } else { xa + 1.0 });
    let f = PlotFrame {
        x0,
        x1,
        y0,
        y1,
        left: 6 + label_w + 4,
        top: 34,
        right: w - 12,
        bottom: h - 18,
    };
    let outline = Some(BG_TOP);
    let mut title = spec.title.clone();
    while text_width(&title, 1) > w - 12 && title.chars().count() > 4 {
        title.pop();
    }
    l.text(
        Role::Title,
        (6, 12),
        &title,
        TEXT_SOFT,
        outline,
        1,
        Align::Left,
    );
    l.text(
        Role::Legend,
        (6, 26),
        &spec.y_label,
        TEXT_SOFT,
        None,
        1,
        Align::Left,
    );

    for t in &yt {
        let y = f.y(*t).round() + 0.5;
        l.push(
            Role::Grid,
            Prim::Polyline {
                pts: vec![(f.left as f64, y), (f.right as f64, y)],
                colour: BORDER,
                width: 1,
                dash: Some((1, 2)),
            },
        );
        let s = format_round(*t, lang);
        l.text(
            Role::Legend,
            (f.left - 4 - text_width(&s, 1), y as i32 + 4),
            &s,
            MUTED,
            None,
            1,
            Align::Right,
        );
    }

    let axis_y = f.bottom as f64 + 0.5;
    let axis_x = f.left as f64 - 0.5;
    for pts in [
        vec![(axis_x, axis_y), (f.right as f64, axis_y)],
        vec![(axis_x, f.top as f64), (axis_x, axis_y)],
    ] {
        l.push(
            Role::Axis,
            Prim::Polyline {
                pts,
                colour: TEXT_SOFT,
                width: 1,
                dash: None,
            },
        );
    }
    let xt = ticks(x0, x1, ((f.right - f.left) / 44).max(2) as usize);
    for t in &xt {
        let x = f.x(*t).floor() + 0.5;
        l.push(
            Role::Axis,
            Prim::Polyline {
                pts: vec![(x, axis_y), (x, axis_y + 3.0)],
                colour: TEXT_SOFT,
                width: 1,
                dash: None,
            },
        );
        let s = format_round(*t, lang);
        l.text(
            Role::Legend,
            (x as i32 - text_width(&s, 1) / 2, f.bottom + 13),
            &s,
            MUTED,
            None,
            1,
            Align::Centre,
        );
    }
    let xl = &spec.x_label;
    l.text(
        Role::Legend,
        (f.right - text_width(xl, 1), 26),
        xl,
        TEXT_SOFT,
        outline,
        1,
        Align::Right,
    );

    for (y, colour, text) in &spec.marks {
        let yy = f.y(*y).round() + 0.5;
        l.push(
            Role::Threshold,
            Prim::Polyline {
                pts: vec![(f.left as f64, yy), (f.right as f64, yy)],
                colour: *colour,
                width: 1,
                dash: Some((2, 2)),
            },
        );

        let base = if yy as i32 - f.top < 12 {
            yy as i32 + 10
        } else {
            yy as i32 - 3
        };
        l.text(
            Role::Threshold,
            (f.right - text_width(text, 1), base),
            text,
            *colour,
            outline,
            1,
            Align::Right,
        );
    }

    let mut legend = 0;
    for c in &spec.curves {
        let pts: Vec<(f64, f64)> = c
            .pts
            .iter()
            .filter(|p| p.0.is_finite() && p.1.is_finite())
            .map(|(x, y)| (f.x(*x), f.y(*y)))
            .collect();
        if pts.len() >= 2 {
            l.push(
                Role::Curve,
                Prim::Polyline {
                    pts,
                    colour: c.colour,
                    width: 1,
                    dash: c.dash,
                },
            );
        }
        if !c.label.is_empty() {
            l.text(
                Role::Curve,
                (f.left + 6, f.top + 10 + 11 * legend),
                &c.label,
                c.colour,
                outline,
                1,
                Align::Left,
            );
            legend += 1;
        }
    }
    (l, f)
}
