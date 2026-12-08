use super::edit::Tool;
use super::i18n::{tr, trf, Key, Lang};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    New,
    Open,
    ImportDxf,
    Save,
    SaveAs,
    ExportPng,
    ExportCsv,

    ExportProbaCsv,
    ExportSvg,
    ExportDxf,
    ExportNoteHtml,
    ExportNotePdf,
    Quit,
    Undo,
    Redo,
    Palette,
    Delete,
    AddPoint,
    AddSoil,
    AddRegion,
    AddWaterLine,
    AddReinforcement,
    AddSituation,
    Run,

    RunStaged,

    RunProbabilistic,

    RunSections,

    Run3d,

    RunYield,

    ImportSection,
    Cancel,
    Diagnose,
    Fit,
    ToggleFsMap,
    ToggleSlices,
    ToggleTrials,
    Tool(Tool),
    Pixel(u8),
    UiScale(u8),
    LangFr,
    LangEn,
    Preferences,
    ToggleSharp,
    About,
    Licenses,
    Example(u32),
}

impl Action {
    pub fn label(self, lang: Lang) -> String {
        let k = match self {
            Action::New => Key::ActNew,
            Action::Open => Key::ActOpen,
            Action::ImportDxf => Key::ActImportDxf,
            Action::Save => Key::ActSave,
            Action::SaveAs => Key::ActSaveAs,
            Action::ExportPng => Key::ActExportPng,
            Action::ExportCsv => Key::ActExportCsv,
            Action::ExportProbaCsv => Key::ActExportProbaCsv,
            Action::ExportSvg => Key::ActExportSvg,
            Action::ExportDxf => Key::ActExportDxf,
            Action::ExportNoteHtml => Key::ActExportNoteHtml,
            Action::ExportNotePdf => Key::ActExportNotePdf,
            Action::Quit => Key::ActQuit,
            Action::Undo => Key::ActUndo,
            Action::Redo => Key::ActRedo,
            Action::Palette => Key::ActPalette,
            Action::Delete => Key::ActDelete,
            Action::AddPoint => Key::ActAddPoint,
            Action::AddSoil => Key::ActAddSoil,
            Action::AddRegion => Key::ActAddRegion,
            Action::AddWaterLine => Key::ActAddWaterLine,
            Action::AddReinforcement => Key::ActAddReinforcement,
            Action::AddSituation => Key::ActAddSituation,
            Action::Run => Key::ActRun,
            Action::RunStaged => Key::ActRunStaged,
            Action::RunProbabilistic => Key::ActRunProbabilistic,
            Action::RunSections => Key::ActRunSections,
            Action::Run3d => Key::ActRun3d,
            Action::RunYield => Key::ActRunYield,
            Action::ImportSection => Key::ActImportSection,
            Action::Cancel => Key::ActCancel,
            Action::Diagnose => Key::ActDiagnose,
            Action::Fit => Key::ActFit,
            Action::ToggleFsMap => Key::ActFsMap,
            Action::ToggleSlices => Key::ActSlices,
            Action::ToggleTrials => Key::ActTrials,
            Action::Tool(t) => return trf(lang, Key::ActTool, &[tr(lang, t.label())]),
            Action::Pixel(n) => return trf(lang, Key::ActPixel, &[&n.to_string()]),
            Action::UiScale(n) => return trf(lang, Key::ActUiScale, &[&n.to_string()]),
            Action::LangFr => Key::LangFrench,
            Action::LangEn => Key::LangEnglish,
            Action::Preferences => Key::ActPreferences,
            Action::ToggleSharp => Key::ActSharp,
            Action::About => Key::ActAbout,
            Action::Licenses => Key::ActLicenses,
            Action::Example(n) => return trf(lang, Key::ActExample, &[&n.to_string()]),
        };
        tr(lang, k).to_string()
    }

    pub fn shortcut(self) -> Option<&'static str> {
        Some(match self {
            Action::New => "Ctrl+N",
            Action::Open => "Ctrl+O",
            Action::Save => "Ctrl+S",
            Action::SaveAs => "Ctrl+Shift+S",
            Action::Quit => "Ctrl+Q",
            Action::Undo => "Ctrl+Z",
            Action::Redo => "Ctrl+Y",
            Action::Palette => "Ctrl+Shift+P",
            Action::Delete => "Del",
            Action::Run => "F5",
            Action::RunStaged => "F6",
            Action::RunProbabilistic => "F7",
            Action::RunSections => "F8",
            Action::Run3d => "F9",
            Action::RunYield => "F10",
            Action::Cancel => "Esc",
            Action::Fit => "F",
            Action::ToggleFsMap => "M",
            Action::ToggleSlices => "T",
            Action::Tool(Tool::Select) => "S",
            Action::Tool(Tool::Point) => "P",
            Action::Tool(Tool::Region) => "R",
            Action::Tool(Tool::Water) => "W",
            Action::Tool(Tool::Load) => "L",
            Action::Tool(Tool::Reinforcement) => "N",
            Action::Preferences => "Ctrl+,",
            _ => return None,
        })
    }

    pub fn palette(examples: u32) -> Vec<Action> {
        let mut v = vec![
            Action::New,
            Action::Open,
            Action::ImportDxf,
            Action::ImportSection,
            Action::Save,
            Action::SaveAs,
            Action::ExportPng,
            Action::ExportCsv,
            Action::ExportProbaCsv,
            Action::ExportSvg,
            Action::ExportDxf,
            Action::ExportNoteHtml,
            Action::ExportNotePdf,
            Action::Undo,
            Action::Redo,
            Action::Delete,
            Action::AddPoint,
            Action::AddSoil,
            Action::AddRegion,
            Action::AddWaterLine,
            Action::AddReinforcement,
            Action::AddSituation,
            Action::Run,
            Action::RunStaged,
            Action::RunProbabilistic,
            Action::RunSections,
            Action::Run3d,
            Action::RunYield,
            Action::Cancel,
            Action::Diagnose,
            Action::Fit,
            Action::ToggleFsMap,
            Action::ToggleSlices,
            Action::ToggleTrials,
            Action::Tool(Tool::Select),
            Action::Tool(Tool::Point),
            Action::Tool(Tool::Region),
            Action::Tool(Tool::Water),
            Action::Tool(Tool::Load),
            Action::Tool(Tool::Reinforcement),
            Action::Pixel(1),
            Action::Pixel(2),
            Action::Pixel(3),
            Action::Pixel(4),
            Action::UiScale(1),
            Action::UiScale(2),
            Action::LangFr,
            Action::LangEn,
            Action::Preferences,
            Action::ToggleSharp,
            Action::About,
            Action::Licenses,
            Action::Quit,
        ];
        v.extend((1..=examples).map(Action::Example));
        v
    }
}

pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => out.push('a'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'î' | 'ï' | 'í' | 'ì' => out.push('i'),
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => out.push('o'),
            'ù' | 'û' | 'ü' | 'ú' => out.push('u'),
            'ç' => out.push('c'),
            'ÿ' => out.push('y'),
            'ñ' => out.push('n'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            '’' => out.push('\''),
            _ => out.push(c),
        }
    }
    out
}

pub fn score(query: &str, name: &str) -> Option<(u8, usize)> {
    let n = fold(name);
    let q = query.trim();
    if q.is_empty() {
        return Some((0, 0));
    }
    if n.starts_with(q) {
        return Some((0, 0));
    }
    for (i, _) in n.char_indices() {
        let boundary = i > 0 && !n[..i].ends_with(char::is_alphanumeric);
        if boundary && n[i..].starts_with(q) {
            return Some((1, i));
        }
    }
    if let Some(i) = n.find(q) {
        return Some((2, i));
    }
    let mut skipped = 0;
    let mut it = n.chars();
    'q: for qc in q.chars() {
        if qc.is_whitespace() {
            continue;
        }
        for nc in it.by_ref() {
            if nc == qc {
                continue 'q;
            }
            skipped += 1;
        }
        return None;
    }
    Some((3, skipped))
}

pub fn rank(query: &str, names: &[String]) -> Vec<usize> {
    let q = fold(query);
    let mut scored: Vec<((u8, usize), usize)> = names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| score(&q, n).map(|s| (s, i)))
        .collect();
    scored.sort();
    scored.into_iter().map(|(_, i)| i).collect()
}
