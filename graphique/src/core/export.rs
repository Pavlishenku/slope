use slope::{MethodResult, Model, ProbabilisticReport, Report, StagedReport};

use super::dxf::section_dxf;
use super::i18n::Lang;
use super::note::{note_blocks, note_html, NoteInput};
use super::pdf::note_pdf;
use super::svg::to_svg;
use super::view::{section_list, ViewOptions};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExportKind {
    Svg,
    Dxf,
    NoteHtml,
    NotePdf,
}

impl ExportKind {
    pub const ALL: [ExportKind; 4] = [
        ExportKind::Svg,
        ExportKind::Dxf,
        ExportKind::NoteHtml,
        ExportKind::NotePdf,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            ExportKind::Svg => "svg",
            ExportKind::Dxf => "dxf",
            ExportKind::NoteHtml => "html",
            ExportKind::NotePdf => "pdf",
        }
    }

    pub fn of_path(name: &str) -> Option<ExportKind> {
        let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
        match ext.as_str() {
            "svg" => Some(ExportKind::Svg),
            "dxf" => Some(ExportKind::Dxf),
            "html" | "htm" => Some(ExportKind::NoteHtml),
            "pdf" => Some(ExportKind::NotePdf),
            _ => None,
        }
    }
}

pub struct ExportInput<'a> {
    pub model: &'a Model,

    pub report: Option<&'a Report>,

    pub staged: Option<&'a StagedReport>,

    pub probabilistic: Option<&'a ProbabilisticReport>,

    pub sections: Option<super::note::SectionsNote<'a>>,

    pub three_d: Option<(&'a super::project::Setting3d, Option<&'a slope::Report3d>)>,

    pub yield_design: Option<&'a slope::YieldDesignReport>,

    pub result: Option<&'a MethodResult>,

    pub view: ViewOptions,

    pub size: (i32, i32),

    pub date: &'a str,

    pub file: Option<&'a str>,
    pub lang: Lang,
}

pub const SVG_UNIT: f64 = 2.0;

pub fn export(kind: ExportKind, input: &ExportInput) -> Vec<u8> {
    let note = || {
        note_blocks(&NoteInput {
            model: input.model,
            report: input.report,
            staged: input.staged,
            probabilistic: input.probabilistic,
            sections: input.sections.as_ref().map(|s| super::note::SectionsNote {
                title: s.title,
                rows: s.rows.clone(),
                report: s.report,
            }),
            three_d: input.three_d,
            yield_design: input.yield_design,
            date: input.date,
            file: input.file,
            lang: input.lang,
        })
    };
    match kind {
        ExportKind::Svg => {
            let opts = ViewOptions {
                selection: Vec::new(),
                ..input.view.clone()
            };
            let (w, h) = input.size;
            let (list, _) = section_list(w.max(16), h.max(16), input.model, input.result, &opts);
            to_svg(&list, SVG_UNIT).into_bytes()
        }
        ExportKind::Dxf => {
            let m = input.model;
            let situation = input
                .view
                .situation
                .and_then(|id| m.situation(id))
                .or_else(|| m.situations.first());
            section_dxf(m, situation, input.result, input.lang).into_bytes()
        }
        ExportKind::NoteHtml => note_html(&note(), input.lang).into_bytes(),
        ExportKind::NotePdf => note_pdf(&note(), input.lang),
    }
}

pub fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, (rem / 3600) as u32, (rem % 3600 / 60) as u32)
}

pub fn format_date((y, mo, d, h, mi): (i64, u32, u32, u32, u32), lang: Lang) -> String {
    match lang {
        Lang::Fr => format!("{d:02}/{mo:02}/{y} {h:02}:{mi:02}"),
        Lang::En => format!("{y}-{mo:02}-{d:02} {h:02}:{mi:02}"),
    }
}
