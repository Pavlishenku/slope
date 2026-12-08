use slope::{Model, PoreCondition, ProbabilisticReport, Report, StagedReport, SurfaceGeometry};

use super::calc_form::{fields, get, SearchKind};
use super::crack::{
    crack_of, crack_text, crack_water, fields as crack_fields, get as crack_get, CrackMode,
};
use super::display::DisplayList;
use super::drawdown::{before_text as drawdown_before, procedure_label, stage_rows, stages};
use super::entity::Family;
use super::format::{format_number, format_quantity, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::journal::diagnostic_text;
use super::loads_table::{load_cell, LOAD_COLUMNS};
use super::results_view::{reinforcements_table, slices_table, Table, Value};
use super::svg;
use super::tables;
use super::view::{method_name, section_list, situation_label, ViewOptions};

#[derive(Clone, Debug, PartialEq)]
pub struct NoteCell {
    pub text: String,

    pub numeric: bool,

    pub verdict: Option<bool>,
}

impl NoteCell {
    pub fn text(t: impl Into<String>) -> NoteCell {
        NoteCell {
            text: t.into(),
            numeric: false,
            verdict: None,
        }
    }
    pub fn num(t: impl Into<String>) -> NoteCell {
        NoteCell {
            numeric: true,
            ..NoteCell::text(t)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoteTable {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<NoteCell>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Title(String),

    Meta(Vec<(String, String)>),

    Heading(String),

    SubHeading(String),
    Para(String),
    Table(NoteTable),

    Figure { list: DisplayList, caption: String },
}

pub struct NoteInput<'a> {
    pub model: &'a Model,

    pub report: Option<&'a Report>,

    pub staged: Option<&'a StagedReport>,

    pub probabilistic: Option<&'a ProbabilisticReport>,

    pub sections: Option<SectionsNote<'a>>,

    pub three_d: Option<(&'a super::project::Setting3d, Option<&'a slope::Report3d>)>,

    pub yield_design: Option<&'a slope::YieldDesignReport>,

    pub date: &'a str,

    pub file: Option<&'a str>,
    pub lang: Lang,
}

pub struct SectionsNote<'a> {
    pub title: &'a str,
    pub rows: Vec<super::sections::SectionRow>,
    pub report: Option<&'a slope::ProjectReport>,
}

pub fn pairs_table(rows: Vec<(String, String)>, lang: Lang) -> NoteTable {
    NoteTable {
        headers: vec![
            tr(lang, Key::NoteParameter).into(),
            tr(lang, Key::NoteValue).into(),
        ],
        rows: rows
            .into_iter()
            .map(|(a, b)| vec![NoteCell::text(a), NoteCell::num(b)])
            .collect(),
    }
}

pub fn note_table(t: &Table, lang: Lang) -> NoteTable {
    result_table(t, lang)
}

pub const FIGURE: (i32, i32) = (520, 300);

fn family_table(m: &Model, f: Family, lang: Lang) -> NoteTable {
    let cols = tables::columns(f);
    NoteTable {
        headers: cols.iter().map(|c| c.header(lang)).collect(),
        rows: (0..f.count(m))
            .map(|row| {
                cols.iter()
                    .map(|c| {
                        let t = tables::cell(m, f, row, *c, lang).text;
                        if c.is_numeric() {
                            NoteCell::num(t)
                        } else {
                            NoteCell::text(t)
                        }
                    })
                    .collect()
            })
            .collect(),
    }
}

fn result_table(t: &Table, lang: Lang) -> NoteTable {
    NoteTable {
        headers: t.headers.clone(),
        rows: t
            .rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| match v {
                        Value::Num(_) | Value::Int(_) => NoteCell::num(v.show(lang)),
                        _ => NoteCell::text(v.show(lang)),
                    })
                    .collect()
            })
            .collect(),
    }
}

pub fn verdict(fs: Option<f64>, required: f64, lang: Lang) -> (String, bool) {
    match fs {
        Some(f) if f >= required => (tr(lang, Key::NoteVerified).into(), true),
        Some(_) => (tr(lang, Key::NoteNotVerified).into(), false),
        None => (tr(lang, Key::NoteNoSurface).into(), false),
    }
}

pub fn note_blocks(input: &NoteInput) -> Vec<Block> {
    let (m, lang) = (input.model, input.lang);
    let n = |v: f64| format_number(v, lang);
    let mut out = Vec::new();
    let title = if m.title.trim().is_empty() {
        tr(lang, Key::NoteTitle).to_string()
    } else {
        trf(lang, Key::NoteTitleOf, &[m.title.trim()])
    };
    out.push(Block::Title(title));
    let mut meta = vec![(tr(lang, Key::NoteDate).to_string(), input.date.to_string())];
    if let Some(f) = input.file {
        meta.push((tr(lang, Key::NoteFile).to_string(), f.to_string()));
    }
    meta.push((
        tr(lang, Key::NoteProgram).to_string(),
        trf(lang, Key::NoteProgramValue, &[env!("CARGO_PKG_VERSION")]),
    ));
    if let Some(r) = input.report {
        meta.push((
            tr(lang, Key::NoteKernel).to_string(),
            format!("{} {}", r.provenance.kernel, r.provenance.version),
        ));
    }
    out.push(Block::Meta(meta));

    out.push(Block::Heading(tr(lang, Key::NoteSummary).into()));
    match input.report {
        None => out.push(Block::Para(tr(lang, Key::NoteNoResults).into())),
        Some(r) => {
            let mut t = NoteTable {
                headers: [
                    Key::ColSituation,
                    Key::ColMethod,
                    Key::ColFs,
                    Key::ColFsRequired,
                    Key::ColVerdict,
                ]
                .iter()
                .map(|k| tr(lang, *k).to_string())
                .collect(),
                rows: Vec::new(),
            };
            for s in &r.situations {
                let name = m
                    .situation(s.situation)
                    .map_or_else(|| s.name.clone(), |x| situation_label(x, lang));
                for mr in &s.methods {
                    let (v, ok) = verdict(mr.fs, mr.required, lang);
                    t.rows.push(vec![
                        NoteCell::text(format!("{} — {name}", s.situation)),
                        NoteCell::text(method_name(mr.method, lang)),
                        NoteCell::num(mr.fs.map_or_else(|| "—".into(), n)),
                        NoteCell::num(n(mr.required)),
                        NoteCell {
                            verdict: Some(ok),
                            ..NoteCell::text(v)
                        },
                    ]);
                }
            }
            out.push(Block::Table(t));
            out.push(Block::Para(tr(lang, Key::NoteSummaryNote).into()));
        }
    }

    out.push(Block::Heading(tr(lang, Key::NoteModel).into()));
    out.push(Block::Para(trf(
        lang,
        Key::NoteGammaW,
        &[&format_quantity(m.gamma_w, Unit::UnitWeight, lang)],
    )));
    let opts = ViewOptions {
        lang,
        show_grid: false,
        ..ViewOptions::default()
    };
    let (fig, _) = section_list(FIGURE.0, FIGURE.1, m, None, &opts);
    out.push(Block::Figure {
        list: fig,
        caption: tr(lang, Key::NoteFigSection).into(),
    });
    for f in [
        Family::Points,
        Family::Soils,
        Family::Regions,
        Family::WaterLines,
        Family::Reinforcements,
        Family::Situations,
    ] {
        out.push(Block::SubHeading(tr(lang, f.plural()).into()));
        if f.count(m) == 0 {
            out.push(Block::Para(tr(lang, Key::NoteNone).into()));
        } else {
            out.push(Block::Table(family_table(m, f, lang)));
        }
        if f == Family::Soils {
            for s in m.soils.iter().filter(|s| {
                !matches!(
                    s.strength,
                    slope::Strength::MohrCoulomb { .. } | slope::Strength::Undrained { .. }
                )
            }) {
                out.push(Block::Para(trf(
                    lang,
                    Key::NoteSoilLaw,
                    &[
                        &s.id.to_string(),
                        &s.name,
                        &super::strength_form::summary(&s.strength, lang),
                    ],
                )));
            }
        }
    }

    if !m.pore_grids.is_empty() {
        out.push(Block::SubHeading(tr(lang, Key::GridList).into()));
        for g in &m.pore_grids {
            use super::pore_grid::{cell, GridCol};
            out.push(Block::Para(trf(
                lang,
                Key::NoteGrid,
                &[
                    &super::pore_grid::grid_text(g),
                    super::pore_grid::quantity_label(g.quantity, lang),
                    &g.points.len().to_string(),
                ],
            )));
            out.push(Block::Table(NoteTable {
                headers: GridCol::ALL
                    .iter()
                    .map(|c| c.header(g.quantity, lang))
                    .collect(),
                rows: (0..g.points.len())
                    .map(|i| {
                        GridCol::ALL
                            .iter()
                            .map(|c| NoteCell::num(cell(g, i, *c, lang)))
                            .collect()
                    })
                    .collect(),
            }));
        }
    }

    for s in &m.situations {
        out.push(Block::SubHeading(trf(
            lang,
            Key::NoteSituationDetail,
            &[&s.id.to_string(), &situation_label(s, lang)],
        )));
        let water = match s.water.phreatic.and_then(|id| m.water_line(id)) {
            Some(w) => trf(lang, Key::NoteWaterLine, &[&w.id.to_string(), &w.name]),
            None => tr(lang, Key::NoteWaterNone).to_string(),
        };
        out.push(Block::Para(water));
        if let Some(g) = s.water.grid.and_then(|id| m.pore_grid(id)) {
            out.push(Block::Para(trf(
                lang,
                Key::NoteWaterGrid,
                &[&super::pore_grid::grid_text(g)],
            )));
        }
        for o in &s.water.soils {
            let soil = m
                .soil(o.soil)
                .map_or_else(|| o.soil.to_string(), |x| x.name.clone());
            let c = match &o.condition {
                PoreCondition::Dry => tr(lang, Key::TreeDry).to_string(),
                PoreCondition::Line { line } => trf(lang, Key::TreeWaterOn, &[&line.to_string()]),
                PoreCondition::Ru { ru } => format!("ru = {}", n(*ru)),
                PoreCondition::Grid { grid } => trf(lang, Key::TreeGridOn, &[&grid.to_string()]),
            };
            out.push(Block::Para(trf(lang, Key::NoteSoilWater, &[&soil, &c])));
        }
        if let Some(d) = &s.water.drawdown {
            let soils: Vec<String> = d
                .soils
                .iter()
                .map(|x| {
                    let name = m
                        .soil(x.soil)
                        .map_or_else(|| x.soil.to_string(), |y| y.name.clone());
                    trf(
                        lang,
                        Key::NoteDrawdownSoil,
                        &[
                            &name,
                            &format_quantity(x.c_r, Unit::Pressure, lang),
                            &format_quantity(x.phi_r, Unit::Angle, lang),
                        ],
                    )
                })
                .collect();
            let soils = if soils.is_empty() {
                tr(lang, Key::NoteNone).to_string()
            } else {
                soils.join(", ")
            };
            out.push(Block::Para(trf(
                lang,
                Key::NoteDrawdown,
                &[
                    procedure_label(d.procedure, lang),
                    &drawdown_before(m, s.id),
                    &soils,
                ],
            )));
        }
        if let Some(c) = s.seismic_code.as_deref() {
            let (kh, kv) = slope::seismic::coefficients(c);
            out.push(Block::Para(trf(
                lang,
                Key::NoteSeismicCode,
                &[
                    &n(c.ag),
                    &n(c.s),
                    &n(c.st),
                    &n(c.r),
                    &n(c.vertical_ratio),
                    &n(kh),
                    &n(kv),
                ],
            )));
        } else if let Some(q) = s.seismic {
            out.push(Block::Para(trf(
                lang,
                Key::NoteSeismic,
                &[&n(q.kh), &n(q.kv)],
            )));
        }
        if let Some(nm) = s.newmark.as_deref() {
            use super::situation_form::{newmark_fields, newmark_text, NewmarkField};
            let parts: Vec<String> = newmark_fields(nm)
                .into_iter()
                .filter(|f| *f != NewmarkField::Method)
                .map(|f| {
                    let t = newmark_text(nm, f, lang);
                    if f == NewmarkField::Motion || f == NewmarkField::Record {
                        t
                    } else {
                        format!("{} = {t}", f.label(lang))
                    }
                })
                .collect();
            out.push(Block::Para(trf(
                lang,
                Key::NoteNewmarkInput,
                &[method_name(nm.method, lang), &parts.join(", ")],
            )));
        }
        let f = &s.factors;
        out.push(Block::Table(NoteTable {
            headers: vec![
                tr(lang, Key::ColFactorSet).into(),
                "γc′".into(),
                "γφ′".into(),
                "γcu".into(),
                "γγ".into(),
                "γG".into(),
                "γQ".into(),
                "γR".into(),
                tr(lang, Key::NoteGammaReinf).into(),
                tr(lang, Key::ColFsRequired).into(),
            ],
            rows: vec![std::iter::once(NoteCell::text(f.name.clone()))
                .chain(
                    [
                        f.gamma_c,
                        f.gamma_phi,
                        f.gamma_cu,
                        f.gamma_gamma,
                        f.gamma_g,
                        f.gamma_q,
                        f.gamma_r,
                        f.gamma_reinforcement,
                        f.required,
                    ]
                    .iter()
                    .map(|v| NoteCell::num(n(*v))),
                )
                .collect()],
        }));
        if s.loads.is_empty() {
            out.push(Block::Para(tr(lang, Key::NoteNoLoad).into()));
        } else {
            out.push(Block::Table(NoteTable {
                headers: LOAD_COLUMNS.iter().map(|c| c.header(lang)).collect(),
                rows: s
                    .loads
                    .iter()
                    .enumerate()
                    .map(|(i, l)| {
                        LOAD_COLUMNS
                            .iter()
                            .map(|c| {
                                let t = load_cell(l, i, *c, lang).text;
                                if c.is_numeric() {
                                    NoteCell::num(t)
                                } else {
                                    NoteCell::text(t)
                                }
                            })
                            .collect()
                    })
                    .collect(),
            }));
        }
        if !s.inactive_reinforcements.is_empty() {
            let ids: Vec<String> = s
                .inactive_reinforcements
                .iter()
                .map(u32::to_string)
                .collect();
            out.push(Block::Para(trf(
                lang,
                Key::NoteInactive,
                &[&ids.join(", ")],
            )));
        }
    }

    out.push(Block::Heading(tr(lang, Key::NoteSettings).into()));
    let c = &m.calculation;
    let methods: Vec<&str> = c.methods.iter().map(|x| method_name(*x, lang)).collect();
    let mut rows = vec![
        (tr(lang, Key::CalcMethods).to_string(), methods.join(", ")),
        (
            tr(lang, Key::CalcSearch).to_string(),
            SearchKind::of(&c.search).label(lang).to_string(),
        ),
    ];
    for f in fields(c) {
        rows.push((f.label(lang), get(c, f, lang)));
    }
    let mut crack = CrackMode::of(m).label(lang).to_string();
    for f in crack_fields(m) {
        crack.push_str(&format!(", {} = {}", f.label(lang), crack_get(m, f, lang)));
    }
    rows.push((tr(lang, Key::CrackHeading).to_string(), crack));
    rows.push((
        tr(lang, Key::CalcFunction).to_string(),
        tr(
            lang,
            match c.slices.function {
                slope::InterSliceFunction::Constant => Key::FnConstant,
                slope::InterSliceFunction::HalfSine => Key::FnHalfSine,
            },
        )
        .to_string(),
    ));
    out.push(Block::Table(NoteTable {
        headers: vec![
            tr(lang, Key::NoteParameter).into(),
            tr(lang, Key::NoteValue).into(),
        ],
        rows: rows
            .into_iter()
            .map(|(a, b)| vec![NoteCell::text(a), NoteCell::text(b)])
            .collect(),
    }));

    if let Some(r) = input.report {
        out.push(Block::Heading(tr(lang, Key::NoteResults).into()));
        for s in &r.situations {
            let sit = m.situation(s.situation);
            let name = sit.map_or_else(|| s.name.clone(), |x| situation_label(x, lang));
            for mr in &s.methods {
                let (v, _) = verdict(mr.fs, mr.required, lang);
                let fs = mr.fs.map_or_else(|| "—".into(), n);
                out.push(Block::SubHeading(trf(
                    lang,
                    Key::NoteMethodHeading,
                    &[
                        &name,
                        method_name(mr.method, lang),
                        &fs,
                        &n(mr.required),
                        &v,
                    ],
                )));
                out.push(Block::Para(trf(
                    lang,
                    Key::NoteSurfaceCount,
                    &[
                        &mr.trials.len().to_string(),
                        &mr.n_valid.to_string(),
                        &mr.n_failed.to_string(),
                    ],
                )));
                let Some(cr) = &mr.critical else {
                    out.push(Block::Para(tr(lang, Key::NoCriticalSurface).into()));
                    continue;
                };
                let mut rows: Vec<(String, String)> = Vec::new();
                match &cr.surface {
                    SurfaceGeometry::Circle { xc, zc, r } => {
                        rows.push((
                            tr(lang, Key::NoteCentre).into(),
                            format!("({} ; {}) m", n(*xc), n(*zc)),
                        ));
                        rows.push((tr(lang, Key::NoteRadius).into(), format!("{} m", n(*r))));
                    }
                    SurfaceGeometry::Polyline { points } => {
                        rows.push((
                            tr(lang, Key::NoteVertices).into(),
                            tables::format_pairs(points, lang),
                        ));
                    }
                }
                let pt = |p: (f64, f64)| format!("({} ; {}) m", n(p.0), n(p.1));
                rows.push((tr(lang, Key::NoteEntry).into(), pt(cr.entry)));
                rows.push((tr(lang, Key::NoteExit).into(), pt(cr.exit)));
                rows.push((tr(lang, Key::NoteFs).into(), n(cr.fs)));
                rows.push((tr(lang, Key::NoteFsRaw).into(), n(cr.fs_raw)));
                rows.push((
                    tr(lang, Key::NoteIterations).into(),
                    cr.iterations.to_string(),
                ));
                if let Some(l) = cr.lambda {
                    rows.push(("λ".into(), n(l)));
                }
                rows.push((
                    tr(lang, Key::NoteWeight).into(),
                    format_quantity(cr.weight, Unit::LineForce, lang),
                ));
                rows.push((tr(lang, Key::NoteArea).into(), format!("{} m²", n(cr.area))));
                if let Some(c) = crack_of(cr) {
                    rows.push((
                        tr(lang, Key::CrackHeading).into(),
                        crack_text(&c, crack_water(r, s.situation, mr.method), lang),
                    ));
                }
                if let Some(pt) = cr.perturbation {
                    rows.push((
                        tr(lang, Key::ResPerturbation).into(),
                        trf(
                            lang,
                            Key::ResPerturbationValues,
                            &[&n(pt.lambda), &n(pt.mu)],
                        ),
                    ));
                }
                if let Some(st) = stages(r, s.situation, mr.method) {
                    rows.extend(stage_rows(&st, lang));
                }
                out.push(Block::Table(NoteTable {
                    headers: vec![
                        tr(lang, Key::NoteParameter).into(),
                        tr(lang, Key::NoteValue).into(),
                    ],
                    rows: rows
                        .into_iter()
                        .map(|(a, b)| vec![NoteCell::text(a), NoteCell::num(b)])
                        .collect(),
                }));
                let opts = ViewOptions {
                    lang,
                    situation: Some(s.situation),
                    show_trials: false,
                    crack_water: crack_water(r, s.situation, mr.method),
                    ..ViewOptions::default()
                };
                let (fig, _) = section_list(FIGURE.0, FIGURE.1, m, Some(mr), &opts);
                out.push(Block::Figure {
                    list: fig,
                    caption: trf(
                        lang,
                        Key::NoteFigCritical,
                        &[&name, method_name(mr.method, lang)],
                    ),
                });
                out.push(Block::Para(tr(lang, Key::NoteSlices).into()));
                out.push(Block::Table(result_table(&slices_table(mr, lang), lang)));
                if !cr.reinforcements.is_empty() {
                    out.push(Block::Para(tr(lang, Key::NoteReinforcementForces).into()));
                    out.push(Block::Table(result_table(
                        &reinforcements_table(m, mr, lang),
                        lang,
                    )));
                }
            }
        }
    }

    if m.phasing.is_some() {
        out.extend(super::phasing::note_blocks(m, input.staged, lang));
    }
    if m.probabilistic.is_some() {
        out.extend(super::proba::note_blocks(m, input.probabilistic, lang));
    }

    if let Some(r) = input.report {
        out.extend(super::newmark_view::note_blocks(r, lang));
    }

    if let Some(s) = &input.sections {
        out.extend(super::sections::note_blocks(s, lang));
    }
    if let Some((t, r)) = input.three_d {
        out.extend(super::three_d_form::note_blocks(m, t, r, lang));
    }
    if m.yield_design.is_some() {
        out.extend(super::yield_form::note_blocks(m, input.yield_design, lang));
    }

    out.push(Block::Heading(tr(lang, Key::NoteDiagnostics).into()));
    let mut diags = slope::validate(m);
    let mut extra: Vec<&slope::Diagnostic> = Vec::new();
    if let Some(r) = input.report {
        extra.extend(&r.diagnostics);
    }
    if let Some(r) = input.staged {
        extra.extend(&r.diagnostics);
    }
    if let Some(r) = input.probabilistic {
        extra.extend(&r.diagnostics);
    }
    if let Some(r) = input.yield_design {
        extra.extend(&r.diagnostics);
    }
    for d in extra {
        if !diags.contains(d) {
            diags.push(d.clone());
        }
    }
    if diags.is_empty() {
        out.push(Block::Para(tr(lang, Key::JournalDiagOk).into()));
    } else {
        out.push(Block::Table(NoteTable {
            headers: vec![
                tr(lang, Key::NoteLevel).into(),
                tr(lang, Key::NoteCode).into(),
                tr(lang, Key::NoteMessage).into(),
            ],
            rows: diags
                .iter()
                .map(|d| {
                    let level = match d.level {
                        slope::Level::Error => Key::LevelError,
                        slope::Level::Warning => Key::LevelWarning,
                        slope::Level::Info => Key::LevelInfo,
                    };
                    vec![
                        NoteCell::text(tr(lang, level)),
                        NoteCell::text(d.code.clone()),
                        NoteCell::text(diagnostic_text(d, lang)),
                    ]
                })
                .collect(),
        }));
    }

    out.push(Block::Heading(tr(lang, Key::NoteProvenance).into()));
    out.push(Block::Para(tr(lang, Key::NoteProvenanceText).into()));
    if let Some(r) = input.report {
        out.push(Block::Para(trf(
            lang,
            Key::NoteKernelLine,
            &[&r.provenance.kernel, &r.provenance.version],
        )));
        for refe in &r.provenance.references {
            out.push(Block::Para(format!("• {refe}")));
        }
    }
    out
}

const STYLE: &str = "body{font-family:'DejaVu Sans',Verdana,sans-serif;font-size:10pt;color:#1b1f24;max-width:60em;margin:2em auto;padding:0 1em}\
h1{font-size:18pt;border-bottom:2px solid #30363d;padding-bottom:.2em}\
h2{font-size:13pt;margin-top:1.6em;border-bottom:1px solid #8b949e}\
h3{font-size:11pt;margin-top:1.2em}\
table{border-collapse:collapse;margin:.4em 0 .8em}\
th,td{border:1px solid #8b949e;padding:.15em .5em;vertical-align:top}\
th{background:#e6e9ee;text-align:left}\
td.n{text-align:right;font-variant-numeric:tabular-nums}\
td.ok{color:#1a7f37;font-weight:bold}td.ko{color:#bc4c00;font-weight:bold}\
dl.meta{display:grid;grid-template-columns:max-content auto;gap:.1em 1em}dl.meta dt{color:#57606a}dl.meta dd{margin:0}\
figure{margin:.6em 0}figure svg{width:100%;height:auto;border:1px solid #30363d}figcaption{font-style:italic;color:#57606a}\
@media print{body{margin:0;max-width:none}h2{page-break-after:avoid}figure,table{page-break-inside:avoid}}";

pub fn note_html(blocks: &[Block], lang: Lang) -> String {
    let e = svg::escape;
    let mut s = String::new();
    s.push_str("<!DOCTYPE html>\n");
    s.push_str(&format!(
        "<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\"/>\n",
        lang.code()
    ));
    let title = blocks
        .iter()
        .find_map(|b| match b {
            Block::Title(t) => Some(t.as_str()),
            _ => None,
        })
        .unwrap_or("");
    s.push_str(&format!(
        "<title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n",
        e(title)
    ));
    let (mut h2, mut h3, mut fig) = (0, 0, 0);
    for b in blocks {
        match b {
            Block::Title(t) => s.push_str(&format!("<h1>{}</h1>\n", e(t))),
            Block::Meta(kv) => {
                s.push_str("<dl class=\"meta\">\n");
                for (k, v) in kv {
                    s.push_str(&format!("<dt>{}</dt><dd>{}</dd>\n", e(k), e(v)));
                }
                s.push_str("</dl>\n");
            }
            Block::Heading(t) => {
                h2 += 1;
                h3 = 0;
                s.push_str(&format!("<h2>{h2}. {}</h2>\n", e(t)));
            }
            Block::SubHeading(t) => {
                h3 += 1;
                s.push_str(&format!("<h3>{h2}.{h3}. {}</h3>\n", e(t)));
            }
            Block::Para(t) => s.push_str(&format!("<p>{}</p>\n", e(t))),
            Block::Table(t) => {
                s.push_str("<table>\n<thead><tr>");
                for h in &t.headers {
                    s.push_str(&format!("<th>{}</th>", e(h)));
                }
                s.push_str("</tr></thead>\n<tbody>\n");
                for r in &t.rows {
                    s.push_str("<tr>");
                    for c in r {
                        let class = match (c.verdict, c.numeric) {
                            (Some(true), _) => " class=\"ok\"",
                            (Some(false), _) => " class=\"ko\"",
                            (None, true) => " class=\"n\"",
                            _ => "",
                        };
                        s.push_str(&format!("<td{class}>{}</td>", e(&c.text)));
                    }
                    s.push_str("</tr>\n");
                }
                s.push_str("</tbody>\n</table>\n");
            }
            Block::Figure { list, caption } => {
                fig += 1;
                s.push_str("<figure>\n");
                s.push_str(&format!(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" font-family=\"DejaVu Sans, Verdana, sans-serif\">\n",
                    list.width, list.height
                ));
                s.push_str(&svg::body(list));
                s.push_str("</svg>\n");
                s.push_str(&format!(
                    "<figcaption>{}</figcaption>\n</figure>\n",
                    e(&trf(lang, Key::NoteFigure, &[&fig.to_string(), caption]))
                ));
            }
        }
    }
    s.push_str("</body>\n</html>\n");
    s
}
