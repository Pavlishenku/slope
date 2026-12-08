use std::io;
use std::path::Path;

use super::glyphs::{self, Glyph, ADVANCE};
use super::palette::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Solid,

    Hatch,

    Checker,

    Dots,
}

impl Pattern {
    pub fn covers(self, x: i32, y: i32) -> bool {
        match self {
            Pattern::Solid => true,
            Pattern::Hatch => x.rem_euclid(2) == 0,
            Pattern::Checker => (x + y).rem_euclid(2) == 0,
            Pattern::Dots => {
                (x.rem_euclid(4) == 0 && y.rem_euclid(4) == 0)
                    || (x.rem_euclid(4) == 2 && y.rem_euclid(4) == 2)
            }
        }
    }
}

pub fn line_pixels(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<(i32, i32)> {
    let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
    let (sx, sy) = (if x0 < x1 { 1 } else { -1 }, if y0 < y1 { 1 } else { -1 });
    let (mut x, mut y, mut err) = (x0, y0, dx + dy);
    let mut out = Vec::with_capacity((dx - dy + 1) as usize);
    loop {
        out.push((x, y));
        if x == x1 && y == y1 {
            return out;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

pub fn pixel_of(x: f64, y: f64) -> (i32, i32) {
    (x.floor() as i32, y.floor() as i32)
}

pub fn arc_pixels(cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> Vec<(i32, i32)> {
    let n = ((a1 - a0).abs() * r.max(0.0)).ceil().max(1.0) as usize;
    let mut out: Vec<(i32, i32)> = Vec::new();
    let mut last: Option<(i32, i32)> = None;
    for i in 0..=n {
        let a = a0 + (a1 - a0) * i as f64 / n as f64;
        let p = pixel_of(cx + r * a.cos(), cy + r * a.sin());
        let seg = match last {
            None => vec![p],
            Some(q) => line_pixels(q.0, q.1, p.0, p.1),
        };
        for s in seg {
            if out.last() != Some(&s) {
                out.push(s);
            }
        }
        last = Some(p);
    }
    out
}

pub fn polygon_spans(poly: &[(f64, f64)]) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    if poly.len() < 3 {
        return out;
    }
    let finite = poly.iter().all(|p| p.0.is_finite() && p.1.is_finite());
    if !finite {
        return out;
    }
    let ymin = poly.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let ymax = poly.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let (r0, r1) = ((ymin - 0.5).ceil() as i32, (ymax - 0.5).ceil() as i32);
    let mut xs: Vec<f64> = Vec::new();
    for row in r0..r1 {
        let yc = row as f64 + 0.5;
        xs.clear();
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            let (lo, hi) = if a.1 <= b.1 { (a, b) } else { (b, a) };

            if yc >= lo.1 && yc < hi.1 {
                xs.push(lo.0 + (yc - lo.1) * (hi.0 - lo.0) / (hi.1 - lo.1));
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.chunks_exact(2) {
            let (xa, xb) = ((pair[0] - 0.5).ceil() as i32, (pair[1] - 0.5).ceil() as i32);
            if xb > xa {
                out.push((row, xa, xb));
            }
        }
    }
    out
}

pub fn text_width(text: &str, scale: i32) -> i32 {
    text.chars().count() as i32 * ADVANCE * scale
}

pub fn gradient_colour(y: i32, height: i32, band: i32, top: Rgb, bottom: Rgb) -> Rgb {
    let band = band.max(1);
    let bands = (height / band - 1).max(1);
    let k = y.max(0) / band;
    top.mix(bottom, k as f64 / bands as f64)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    w: i32,
    h: i32,
    px: Vec<[u8; 4]>,
}

impl Canvas {
    pub fn new(w: i32, h: i32, c: Rgb) -> Canvas {
        let (w, h) = (w.max(1), h.max(1));
        Canvas {
            w,
            h,
            px: vec![c.rgba(); (w * h) as usize],
        }
    }

    pub fn width(&self) -> i32 {
        self.w
    }

    pub fn height(&self) -> i32 {
        self.h
    }

    pub fn pixels(&self) -> &[[u8; 4]] {
        &self.px
    }

    pub fn pixel(&self, x: i32, y: i32) -> Option<Rgb> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        let p = self.px[(y * self.w + x) as usize];
        Some(Rgb(p[0], p[1], p[2]))
    }

    pub fn count(&self, c: Rgb) -> usize {
        self.px.iter().filter(|p| **p == c.rgba()).count()
    }

    pub fn set(&mut self, x: i32, y: i32, c: Rgb) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = c.rgba();
        }
    }

    pub fn clear(&mut self, c: Rgb) {
        self.px.fill(c.rgba());
    }

    pub fn gradient(&mut self, top: Rgb, bottom: Rgb, band: i32) {
        for y in 0..self.h {
            let c = gradient_colour(y, self.h, band, top, bottom).rgba();
            let row = (y * self.w) as usize;
            self.px[row..row + self.w as usize].fill(c);
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        for j in y.max(0)..(y + h).min(self.h) {
            for i in x.max(0)..(x + w).min(self.w) {
                self.px[(j * self.w + i) as usize] = c.rgba();
            }
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.line(x, y, x + w - 1, y, c);
        self.line(x, y + h - 1, x + w - 1, y + h - 1, c);
        self.line(x, y, x, y + h - 1, c);
        self.line(x + w - 1, y, x + w - 1, y + h - 1, c);
    }

    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgb) {
        for (x, y) in line_pixels(x0, y0, x1, y1) {
            self.set(x, y, c);
        }
    }

    pub fn dashed_line(
        &mut self,
        (x0, y0): (i32, i32),
        (x1, y1): (i32, i32),
        c: Rgb,
        (on, off): (i32, i32),
        phase: i32,
    ) -> i32 {
        let period = (on + off).max(1);
        let mut k = phase;
        let pixels = line_pixels(x0, y0, x1, y1);
        let n = pixels.len();
        for (i, (x, y)) in pixels.into_iter().enumerate() {
            if i + 1 == n && n > 1 {
                if k.rem_euclid(period) < on {
                    self.set(x, y, c);
                }
                break;
            }
            if k.rem_euclid(period) < on {
                self.set(x, y, c);
            }
            k += 1;
        }
        k
    }

    pub fn polyline(&mut self, pts: &[(i32, i32)], c: Rgb) {
        for w in pts.windows(2) {
            self.line(w[0].0, w[0].1, w[1].0, w[1].1, c);
        }
        if pts.len() == 1 {
            self.set(pts[0].0, pts[0].1, c);
        }
    }

    pub fn dashed_polyline(&mut self, pts: &[(i32, i32)], c: Rgb, dash: (i32, i32)) {
        let mut phase = 0;
        for w in pts.windows(2) {
            phase = self.dashed_line(w[0], w[1], c, dash, phase);
        }
    }

    pub fn arc(&mut self, (cx, cy): (f64, f64), r: f64, a0: f64, a1: f64, c: Rgb) {
        for (x, y) in arc_pixels(cx, cy, r, a0, a1) {
            self.set(x, y, c);
        }
    }

    pub fn circle(&mut self, centre: (f64, f64), r: f64, c: Rgb) {
        self.arc(centre, r, 0.0, std::f64::consts::TAU, c);
    }

    pub fn fill_polygon(&mut self, poly: &[(f64, f64)], c: Rgb, pattern: Pattern) {
        for (y, xa, xb) in polygon_spans(poly) {
            if y < 0 || y >= self.h {
                continue;
            }
            for x in xa.max(0)..xb.min(self.w) {
                if pattern.covers(x, y) {
                    self.px[(y * self.w + x) as usize] = c.rgba();
                }
            }
        }
    }

    fn glyph_at(&mut self, g: &Glyph, x: i32, baseline: i32, c: Rgb, scale: i32) {
        for (i, mask) in g.rows.iter().enumerate() {
            let v = g.top as i32 - i as i32;
            for col in 0..8 {
                if mask & (1 << col) != 0 {
                    let (px, py) = (x + col * scale, baseline - scale * (v + 1));
                    self.fill_rect(px, py, scale, scale, c);
                }
            }
        }
    }

    pub fn text(&mut self, x: i32, baseline: i32, text: &str, c: Rgb, scale: i32) -> i32 {
        let scale = scale.max(1);
        for (k, ch) in text.chars().enumerate() {
            let g = glyphs::glyph(ch).unwrap_or(&glyphs::NOTDEF);
            self.glyph_at(g, x + k as i32 * ADVANCE * scale, baseline, c, scale);
        }
        text_width(text, scale)
    }

    pub fn text_outlined(
        &mut self,
        x: i32,
        baseline: i32,
        text: &str,
        c: Rgb,
        outline: Rgb,
        scale: i32,
    ) -> i32 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx != 0 || dy != 0 {
                    self.text(x + dx, baseline + dy, text, outline, scale);
                }
            }
        }
        self.text(x, baseline, text, c, scale)
    }

    pub fn upscale(&self, n: i32) -> Canvas {
        let n = n.max(1);
        let (w, h) = (self.w * n, self.h * n);
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            let row = ((y / n) * self.w) as usize;
            for x in 0..w {
                px.push(self.px[row + (x / n) as usize]);
            }
        }
        Canvas { w, h, px }
    }

    pub fn crop(&self, w: i32, h: i32, fill: Rgb) -> Canvas {
        let mut c = Canvas::new(w, h, fill);
        for y in 0..c.h.min(self.h) {
            for x in 0..c.w.min(self.w) {
                c.px[(y * c.w + x) as usize] = self.px[(y * self.w + x) as usize];
            }
        }
        c
    }

    pub fn encode_png(&self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().map_err(io::Error::other)?;
            let data: Vec<u8> = self.px.iter().flatten().copied().collect();
            wr.write_image_data(&data).map_err(io::Error::other)?;
        }
        Ok(out)
    }

    pub fn to_png(&self, path: &Path) -> io::Result<()> {
        std::fs::write(path, self.encode_png()?)
    }
}
