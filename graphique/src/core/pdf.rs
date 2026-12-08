use std::collections::BTreeMap;

use pdf_writer::types::{
    CidFontType, FontFlags, LineCapStyle, LineJoinStyle, SystemInfo, TextRenderingMode, UnicodeCmap,
};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};

use super::display::{arrow_barbs, coverage, Align, DisplayList, Marker, Prim};
use super::i18n::{trf, Key, Lang};
use super::note::{Block, NoteTable};
use super::palette::{Rgb, BG_TOP};
use super::svg::{font_size, LINE};

pub const DEJAVU_SANS: &[u8] = include_bytes!("../../assets/DejaVuSans.ttf");

pub const PAGE: (f32, f32) = (595.28, 841.89);

pub const MARGIN_X: f32 = 51.0;

pub const MARGIN_TOP: f32 = 56.0;

pub const MARGIN_BOTTOM: f32 = 62.0;

pub const COLUMN: f32 = PAGE.0 - 2.0 * MARGIN_X;

const BODY: f32 = 9.5;
const INK: Rgb = Rgb(0x1f, 0x23, 0x28);
const GREY: Rgb = Rgb(0x57, 0x60, 0x6a);
const ACCENT: Rgb = Rgb(0x1f, 0x4e, 0x79);
const RULE: Rgb = Rgb(0x8b, 0x94, 0x9e);
const HEAD_FILL: Rgb = Rgb(0xe6, 0xe9, 0xee);
const OK: Rgb = Rgb(0x1a, 0x7f, 0x37);
const KO: Rgb = Rgb(0xbc, 0x4c, 0x00);

const TABLE_SIZES: [f32; 3] = [8.0, 7.0, 6.0];

const WRAPPED_TABLE_SIZE: f32 = 7.5;

const PAD: (f32, f32) = (3.0, 1.6);

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Text {
        x: f32,
        y: f32,
        size: f32,
        colour: Rgb,
        text: String,
        outline: Option<(Rgb, f32)>,
    },

    Fill {
        path: Vec<(f32, f32)>,
        colour: Rgb,
        alpha: f32,
    },

    Stroke {
        path: Vec<(f32, f32)>,
        colour: Rgb,
        width: f32,
        dash: Option<(f32, f32)>,
        closed: bool,
    },
}

pub struct Font<'a> {
    face: ttf_parser::Face<'a>,
    upem: f32,
}

impl Font<'static> {
    pub fn dejavu() -> Self {
        let face = ttf_parser::Face::parse(DEJAVU_SANS, 0).expect("DejaVu Sans parses");
        let upem = f32::from(face.units_per_em());
        Font { face, upem }
    }
}

impl Font<'_> {
    pub fn glyph(&self, c: char) -> u16 {
        self.face
            .glyph_index(c)
            .or_else(|| self.face.glyph_index('?'))
            .map_or(0, |g| g.0)
    }

    pub fn has(&self, c: char) -> bool {
        self.face.glyph_index(c).is_some()
    }

    fn advance(&self, gid: u16) -> f32 {
        f32::from(
            self.face
                .glyph_hor_advance(ttf_parser::GlyphId(gid))
                .unwrap_or(0),
        ) / self.upem
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        text.chars()
            .map(|c| self.advance(self.glyph(c)))
            .sum::<f32>()
            * size
    }
}

pub fn wrap(font: &Font, text: &str, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if font.width(&candidate, size) <= width {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        if font.width(word, size) <= width {
            line = word.to_string();
        } else {
            for c in word.chars() {
                let mut next = line.clone();
                next.push(c);
                if !line.is_empty() && font.width(&next, size) > width {
                    lines.push(std::mem::take(&mut line));
                    line.push(c);
                } else {
                    line = next;
                }
            }
        }
    }
    if !line.is_empty() || lines.is_empty() {
        lines.push(line);
    }
    lines
}

pub fn share(natural: &[f32], total: f32) -> Vec<f32> {
    let mut order: Vec<usize> = (0..natural.len()).collect();
    order.sort_by(|a, b| natural[*a].total_cmp(&natural[*b]).then(a.cmp(b)));
    let mut out = vec![0.0; natural.len()];
    let mut left = total;
    for (k, &j) in order.iter().enumerate() {
        let fair = left / (order.len() - k) as f32;
        if natural[j] <= fair {
            out[j] = natural[j];
            left -= natural[j];
        } else {
            for &i in &order[k..] {
                out[i] = fair;
            }
            break;
        }
    }
    out
}

struct Layout<'f> {
    font: &'f Font<'f>,
    pages: Vec<Vec<Op>>,

    y: f32,
}

impl Layout<'_> {
    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.y = PAGE.1 - MARGIN_TOP;
    }

    fn page_is_blank(&self) -> bool {
        self.y >= PAGE.1 - MARGIN_TOP
    }

    fn ensure(&mut self, h: f32) {
        if self.y - h < MARGIN_BOTTOM && !self.page_is_blank() {
            self.new_page();
        }
    }

    fn push(&mut self, op: Op) {
        self.pages.last_mut().expect("a page").push(op);
    }

    fn text(&mut self, x: f32, y: f32, size: f32, colour: Rgb, text: &str) {
        if !text.is_empty() {
            self.push(Op::Text {
                x,
                y,
                size,
                colour,
                text: text.to_string(),
                outline: None,
            });
        }
    }

    fn rule(&mut self, y: f32, colour: Rgb, width: f32) {
        self.push(Op::Stroke {
            path: vec![(MARGIN_X, y), (PAGE.0 - MARGIN_X, y)],
            colour,
            width,
            dash: None,
            closed: false,
        });
    }

    fn lines(&mut self, text: &str, size: f32, colour: Rgb, x: f32, width: f32) {
        let lead = size * 1.35;
        for line in wrap(self.font, text, size, width) {
            self.ensure(lead);
            self.y -= lead;
            self.text(x, self.y + 0.3 * lead, size, colour, &line);
        }
    }

    fn table(&mut self, t: &NoteTable) {
        let n = t.headers.len();
        if n == 0 {
            return;
        }
        let natural = |size: f32| -> Vec<f32> {
            (0..n)
                .map(|j| {
                    let cells = t.rows.iter().filter_map(|r| r.get(j)).map(|c| &c.text);
                    std::iter::once(&t.headers[j])
                        .chain(cells)
                        .map(|s| self.font.width(s, size))
                        .fold(0.0, f32::max)
                        + 2.0 * PAD.0
                })
                .collect()
        };
        let mut size = TABLE_SIZES[TABLE_SIZES.len() - 1];
        let mut widths = natural(size);
        for s in TABLE_SIZES {
            let w = natural(s);
            if w.iter().sum::<f32>() <= COLUMN {
                size = s;
                widths = w;
                break;
            }
        }
        if widths.iter().sum::<f32>() > COLUMN {
            size = WRAPPED_TABLE_SIZE;
            widths = share(&natural(size), COLUMN);
        }
        let lead = size * 1.25;
        let header: Vec<(String, bool, Option<bool>)> =
            t.headers.iter().map(|h| (h.clone(), false, None)).collect();
        let row_cells = |r: &Vec<super::note::NoteCell>| -> Vec<(String, bool, Option<bool>)> {
            (0..n)
                .map(|j| {
                    r.get(j)
                        .map(|c| (c.text.clone(), c.numeric, c.verdict))
                        .unwrap_or_default()
                })
                .collect()
        };
        let wrapped = |cells: &[(String, bool, Option<bool>)]| -> Vec<Vec<String>> {
            cells
                .iter()
                .zip(&widths)
                .map(|((s, _, _), w)| wrap(self.font, s, size, w - 2.0 * PAD.0))
                .collect()
        };
        let head_lines = wrapped(&header);
        let height = |lines: &[Vec<String>]| {
            lines.iter().map(Vec::len).max().unwrap_or(1) as f32 * lead + 2.0 * PAD.1
        };
        let head_h = height(&head_lines);
        let mut header_on_page = false;
        let rows: Vec<_> = t.rows.iter().map(row_cells).collect();
        for (i, cells) in rows.iter().enumerate() {
            let lines = wrapped(cells);
            let h = height(&lines);
            let first = i == 0;

            if first || self.y - h < MARGIN_BOTTOM {
                if !first || self.y - head_h - h < MARGIN_BOTTOM {
                    self.ensure(head_h + h);
                }
                header_on_page = false;
            }
            if !header_on_page {
                self.row(&header, &head_lines, &widths, size, lead, head_h, true);
                header_on_page = true;
            }
            self.row(cells, &lines, &widths, size, lead, h, false);
        }
        if rows.is_empty() {
            self.ensure(head_h);
            self.row(&header, &head_lines, &widths, size, lead, head_h, true);
        }
        self.y -= 6.0;
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        cells: &[(String, bool, Option<bool>)],
        lines: &[Vec<String>],
        widths: &[f32],
        size: f32,
        lead: f32,
        h: f32,
        header: bool,
    ) {
        if self.y - h < MARGIN_BOTTOM && !self.page_is_blank() {
            self.new_page();
        }
        let top = self.y;
        let bottom = top - h;
        let mut x = MARGIN_X;
        for (j, w) in widths.iter().enumerate() {
            let rect = vec![(x, bottom), (x + w, bottom), (x + w, top), (x, top)];
            if header {
                self.push(Op::Fill {
                    path: rect.clone(),
                    colour: HEAD_FILL,
                    alpha: 1.0,
                });
            }
            self.push(Op::Stroke {
                path: rect,
                colour: RULE,
                width: 0.5,
                dash: None,
                closed: true,
            });
            let (_, numeric, verdict) = &cells[j];
            let colour = match verdict {
                Some(true) => OK,
                Some(false) => KO,
                None => INK,
            };
            for (k, line) in lines[j].iter().enumerate() {
                let base = top - PAD.1 - (k as f32 + 1.0) * lead + 0.28 * lead;
                let lx = if *numeric {
                    x + w - PAD.0 - self.font.width(line, size)
                } else {
                    x + PAD.0
                };
                self.text(lx, base, size, colour, line);
            }
            x += w;
        }
        self.y = bottom;
    }

    fn figure(&mut self, list: &DisplayList, caption: &str) {
        if list.width <= 0 || list.height <= 0 {
            return;
        }
        let k = COLUMN / list.width as f32;
        let h = list.height as f32 * k;
        let cap_lines = wrap(self.font, caption, 8.5, COLUMN).len() as f32;
        self.ensure(h + 8.0 + cap_lines * 8.5 * 1.35);
        self.y -= 4.0;
        let top = self.y;
        let ops = figure_ops(self.font, list, MARGIN_X, top, k);
        self.pages.last_mut().expect("a page").extend(ops);
        self.push(Op::Stroke {
            path: vec![
                (MARGIN_X, top - h),
                (MARGIN_X + COLUMN, top - h),
                (MARGIN_X + COLUMN, top),
                (MARGIN_X, top),
            ],
            colour: RULE,
            width: 0.5,
            dash: None,
            closed: true,
        });
        self.y = top - h - 2.0;
        self.lines(caption, 8.5, GREY, MARGIN_X, COLUMN);
        self.y -= 6.0;
    }
}

pub fn figure_ops(font: &Font, list: &DisplayList, x0: f32, top: f32, k: f32) -> Vec<Op> {
    let map = |p: (f64, f64)| (x0 + p.0 as f32 * k, top - p.1 as f32 * k);
    let line = |pts: Vec<(f32, f32)>, colour: Rgb, width: f32| Op::Stroke {
        path: pts,
        colour,
        width,
        dash: None,
        closed: false,
    };
    let (w, h) = (list.width as f32, list.height as f32);
    let mut ops = Vec::new();
    for item in &list.items {
        match &item.prim {
            Prim::Background { top: t, bottom, .. } => {
                let n = 48;
                for i in 0..n {
                    let f = (i as f32 + 0.5) / n as f32;
                    let mix = |a: u8, b: u8| {
                        (f32::from(a) + (f32::from(b) - f32::from(a)) * f).round() as u8
                    };
                    let c = Rgb(mix(t.0, bottom.0), mix(t.1, bottom.1), mix(t.2, bottom.2));
                    let (y1, y2) = (h * i as f32 / n as f32, h * (i + 1) as f32 / n as f32);
                    ops.push(Op::Fill {
                        path: [(0.0, y1), (w, y1), (w, y2 + 0.5), (0.0, y2 + 0.5)]
                            .map(|(x, y)| map((f64::from(x), f64::from(y.min(h)))))
                            .to_vec(),
                        colour: c,
                        alpha: 1.0,
                    });
                }
            }
            Prim::Rect {
                x,
                y,
                w,
                h,
                colour,
                pattern,
            } => {
                let (x, y, w, h) = (f64::from(*x), f64::from(*y), f64::from(*w), f64::from(*h));
                ops.push(Op::Fill {
                    path: [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
                        .map(map)
                        .to_vec(),
                    colour: *colour,
                    alpha: coverage(*pattern) as f32,
                });
            }
            Prim::Polygon {
                pts,
                colour,
                pattern,
            } => {
                if pts.len() >= 3 {
                    ops.push(Op::Fill {
                        path: pts.iter().copied().map(map).collect(),
                        colour: *colour,
                        alpha: coverage(*pattern) as f32,
                    });
                }
            }
            Prim::Polyline {
                pts,
                colour,
                width,
                dash,
            } => {
                if pts.len() >= 2 {
                    let sw = if *width >= 3 {
                        f32::from(*width)
                    } else {
                        LINE as f32
                    };
                    ops.push(Op::Stroke {
                        path: pts.iter().copied().map(map).collect(),
                        colour: *colour,
                        width: sw * k,
                        dash: dash.map(|(a, b)| (a as f32 * k, b as f32 * k)),
                        closed: false,
                    });
                }
            }
            Prim::Arrow { tail, tip, colour } => {
                ops.push(line(vec![map(*tail), map(*tip)], *colour, LINE as f32 * k));
                let (dx, dy) = (tip.0 - tail.0, tip.1 - tail.1);
                let l = dx.hypot(dy);
                if l > 0.0 {
                    for (bx, by) in arrow_barbs(dx / l, dy / l) {
                        let end = (tip.0 + 3.0 * bx, tip.1 + 3.0 * by);
                        ops.push(line(vec![map(*tip), map(end)], *colour, LINE as f32 * k));
                    }
                }
            }
            Prim::Marker { at, marker, colour } => {
                let (x, y) = *at;
                match *marker {
                    Marker::Square { half } => {
                        let a = f64::from(2 * half + 1) * 0.4;
                        ops.push(Op::Fill {
                            path: [
                                (x - a, y - a),
                                (x + a, y - a),
                                (x + a, y + a),
                                (x - a, y + a),
                            ]
                            .map(map)
                            .to_vec(),
                            colour: *colour,
                            alpha: 1.0,
                        });
                    }
                    Marker::Cross { half } => {
                        let a = f64::from(half) + 0.5;
                        let w = LINE as f32 * k;
                        ops.push(line(vec![map((x - a, y)), map((x + a, y))], *colour, w));
                        ops.push(line(vec![map((x, y - a)), map((x, y + a))], *colour, w));
                    }
                    Marker::Dot => {
                        let a = 0.5;
                        ops.push(Op::Fill {
                            path: [
                                (x - a, y - a),
                                (x + a, y - a),
                                (x + a, y + a),
                                (x - a, y + a),
                            ]
                            .map(map)
                            .to_vec(),
                            colour: *colour,
                            alpha: 1.0,
                        });
                    }
                    Marker::Tick { half } => {
                        let a = f64::from(half) + 0.5;
                        ops.push(line(vec![map((x, y - a)), map((x, y + a))], *colour, k));
                    }
                    Marker::WaterTable => {
                        let path: Vec<_> = [(x - 2.5, y - 3.0), (x + 2.5, y - 3.0), (x, y)]
                            .map(map)
                            .to_vec();
                        ops.push(Op::Fill {
                            path: path.clone(),
                            colour: *colour,
                            alpha: 1.0,
                        });
                        ops.push(Op::Stroke {
                            path,
                            colour: BG_TOP,
                            width: 0.4 * k,
                            dash: None,
                            closed: true,
                        });
                    }
                }
            }
            Prim::Text {
                x,
                baseline,
                width,
                text,
                colour,
                outline,
                scale,
                align,
            } => {
                let size = font_size(*scale) as f32 * k;
                let tw = font.width(text, size);
                let left = x0 + *x as f32 * k;
                let box_w = *width as f32 * k;
                let tx = match align {
                    Align::Left => left,
                    Align::Centre => left + 0.5 * (box_w - tw),
                    Align::Right => left + box_w - tw,
                };
                ops.push(Op::Text {
                    x: tx,
                    y: top - *baseline as f32 * k,
                    size,
                    colour: *colour,
                    text: text.clone(),
                    outline: outline.map(|o| (o, k)),
                });
            }
        }
    }
    ops
}

pub fn layout(font: &Font, blocks: &[Block], lang: Lang) -> Vec<Vec<Op>> {
    let mut l = Layout {
        font,
        pages: Vec::new(),
        y: 0.0,
    };
    l.new_page();
    let (mut h2, mut h3, mut fig) = (0, 0, 0);
    let mut title = String::new();
    for b in blocks {
        match b {
            Block::Title(t) => {
                title = t.clone();
                let size = 17.0;
                l.lines(t, size, INK, MARGIN_X, COLUMN);
                l.y -= 4.0;
                l.rule(l.y, ACCENT, 1.2);
                l.y -= 6.0;
            }
            Block::Meta(kv) => {
                let label_w = kv
                    .iter()
                    .map(|(k, _)| font.width(k, BODY))
                    .fold(0.0, f32::max)
                    + 12.0;
                for (k, v) in kv {
                    let lead = BODY * 1.35;
                    let lines = wrap(font, v, BODY, COLUMN - label_w);
                    l.ensure(lead * lines.len() as f32);
                    l.text(MARGIN_X, l.y - lead + 0.3 * lead, BODY, GREY, k);
                    for line in lines {
                        l.y -= lead;
                        l.text(MARGIN_X + label_w, l.y + 0.3 * lead, BODY, INK, &line);
                    }
                }
                l.y -= 4.0;
            }
            Block::Heading(t) => {
                h2 += 1;
                h3 = 0;
                let size = 13.0;

                l.ensure(size * 1.4 + 18.0 + 60.0);
                if !l.page_is_blank() {
                    l.y -= 10.0;
                }
                l.lines(&format!("{h2}. {t}"), size, ACCENT, MARGIN_X, COLUMN);
                l.y -= 2.0;
                l.rule(l.y, RULE, 0.5);
                l.y -= 4.0;
            }
            Block::SubHeading(t) => {
                h3 += 1;
                let size = 10.5;
                l.ensure(size * 1.4 + 6.0 + 40.0);
                l.y -= 6.0;
                l.lines(&format!("{h2}.{h3}. {t}"), size, ACCENT, MARGIN_X, COLUMN);
                l.y -= 2.0;
            }
            Block::Para(t) => {
                l.lines(t, BODY, INK, MARGIN_X, COLUMN);
                l.y -= 3.0;
            }
            Block::Table(t) => {
                l.y -= 2.0;
                l.table(t);
            }
            Block::Figure { list, caption } => {
                fig += 1;
                let caption = trf(lang, Key::NoteFigure, &[&fig.to_string(), caption]);
                l.figure(list, &caption);
            }
        }
    }
    let n = l.pages.len();
    for (i, page) in l.pages.iter_mut().enumerate() {
        let y = MARGIN_BOTTOM - 26.0;
        page.push(Op::Stroke {
            path: vec![(MARGIN_X, y + 10.0), (PAGE.0 - MARGIN_X, y + 10.0)],
            colour: RULE,
            width: 0.4,
            dash: None,
            closed: false,
        });
        let footer = trf(lang, Key::NotePage, &[&(i + 1).to_string(), &n.to_string()]);
        let size = 8.0;
        page.push(Op::Text {
            x: PAGE.0 - MARGIN_X - font.width(&footer, size),
            y,
            size,
            colour: GREY,
            text: footer,
            outline: None,
        });
        let mut t = title.clone();
        while !t.is_empty() && font.width(&t, size) > COLUMN * 0.7 {
            t.pop();
        }
        page.push(Op::Text {
            x: MARGIN_X,
            y,
            size,
            colour: GREY,
            text: t,
            outline: None,
        });
    }
    l.pages
}

fn rgb(c: Rgb) -> (f32, f32, f32) {
    (
        f32::from(c.0) / 255.0,
        f32::from(c.1) / 255.0,
        f32::from(c.2) / 255.0,
    )
}

fn deflate(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

pub fn write_pdf(font: &Font, pages: &[Vec<Op>], title: &str) -> Vec<u8> {
    let mut remapper = subsetter::GlyphRemapper::new();
    let mut unicode: BTreeMap<u16, char> = BTreeMap::new();
    let mut alphas: Vec<u32> = Vec::new();
    for op in pages.iter().flatten() {
        match op {
            Op::Text { text, .. } => {
                for c in text.chars() {
                    let new = remapper.remap(font.glyph(c));
                    unicode.entry(new).or_insert(c);
                }
            }
            Op::Fill { alpha, .. } => {
                let a = (alpha.clamp(0.0, 1.0) * 1000.0).round() as u32;
                if a < 1000 && !alphas.contains(&a) {
                    alphas.push(a);
                }
            }
            Op::Stroke { .. } => {}
        }
    }
    alphas.sort_unstable();

    let mut next = 0;
    let mut alloc = || {
        next += 1;
        Ref::new(next)
    };
    let catalog = alloc();
    let tree = alloc();
    let info = alloc();
    let type0 = alloc();
    let cid = alloc();
    let descriptor = alloc();
    let file = alloc();
    let cmap = alloc();
    let states: Vec<Ref> = alphas.iter().map(|_| alloc()).collect();
    let page_refs: Vec<(Ref, Ref)> = pages.iter().map(|_| (alloc(), alloc())).collect();

    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(page_refs.iter().map(|p| p.0))
        .count(pages.len() as i32);
    {
        let mut i = pdf.document_info(info);
        i.title(TextStr(title));
        i.producer(TextStr(concat!(
            "slope graphique ",
            env!("CARGO_PKG_VERSION")
        )));
        i.creator(TextStr("slope graphique"));
    }

    let base = Name(b"SLOPE+DejaVuSans");
    let system = SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"Identity"),
        supplement: 0,
    };
    pdf.type0_font(type0)
        .base_font(base)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(cmap);
    let widths: Vec<f32> = remapper
        .remapped_gids()
        .map(|g| font.advance(g) * 1000.0)
        .collect();
    {
        let mut c = pdf.cid_font(cid);
        c.subtype(CidFontType::Type2)
            .base_font(base)
            .system_info(system)
            .font_descriptor(descriptor)
            .default_width(0.0)
            .cid_to_gid_map_predefined(Name(b"Identity"));
        c.widths().consecutive(0, widths);
    }
    let bbox = font.face.global_bounding_box();
    let s = 1000.0 / font.upem;
    pdf.font_descriptor(descriptor)
        .name(base)
        .flags(FontFlags::NON_SYMBOLIC)
        .bbox(Rect::new(
            f32::from(bbox.x_min) * s,
            f32::from(bbox.y_min) * s,
            f32::from(bbox.x_max) * s,
            f32::from(bbox.y_max) * s,
        ))
        .italic_angle(0.0)
        .ascent(f32::from(font.face.ascender()) * s)
        .descent(f32::from(font.face.descender()) * s)
        .cap_height(f32::from(font.face.capital_height().unwrap_or(729)) * s)
        .stem_v(80.0)
        .font_file2(file);
    let subset = subsetter::subset(DEJAVU_SANS, 0, &remapper).expect("DejaVu Sans subsets");
    pdf.stream(file, &deflate(&subset))
        .filter(Filter::FlateDecode);
    let mut to_unicode = UnicodeCmap::new(Name(b"Custom"), system);
    for (g, c) in &unicode {
        to_unicode.pair(*g, *c);
    }
    pdf.stream(cmap, &deflate(&to_unicode.finish()))
        .filter(Filter::FlateDecode);
    let state_name = |i: usize| format!("A{i}");
    for (r, a) in states.iter().zip(&alphas) {
        pdf.ext_graphics(*r).non_stroking_alpha(*a as f32 / 1000.0);
    }

    for (ops, (page_ref, content_ref)) in pages.iter().zip(&page_refs) {
        {
            let mut page = pdf.page(*page_ref);
            page.parent(tree)
                .media_box(Rect::new(0.0, 0.0, PAGE.0, PAGE.1))
                .contents(*content_ref);
            let mut res = page.resources();
            res.fonts().pair(Name(b"F1"), type0);
            if !states.is_empty() {
                let mut gs = res.ext_g_states();
                for (i, r) in states.iter().enumerate() {
                    let n = state_name(i);
                    gs.pair(Name(n.as_bytes()), *r);
                }
                gs.finish();
            }
        }
        let mut c = Content::new();
        c.set_line_join(LineJoinStyle::RoundJoin);
        c.set_line_cap(LineCapStyle::RoundCap);
        for op in ops {
            match op {
                Op::Fill {
                    path,
                    colour,
                    alpha,
                } => {
                    if path.len() < 3 {
                        continue;
                    }
                    let a = (alpha.clamp(0.0, 1.0) * 1000.0).round() as u32;
                    c.save_state();
                    if let Some(i) = alphas.iter().position(|x| *x == a) {
                        c.set_parameters(Name(state_name(i).as_bytes()));
                    }
                    let (r, g, b) = rgb(*colour);
                    c.set_fill_rgb(r, g, b);
                    c.move_to(path[0].0, path[0].1);
                    for p in &path[1..] {
                        c.line_to(p.0, p.1);
                    }
                    c.close_path();
                    c.fill_even_odd();
                    c.restore_state();
                }
                Op::Stroke {
                    path,
                    colour,
                    width,
                    dash,
                    closed,
                } => {
                    if path.len() < 2 {
                        continue;
                    }
                    let (r, g, b) = rgb(*colour);
                    c.set_stroke_rgb(r, g, b);
                    c.set_line_width(*width);
                    match dash {
                        Some((on, off)) => c.set_dash_pattern([*on, *off], 0.0),
                        None => c.set_dash_pattern([], 0.0),
                    };
                    c.move_to(path[0].0, path[0].1);
                    for p in &path[1..] {
                        c.line_to(p.0, p.1);
                    }
                    if *closed {
                        c.close_and_stroke();
                    } else {
                        c.stroke();
                    }
                }
                Op::Text {
                    x,
                    y,
                    size,
                    colour,
                    text,
                    outline,
                } => {
                    let glyphs: Vec<u8> = text
                        .chars()
                        .flat_map(|ch| remapper.get(font.glyph(ch)).unwrap_or(0).to_be_bytes())
                        .collect();
                    c.begin_text();
                    c.set_font(Name(b"F1"), *size);
                    c.set_text_matrix([1.0, 0.0, 0.0, 1.0, *x, *y]);
                    if let Some((o, w)) = outline {
                        let (r, g, b) = rgb(*o);
                        c.set_stroke_rgb(r, g, b);
                        c.set_line_width(*w);
                        c.set_dash_pattern([], 0.0);
                        c.set_text_rendering_mode(TextRenderingMode::Stroke);
                        c.show(Str(&glyphs));
                        c.set_text_rendering_mode(TextRenderingMode::Fill);
                        c.set_text_matrix([1.0, 0.0, 0.0, 1.0, *x, *y]);
                    }
                    let (r, g, b) = rgb(*colour);
                    c.set_fill_rgb(r, g, b);
                    c.show(Str(&glyphs));
                    c.end_text();
                }
            }
        }
        pdf.stream(*content_ref, &deflate(&c.finish()))
            .filter(Filter::FlateDecode);
    }
    pdf.finish()
}

pub fn note_pdf(blocks: &[Block], lang: Lang) -> Vec<u8> {
    let font = Font::dejavu();
    let pages = layout(&font, blocks, lang);
    let title = blocks
        .iter()
        .find_map(|b| match b {
            Block::Title(t) => Some(t.as_str()),
            _ => None,
        })
        .unwrap_or("");
    write_pdf(&font, &pages, title)
}
