use slope::seismic::G;
use slope::{NewmarkResult, Report, SlidingHistory};

use super::display::DisplayList;
use super::format::format_number;
use super::i18n::{tr, trf, Key, Lang};
use super::note::{Block, NoteCell, NoteTable};
use super::palette::{BLUE, ORANGE};
use super::plot::{line_plot, Curve, PlotSpec};
use super::view::method_name;

pub fn result(r: &Report, sit: u32) -> Option<&NewmarkResult> {
    r.situations
        .iter()
        .find(|s| s.situation == sit)?
        .newmark
        .as_ref()
}

fn cm(d: f64, lang: Lang) -> String {
    format!("{} cm", format_number(d * 100.0, lang))
}

pub fn rows(n: &NewmarkResult, lang: Lang) -> Vec<(String, String)> {
    let dash = || tr(lang, Key::NewmarkNone).to_string();
    let mut v = vec![
        (
            tr(lang, Key::NewmarkMethod).to_string(),
            method_name(n.method, lang).to_string(),
        ),
        (
            tr(lang, Key::NewmarkFsStatic).to_string(),
            n.fs_static.map_or_else(dash, |f| format_number(f, lang)),
        ),
        (
            "ky".to_string(),
            n.ky.map_or_else(dash, |k| format_number(k, lang)),
        ),
        (
            "ay = ky·g".to_string(),
            n.ky.map_or_else(dash, |k| format!("{} m/s²", format_number(k * G, lang))),
        ),
        (
            "amax".to_string(),
            n.a_max.map_or_else(dash, |a| {
                format!(
                    "{} m/s² ({} g)",
                    format_number(a, lang),
                    format_number(a / G, lang)
                )
            }),
        ),
        (
            tr(lang, Key::NewmarkDisplacement).to_string(),
            n.displacement.map_or_else(dash, |d| cm(d, lang)),
        ),
    ];
    if let Some(h) = &n.history {
        v.extend([
            (
                tr(lang, Key::NewmarkEpisodes).to_string(),
                h.episodes.to_string(),
            ),
            (
                tr(lang, Key::NewmarkFirstSlide).to_string(),
                h.first_slide
                    .map_or_else(dash, |t| format!("{} s", format_number(t, lang))),
            ),
            (
                tr(lang, Key::NewmarkSlidingTime).to_string(),
                format!("{} s", format_number(h.sliding_time, lang)),
            ),
            (
                tr(lang, Key::NewmarkMaxVelocity).to_string(),
                format!("{} m/s", format_number(h.max_velocity, lang)),
            ),
            (
                "Ia".to_string(),
                format!("{} m/s", format_number(h.arias, lang)),
            ),
        ]);
    }
    v
}

pub fn history_spec(h: &SlidingHistory, lang: Lang) -> PlotSpec {
    let pts: Vec<(f64, f64)> = h
        .displacements
        .iter()
        .enumerate()
        .map(|(i, d)| (i as f64 * h.dt, d * 100.0))
        .collect();
    PlotSpec {
        title: tr(lang, Key::NewmarkHistoryTitle).to_string(),
        x_label: "t [s]".into(),
        y_label: "d [cm]".into(),
        curves: vec![Curve {
            pts,
            colour: BLUE,
            label: String::new(),
            dash: None,
        }],
        marks: vec![(h.displacement * 100.0, ORANGE, cm(h.displacement, lang))],
        y_from_zero: true,
    }
}

pub fn history_plot(h: &SlidingHistory, size: (i32, i32), lang: Lang) -> DisplayList {
    line_plot(&history_spec(h, lang), size, lang).0
}

pub fn note_blocks(r: &Report, lang: Lang) -> Vec<Block> {
    let mut out = Vec::new();
    for s in &r.situations {
        let Some(n) = &s.newmark else {
            continue;
        };
        if out.is_empty() {
            out.push(Block::Heading(tr(lang, Key::NoteNewmark).to_string()));
        }
        out.push(Block::Para(trf(
            lang,
            Key::NoteNewmarkSituation,
            &[&s.situation.to_string(), &s.name],
        )));
        out.push(Block::Table(NoteTable {
            headers: vec![
                tr(lang, Key::GridQuantity).to_string(),
                tr(lang, Key::NoteValue).to_string(),
            ],
            rows: rows(n, lang)
                .into_iter()
                .map(|(a, b)| vec![NoteCell::text(a), NoteCell::text(b)])
                .collect(),
        }));
        if let Some(h) = &n.history {
            out.push(Block::Figure {
                list: history_plot(h, (480, 220), lang),
                caption: trf(lang, Key::NoteNewmarkFigure, &[&s.situation.to_string()]),
            });
        }
    }
    out
}
