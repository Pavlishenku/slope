use std::fmt::Write as _;

use super::display::{arrow_barbs, coverage, Align, DisplayList, Marker, Prim, Role};
use super::palette::{Rgb, BG_TOP};

pub const LINE: f64 = 0.75;

pub const CAP_EM: f64 = 0.729;

pub fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

pub fn num(v: f64) -> String {
    let mut s = format!("{v:.3}");
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    if s == "-0" {
        s = "0".into();
    }
    s
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

pub fn class(r: Role) -> String {
    format!("{r:?}")
}

pub fn font_size(scale: i32) -> f64 {
    7.0 * f64::from(scale.max(1)) / CAP_EM
}

pub fn to_svg(list: &DisplayList, unit: f64) -> String {
    let (w, h) = (f64::from(list.width), f64::from(list.height));
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}" font-family="DejaVu Sans, Verdana, sans-serif">"#,
        num(w * unit),
        num(h * unit),
        num(w),
        num(h)
    );
    s.push_str(&body(list));
    s.push_str("</svg>\n");
    s
}

pub fn body(list: &DisplayList) -> String {
    let (w, h) = (f64::from(list.width), f64::from(list.height));
    let mut s = String::new();
    let mut gradients = 0;
    for item in &list.items {
        let cls = class(item.role);
        match &item.prim {
            Prim::Background { top, bottom, .. } => {
                gradients += 1;
                let id = format!("bg{gradients}");
                let _ = writeln!(
                    s,
                    r#"<defs><linearGradient id="{id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs>"#,
                    hex(*top),
                    hex(*bottom)
                );
                let _ = writeln!(
                    s,
                    r#"<rect class="{cls}" x="0" y="0" width="{}" height="{}" fill="url(#{id})"/>"#,
                    num(w),
                    num(h)
                );
            }
            Prim::Rect {
                x,
                y,
                w,
                h,
                colour,
                pattern,
            } => {
                let _ = writeln!(
                    s,
                    r#"<rect class="{cls}" x="{x}" y="{y}" width="{w}" height="{h}" fill="{}" fill-opacity="{}"/>"#,
                    hex(*colour),
                    num(coverage(*pattern))
                );
            }
            Prim::Polygon {
                pts,
                colour,
                pattern,
            } => {
                if pts.len() < 3 {
                    continue;
                }
                let _ = writeln!(
                    s,
                    r#"<path class="{cls}" d="{}Z" fill="{}" fill-opacity="{}" fill-rule="evenodd"/>"#,
                    path(pts),
                    hex(*colour),
                    num(coverage(*pattern))
                );
            }
            Prim::Polyline {
                pts,
                colour,
                width,
                dash,
            } => {
                if pts.len() < 2 {
                    continue;
                }
                let sw = if *width >= 3 { f64::from(*width) } else { LINE };
                let dash = dash
                    .map(|(a, b)| format!(r#" stroke-dasharray="{a} {b}""#))
                    .unwrap_or_default();
                let _ = writeln!(
                    s,
                    r#"<path class="{cls}" d="{}" fill="none" stroke="{}" stroke-width="{}" stroke-linejoin="round" stroke-linecap="round"{dash}/>"#,
                    path(pts),
                    hex(*colour),
                    num(sw)
                );
            }
            Prim::Arrow { tail, tip, colour } => {
                let mut d = path(&[*tail, *tip]);
                let (dx, dy) = (tip.0 - tail.0, tip.1 - tail.1);
                let l = dx.hypot(dy);
                if l > 0.0 {
                    for (bx, by) in arrow_barbs(dx / l, dy / l) {
                        d.push_str(&path(&[*tip, (tip.0 + 3.0 * bx, tip.1 + 3.0 * by)]));
                    }
                }
                let _ = writeln!(
                    s,
                    r#"<path class="{cls}" d="{d}" fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round"/>"#,
                    hex(*colour),
                    num(LINE)
                );
            }
            Prim::Marker { at, marker, colour } => {
                let col = hex(*colour);
                let (x, y) = *at;
                match *marker {
                    Marker::Square { half } => {
                        let a = f64::from(2 * half + 1) * 0.8;
                        let _ = writeln!(
                            s,
                            r#"<rect class="{cls}" x="{}" y="{}" width="{}" height="{}" fill="{col}"/>"#,
                            num(x - a / 2.0),
                            num(y - a / 2.0),
                            num(a),
                            num(a)
                        );
                    }
                    Marker::Cross { half } => {
                        let k = f64::from(half) + 0.5;
                        let d = format!(
                            "{}{}",
                            path(&[(x - k, y), (x + k, y)]),
                            path(&[(x, y - k), (x, y + k)])
                        );
                        let _ = writeln!(
                            s,
                            r#"<path class="{cls}" d="{d}" fill="none" stroke="{col}" stroke-width="{}"/>"#,
                            num(LINE)
                        );
                    }
                    Marker::Dot => {
                        let _ = writeln!(
                            s,
                            r#"<circle class="{cls}" cx="{}" cy="{}" r="0.6" fill="{col}"/>"#,
                            num(x),
                            num(y)
                        );
                    }
                    Marker::Tick { half } => {
                        let k = f64::from(half) + 0.5;
                        let _ = writeln!(
                            s,
                            r#"<path class="{cls}" d="{}" fill="none" stroke="{col}" stroke-width="1"/>"#,
                            path(&[(x, y - k), (x, y + k)])
                        );
                    }
                    Marker::WaterTable => {
                        let _ = writeln!(
                            s,
                            r#"<path class="{cls}" d="{}Z" fill="{col}" stroke="{}" stroke-width="0.4"/>"#,
                            path(&[(x - 2.5, y - 3.0), (x + 2.5, y - 3.0), (x, y)]),
                            hex(BG_TOP)
                        );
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
                let (ax, anchor) = match align {
                    Align::Left => (f64::from(*x), "start"),
                    Align::Centre => (f64::from(*x) + 0.5 * f64::from(*width), "middle"),
                    Align::Right => (f64::from(x + width), "end"),
                };
                let halo = outline
                    .map(|o| {
                        format!(
                            r#" stroke="{}" stroke-width="1" stroke-linejoin="round" paint-order="stroke""#,
                            hex(o)
                        )
                    })
                    .unwrap_or_default();
                let _ = writeln!(
                    s,
                    r#"<text class="{cls}" x="{}" y="{baseline}" font-size="{}" text-anchor="{anchor}" fill="{}"{halo}>{}</text>"#,
                    num(ax),
                    num(font_size(*scale)),
                    hex(*colour),
                    escape(text)
                );
            }
        }
    }
    s
}

fn path(pts: &[(f64, f64)]) -> String {
    let mut d = String::new();
    for (i, p) in pts.iter().enumerate() {
        d.push(if i == 0 { 'M' } else { 'L' });
        d.push_str(&num(p.0));
        d.push(' ');
        d.push_str(&num(p.1));
    }
    d
}

pub fn check_xml(xml: &str) -> Result<Vec<String>, String> {
    let mut stack: Vec<String> = Vec::new();
    let mut names = Vec::new();
    let b = xml.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'<' => {
                let end = xml[i..].find('>').ok_or("unclosed tag")? + i;
                let tag = &xml[i + 1..end];
                if let Some(rest) = tag.strip_prefix('/') {
                    let open = stack.pop().ok_or(format!("stray </{rest}>"))?;
                    if open != rest.trim() {
                        return Err(format!("</{rest}> closes <{open}>"));
                    }
                } else if tag.starts_with('!') || tag.starts_with('?') {
                } else {
                    let selfclosing = tag.ends_with('/');
                    let tag = tag.trim_end_matches('/');
                    let name: String = tag.chars().take_while(|c| !c.is_whitespace()).collect();
                    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
                        return Err(format!("bad element name {name:?}"));
                    }
                    let attrs = &tag[name.len()..];
                    if !attrs.matches('"').count().is_multiple_of(2) {
                        return Err(format!("unbalanced quotes in <{name}>"));
                    }
                    if attrs.contains('<') {
                        return Err(format!("'<' in the attributes of <{name}>"));
                    }
                    names.push(name.clone());
                    let void = matches!(name.as_str(), "meta" | "br" | "hr" | "img" | "col");
                    if !selfclosing && !void {
                        stack.push(name);
                    }
                }
                i = end + 1;
            }
            b'&' => {
                let end = xml[i..].find(';').ok_or("unterminated entity")? + i;
                let ent = &xml[i + 1..end];
                let ok = matches!(ent, "amp" | "lt" | "gt" | "quot" | "apos" | "nbsp")
                    || ent.starts_with('#');
                if !ok {
                    return Err(format!("unknown entity &{ent};"));
                }
                i = end + 1;
            }
            _ => i += 1,
        }
    }
    match stack.pop() {
        Some(open) => Err(format!("<{open}> not closed")),
        None => Ok(names),
    }
}
