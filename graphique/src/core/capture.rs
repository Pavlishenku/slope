use std::path::PathBuf;

use slope::{MethodResult, Model};

use super::crack::crack_water;
use super::edit::Tool;
use super::examples::{example, example_study};
use super::export::{export, ExportInput, ExportKind};
use super::i18n::{trf, Key, Lang};
use super::note::SectionsNote;
use super::palette::BG_BOTTOM;
use super::project::Project;
use super::raster::Canvas;
use super::sections::section_rows;
use super::synthetic::synthetic_result;
use super::view::{render_section, ViewOptions};
use super::welcome::render_welcome;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    None,
    File(PathBuf),
    Example(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CaptureArgs {
    pub out: PathBuf,
    pub source: Source,

    pub synthetic: bool,

    pub size: (i32, i32),

    pub pixel: i32,
    pub lang: Lang,
    pub situation: Option<u32>,
    pub trials: bool,

    pub run: bool,
}

pub const DEFAULT_SIZE: (i32, i32) = (960, 640);

pub fn parse_args(args: &[String]) -> Result<Option<CaptureArgs>, String> {
    let lang = args
        .windows(2)
        .find(|w| w[0] == "--lang")
        .and_then(|w| Lang::from_code(&w[1]))
        .unwrap_or_default();
    let bad = |a: &str| trf(lang, Key::CliBadArgument, &[a]);
    let mut out = None;
    let mut c = CaptureArgs {
        out: PathBuf::new(),
        source: Source::None,
        synthetic: false,
        size: DEFAULT_SIZE,
        pixel: 2,
        lang,
        situation: None,
        trials: false,
        run: false,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| bad(a));
        match a.as_str() {
            "--capture" => out = Some(PathBuf::from(value()?)),
            "--model" => c.source = Source::File(PathBuf::from(value()?)),
            "--example" => {
                let v = value()?;
                c.source = Source::Example(v.parse().map_err(|_| bad(&v))?);
            }
            "--synthetic" => c.synthetic = true,
            "--trials" => c.trials = true,
            "--run" => c.run = true,
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once(['x', 'X']).ok_or_else(|| bad(&v))?;
                let (w, h) = (w.parse::<i32>(), h.parse::<i32>());
                match (w, h) {
                    (Ok(w), Ok(h)) if w >= 16 && h >= 16 && w <= 8192 && h <= 8192 => {
                        c.size = (w, h)
                    }
                    _ => return Err(bad(&v)),
                }
            }
            "--pixel" => {
                let v = value()?;
                c.pixel = match v.parse::<i32>() {
                    Ok(p) if (1..=4).contains(&p) => p,
                    _ => return Err(bad(&v)),
                };
            }
            "--lang" => {
                let v = value()?;
                c.lang = Lang::from_code(&v).ok_or_else(|| bad(&v))?;
            }
            "--situation" => {
                let v = value()?;
                c.situation = Some(v.parse().map_err(|_| bad(&v))?);
            }
            "--sharp" => return Err(trf(lang, Key::CliSharpCapture, &[])),
            other => return Err(bad(other)),
        }
    }
    Ok(out.map(|o| CaptureArgs { out: o, ..c }))
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportArgs {
    pub out: PathBuf,
    pub kind: ExportKind,
    pub source: Source,
    pub lang: Lang,
    pub situation: Option<u32>,

    pub run: bool,

    pub size: (i32, i32),
}

pub fn parse_export_args(args: &[String]) -> Result<Option<ExportArgs>, String> {
    let lang = args
        .windows(2)
        .find(|w| w[0] == "--lang")
        .and_then(|w| Lang::from_code(&w[1]))
        .unwrap_or_default();
    let bad = |a: &str| trf(lang, Key::CliBadArgument, &[a]);
    let mut out: Option<PathBuf> = None;
    let mut e = ExportArgs {
        out: PathBuf::new(),
        kind: ExportKind::Svg,
        source: Source::Example(1),
        lang,
        situation: None,
        run: true,
        size: (640, 400),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| bad(a));
        match a.as_str() {
            "--export" => out = Some(PathBuf::from(value()?)),
            "--model" => e.source = Source::File(PathBuf::from(value()?)),
            "--example" => {
                let v = value()?;
                e.source = Source::Example(v.parse().map_err(|_| bad(&v))?);
            }
            "--no-run" => e.run = false,
            "--lang" => {
                let v = value()?;
                e.lang = Lang::from_code(&v).ok_or_else(|| bad(&v))?;
            }
            "--situation" => {
                let v = value()?;
                e.situation = Some(v.parse().map_err(|_| bad(&v))?);
            }
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once(['x', 'X']).ok_or_else(|| bad(&v))?;
                match (w.parse::<i32>(), h.parse::<i32>()) {
                    (Ok(w), Ok(h)) if (16..=8192).contains(&w) && (16..=8192).contains(&h) => {
                        e.size = (w, h)
                    }
                    _ => return Err(bad(&v)),
                }
            }
            other => return Err(bad(other)),
        }
    }
    let Some(out) = out else {
        return Ok(None);
    };
    let name = out.display().to_string();
    e.kind = ExportKind::of_path(&name).ok_or_else(|| trf(lang, Key::CliExportFormat, &[&name]))?;
    Ok(Some(ExportArgs { out, ..e }))
}

pub fn run_export(args: &ExportArgs, date: &str) -> Result<String, String> {
    let lang = args.lang;

    let project = match &args.source {
        Source::File(p) => Project::open(p, lang)?,
        Source::Example(n) => {
            let (state, kind) =
                example_study(*n).ok_or_else(|| trf(lang, Key::CliNoExample, &[&n.to_string()]))?;
            Project::from_state(state, kind)
        }
        Source::None => return Err(trf(lang, Key::CliBadArgument, &["--export"])),
    };
    let model = project.model().clone();
    let report = if args.run {
        let r = slope::analyze(&model, &slope::Request::default(), &slope::Hooks::default())
            .map_err(|e| trf(lang, Key::CliAnalysisError, &[&e.to_string()]))?;
        Some(r)
    } else {
        None
    };

    let note = matches!(args.kind, ExportKind::NoteHtml | ExportKind::NotePdf);
    let fail = |e: slope::Error| trf(lang, Key::CliAnalysisError, &[&e.to_string()]);
    let (req, hooks) = (slope::Request::default(), slope::Hooks::default());
    let staged = match &model.phasing {
        Some(_) if args.run && note => {
            Some(slope::analyze_staged(&model, &req, &hooks).map_err(fail)?)
        }
        _ => None,
    };
    let probabilistic = match &model.probabilistic {
        Some(_) if args.run && note => {
            Some(slope::analyze_probabilistic(&model, &req, &hooks).map_err(fail)?)
        }
        _ => None,
    };
    let yield_design = match &model.yield_design {
        Some(_) if args.run && note => {
            Some(slope::analyze_yield_design(&model, &req, &hooks).map_err(fail)?)
        }
        _ => None,
    };
    let sections_report = match project.is_project() {
        true if args.run && note => {
            Some(slope::analyze_sections(project.study(), &req, &hooks).map_err(fail)?)
        }
        _ => None,
    };
    let report_3d = match project.slope3d() {
        Some(p) if args.run && note => Some(slope::analyze_3d(&p, &req, &hooks).map_err(fail)?),
        _ => None,
    };
    let section_title = project.study().title.clone();
    let situation = args
        .situation
        .or_else(|| model.situations.first().map(|s| s.id));
    let result = report.as_ref().and_then(|r| {
        r.situations
            .iter()
            .find(|s| Some(s.situation) == situation)
            .and_then(|s| s.methods.first())
    });
    let file = match &args.source {
        Source::File(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()),
        _ => None,
    };
    let input = ExportInput {
        model: &model,
        report: report.as_ref(),
        staged: staged.as_ref(),
        probabilistic: probabilistic.as_ref(),
        sections: project.is_project().then(|| SectionsNote {
            title: &section_title,
            rows: section_rows(&project, lang),
            report: sections_report.as_ref(),
        }),
        three_d: project.setting_3d().map(|t| (t, report_3d.as_ref())),
        yield_design: yield_design.as_ref(),
        result,
        view: ViewOptions {
            lang,
            situation,
            crack_water: match (report.as_ref(), situation, result) {
                (Some(r), Some(s), Some(mr)) => crack_water(r, s, mr.method),
                _ => None,
            },
            ..ViewOptions::default()
        },
        size: args.size,
        date,
        file: file.as_deref(),
        lang,
    };
    let bytes = export(args.kind, &input);
    let name = args.out.display().to_string();
    std::fs::write(&args.out, &bytes)
        .map_err(|e| trf(lang, Key::CliWriteError, &[&name, &e.to_string()]))?;
    Ok(trf(
        lang,
        Key::CliExportWritten,
        &[&name, &bytes.len().to_string()],
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowTab {
    Journal,
    Tables,
    Results,
    Phasing,
    Probabilistic,
    Grids,
    Sections,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowView {
    #[default]
    Section,
    Axonometric,
    Plan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowRight {
    #[default]
    Results,
    Calculation,
    Stages,
    Reliability,
    ThreeD,
    Yield,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowArgs {
    pub file: Option<PathBuf>,
    pub example: Option<u32>,
    pub capture: Option<PathBuf>,
    pub run: bool,
    pub lang: Option<Lang>,

    pub size: (i32, i32),

    pub scale: Option<u8>,

    pub sharp: bool,
    pub tab: Option<WindowTab>,

    pub select: Option<(String, u32)>,

    pub draw: Option<(Tool, Vec<(f64, f64)>)>,

    pub right: WindowRight,

    pub run_stages: bool,

    pub run_proba: bool,

    pub stage: Option<u32>,

    pub situation: Option<u32>,

    pub run_sections: bool,

    pub run_3d: bool,

    pub run_yield: bool,

    pub section: Option<usize>,

    pub view: WindowView,

    pub view3d_angle: Option<(f64, f64)>,
}

pub const WINDOW_SIZE: (i32, i32) = (1400, 860);

pub fn parse_draw(v: &str) -> Option<(Tool, Vec<(f64, f64)>)> {
    let (tool, pts) = v.split_once(':')?;
    let tool = match tool {
        "point" => Tool::Point,
        "region" => Tool::Region,
        "water" => Tool::Water,
        "load" => Tool::Load,
        "reinforcement" => Tool::Reinforcement,
        _ => return None,
    };
    let pts = pts
        .split(';')
        .map(|p| {
            let (x, z) = p.split_once(',')?;
            Some((x.trim().parse().ok()?, z.trim().parse().ok()?))
        })
        .collect::<Option<Vec<(f64, f64)>>>()?;
    (!pts.is_empty()).then_some((tool, pts))
}

pub fn parse_window_args(args: &[String]) -> Result<WindowArgs, String> {
    let lang = args
        .windows(2)
        .find(|w| w[0] == "--lang")
        .and_then(|w| Lang::from_code(&w[1]))
        .unwrap_or_default();
    let bad = |a: &str| trf(lang, Key::CliBadArgument, &[a]);
    let mut w = WindowArgs {
        file: None,
        example: None,
        capture: None,
        run: false,
        lang: None,
        size: WINDOW_SIZE,
        scale: None,
        sharp: false,
        tab: None,
        select: None,
        draw: None,
        right: WindowRight::Results,
        run_stages: false,
        run_proba: false,
        stage: None,
        situation: None,
        run_sections: false,
        run_3d: false,
        run_yield: false,
        section: None,
        view: WindowView::Section,
        view3d_angle: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| bad(a));
        match a.as_str() {
            "--capture-window" => w.capture = Some(PathBuf::from(value()?)),
            "--example" => {
                let v = value()?;
                w.example = Some(v.parse().map_err(|_| bad(&v))?);
            }
            "--model" => w.file = Some(PathBuf::from(value()?)),
            "--run" => w.run = true,
            "--run-stages" => w.run_stages = true,
            "--run-proba" => w.run_proba = true,
            "--run-sections" => w.run_sections = true,
            "--run-3d" => w.run_3d = true,
            "--run-yield" => w.run_yield = true,
            "--section" => {
                let v = value()?;
                w.section = Some(match v.parse::<usize>() {
                    Ok(n) if n >= 1 => n,
                    _ => return Err(bad(&v)),
                });
            }
            "--view" => {
                let v = value()?;
                w.view = match v.as_str() {
                    "section" => WindowView::Section,
                    "3d" => WindowView::Axonometric,
                    "plan" => WindowView::Plan,
                    _ => return Err(bad(&v)),
                };
            }
            "--view3d-angle" => {
                let v = value()?;
                let (a, e) = v.split_once(',').ok_or_else(|| bad(&v))?;
                match (a.trim().parse::<f64>(), e.trim().parse::<f64>()) {
                    (Ok(a), Ok(e)) if a.is_finite() && (0.0..=89.0).contains(&e) => {
                        w.view3d_angle = Some((a, e))
                    }
                    _ => return Err(bad(&v)),
                }
            }
            "--situation" => {
                let v = value()?;
                w.situation = Some(v.parse().map_err(|_| bad(&v))?);
            }
            "--stage" => {
                let v = value()?;
                w.stage = Some(v.parse().map_err(|_| bad(&v))?);
            }
            "--lang" => {
                let v = value()?;
                w.lang = Some(Lang::from_code(&v).ok_or_else(|| bad(&v))?);
            }
            "--sharp" => w.sharp = true,
            "--size" => {
                let v = value()?;
                let (a, b) = v.split_once(['x', 'X']).ok_or_else(|| bad(&v))?;
                match (a.parse::<i32>(), b.parse::<i32>()) {
                    (Ok(x), Ok(y)) if (320..=8192).contains(&x) && (240..=8192).contains(&y) => {
                        w.size = (x, y)
                    }
                    _ => return Err(bad(&v)),
                }
            }
            "--ui-scale" => {
                let v = value()?;
                w.scale = match v.parse::<u8>() {
                    Ok(n @ 1..=2) => Some(n),
                    _ => return Err(bad(&v)),
                };
            }
            "--tab" => {
                let v = value()?;
                w.tab = Some(match v.as_str() {
                    "journal" => WindowTab::Journal,
                    "tables" => WindowTab::Tables,
                    "results" => WindowTab::Results,
                    "phasing" => WindowTab::Phasing,
                    "proba" => WindowTab::Probabilistic,
                    "grids" => WindowTab::Grids,
                    "sections" => WindowTab::Sections,
                    _ => return Err(bad(&v)),
                });
            }
            "--right" => {
                let v = value()?;
                w.right = match v.as_str() {
                    "calc" => WindowRight::Calculation,
                    "results" => WindowRight::Results,
                    "stages" => WindowRight::Stages,
                    "proba" => WindowRight::Reliability,
                    "3d" => WindowRight::ThreeD,
                    "yield" => WindowRight::Yield,
                    _ => return Err(bad(&v)),
                };
            }
            "--draw" => {
                let v = value()?;
                w.draw = Some(parse_draw(&v).ok_or_else(|| bad(&v))?);
            }
            "--select" => {
                let v = value()?;
                let (k, id) = v.split_once(':').ok_or_else(|| bad(&v))?;
                let id = id.parse::<u32>().map_err(|_| bad(&v))?;
                w.select = Some((k.to_string(), id));
            }
            other if !other.starts_with("--") && w.file.is_none() => {
                w.file = Some(PathBuf::from(other))
            }
            other => return Err(bad(other)),
        }
    }
    Ok(w)
}

pub fn art_size((w, h): (i32, i32), pixel: i32) -> (i32, i32) {
    let p = pixel.max(1);
    ((w + p - 1) / p, (h + p - 1) / p)
}

pub fn load_model(source: &Source, lang: Lang) -> Result<Option<Model>, String> {
    match source {
        Source::None => Ok(None),
        Source::Example(n) => example(*n)
            .map(Some)
            .ok_or_else(|| trf(lang, Key::CliNoExample, &[&n.to_string()])),
        Source::File(p) => {
            let name = p.display().to_string();
            let text = std::fs::read_to_string(p)
                .map_err(|e| trf(lang, Key::CliReadError, &[&name, &e.to_string()]))?;
            Model::from_json(&text)
                .map(Some)
                .map_err(|e| trf(lang, Key::CliReadError, &[&name, &e.to_string()]))
        }
    }
}

pub fn render_capture(
    model: Option<&Model>,
    result: Option<&MethodResult>,
    args: &CaptureArgs,
) -> Canvas {
    render_capture_with(model, result, None, args)
}

pub fn render_capture_with(
    model: Option<&Model>,
    result: Option<&MethodResult>,
    crack_water: Option<f64>,
    args: &CaptureArgs,
) -> Canvas {
    let (w, h) = art_size(args.size, args.pixel);
    let art = match model {
        None => render_welcome(w, h, args.lang),
        Some(m) => {
            let opts = ViewOptions {
                lang: args.lang,
                situation: args.situation,
                show_trials: args.trials,
                crack_water,
                ..ViewOptions::default()
            };
            render_section(w, h, m, result, &opts).0
        }
    };
    art.upscale(args.pixel)
        .crop(args.size.0, args.size.1, BG_BOTTOM)
}

pub fn run_capture(args: &CaptureArgs) -> Result<String, String> {
    let model = load_model(&args.source, args.lang)?;
    let report = match (&model, args.run) {
        (Some(m), true) => Some(
            slope::analyze(m, &slope::Request::default(), &slope::Hooks::default())
                .map_err(|e| trf(args.lang, Key::CliAnalysisError, &[&e.to_string()]))?,
        ),
        _ => None,
    };
    let situation = args
        .situation
        .or_else(|| model.as_ref()?.situations.first().map(|s| s.id));
    let computed = report.as_ref().and_then(|r| {
        r.situations
            .iter()
            .find(|s| Some(s.situation) == situation)
            .and_then(|s| s.methods.first())
    });
    let result = match (&model, args.synthetic) {
        (Some(m), true) => Some(synthetic_result(m)),
        _ => computed.cloned(),
    };
    let water = match (report.as_ref(), situation, computed) {
        (Some(r), Some(s), Some(mr)) => crack_water(r, s, mr.method),
        _ => None,
    };
    let img = render_capture_with(model.as_ref(), result.as_ref(), water, args);
    let name = args.out.display().to_string();
    img.to_png(&args.out)
        .map_err(|e| trf(args.lang, Key::CliWriteError, &[&name, &e.to_string()]))?;
    Ok(trf(
        args.lang,
        Key::CliWritten,
        &[&name, &img.width().to_string(), &img.height().to_string()],
    ))
}
