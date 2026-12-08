use std::path::{Path, PathBuf};

use eframe::egui::{self, Key as EKey, RichText, ScrollArea, Ui};

use slope::Model;

use crate::core::dxf_import::{
    default_options, layers, plan, role_choices, summary, DxfDrawing, ImportOptions, LayerRole,
    Plan,
};
use crate::core::export::ExportKind;
use crate::core::format::parse_number;
use crate::core::i18n::{tr, trf, Key, Lang};
use crate::core::journal::diagnostic_text;
use crate::core::palette_commands::{rank, Action};
use crate::core::prefs::Look;
use crate::core::project::new_errors;
use crate::core::tables::format_plain;

use super::theme::{self, BG, BLUE, MUTED, TEXT, TEXT_SOFT};
use super::widgets::{button, row_height, select_line, tool_button};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTask {
    Open,
    ImportDxf,
    SaveAs,
    ExportPng,
    ExportCsv,
    ExportProbaCsv,
    ExportSvg,
    ExportDxf,
    ExportNoteHtml,
    ExportNotePdf,

    ImportGridCsv,

    ImportAccelerogram,

    ImportSection,
}

impl FileTask {
    pub fn opens(self) -> bool {
        matches!(
            self,
            FileTask::Open
                | FileTask::ImportDxf
                | FileTask::ImportGridCsv
                | FileTask::ImportAccelerogram
                | FileTask::ImportSection
        )
    }
}

impl FileTask {
    pub fn title(self) -> Key {
        match self {
            FileTask::Open => Key::DlgOpen,
            FileTask::ImportDxf => Key::DlgImportDxf,
            FileTask::ImportGridCsv => Key::DlgImportGrid,
            FileTask::ImportAccelerogram => Key::DlgImportAccelerogram,
            FileTask::ImportSection => Key::DlgImportSection,
            FileTask::SaveAs => Key::DlgSaveAs,
            FileTask::ExportPng => Key::DlgExportPng,
            FileTask::ExportCsv => Key::DlgExportCsv,
            FileTask::ExportProbaCsv => Key::DlgExportProbaCsv,
            FileTask::ExportSvg => Key::DlgExportSvg,
            FileTask::ExportDxf => Key::DlgExportDxf,
            FileTask::ExportNoteHtml | FileTask::ExportNotePdf => Key::DlgExportNote,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            FileTask::Open | FileTask::SaveAs | FileTask::ImportSection => "json",
            FileTask::ExportPng => "png",
            FileTask::ExportCsv
            | FileTask::ExportProbaCsv
            | FileTask::ImportGridCsv
            | FileTask::ImportAccelerogram => "csv",
            FileTask::ExportSvg => "svg",
            FileTask::ExportDxf | FileTask::ImportDxf => "dxf",
            FileTask::ExportNoteHtml => "html",
            FileTask::ExportNotePdf => "pdf",
        }
    }

    pub fn export(self) -> Option<ExportKind> {
        match self {
            FileTask::ExportSvg => Some(ExportKind::Svg),
            FileTask::ExportDxf => Some(ExportKind::Dxf),
            FileTask::ExportNoteHtml => Some(ExportKind::NoteHtml),
            FileTask::ExportNotePdf => Some(ExportKind::NotePdf),
            _ => None,
        }
    }
}

pub struct FileDialog {
    pub task: FileTask,
    dir: PathBuf,
    name: String,
    entries: Vec<(String, bool)>,
}

impl FileDialog {
    pub fn new(task: FileTask, start: Option<&Path>, name: &str) -> FileDialog {
        let dir = start
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .filter(|d| d.is_dir())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let mut d = FileDialog {
            task,
            dir,
            name: name.to_string(),
            entries: Vec::new(),
        };
        d.refresh();
        d
    }

    fn refresh(&mut self) {
        let ext = self.task.extension();
        let mut v: Vec<(String, bool)> = std::fs::read_dir(&self.dir)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if name.starts_with('.') {
                            return None;
                        }
                        let is_dir = e.path().is_dir();
                        let ok = is_dir
                            || Path::new(&name)
                                .extension()
                                .is_some_and(|x| x.eq_ignore_ascii_case(ext));
                        ok.then_some((name, is_dir))
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then(a.0.to_lowercase().cmp(&b.0.to_lowercase()))
        });
        self.entries = v;
    }

    fn path(&self) -> Option<PathBuf> {
        let n = self.name.trim();
        if n.is_empty() {
            return None;
        }
        let mut p = Path::new(n).to_path_buf();
        if p.is_relative() {
            p = self.dir.join(p);
        }
        if !self.task.opens() && p.extension().is_none() {
            p.set_extension(self.task.extension());
        }
        Some(p)
    }
}

pub enum Answer<T> {
    Pending,
    Cancel,
    Done(T),
}

fn modal_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::PANEL)
        .stroke(theme::border())
        .inner_margin(12)
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(TEXT));
    ui.add_space(6.0);
}

pub fn file_dialog(ctx: &egui::Context, d: &mut FileDialog, lang: Lang) -> Answer<PathBuf> {
    let mut answer = Answer::Pending;
    egui::Modal::new(egui::Id::unique("file_dialog"))
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.set_width(560.0);
            title(ui, tr(lang, d.task.title()));
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, Key::DlgFolder)).color(MUTED));
                ui.label(RichText::new(d.dir.display().to_string()).color(TEXT_SOFT));
            });
            ui.add_space(4.0);
            let mut go: Option<PathBuf> = None;
            egui::Frame::new()
                .stroke(theme::border())
                .fill(BG)
                .inner_margin(2)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("file_list")
                        .max_height(260.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            if select_line(ui, false, "..", TEXT_SOFT, 6.0).clicked() {
                                go = d.dir.parent().map(Path::to_path_buf);
                            }
                            for (name, is_dir) in &d.entries {
                                let shown = if *is_dir {
                                    format!("{name}/")
                                } else {
                                    name.clone()
                                };
                                let sel = !*is_dir && *name == d.name;
                                let colour = if *is_dir { BLUE } else { TEXT_SOFT };
                                let r = select_line(ui, sel, &shown, colour, 6.0);
                                if r.clicked() {
                                    if *is_dir {
                                        go = Some(d.dir.join(name));
                                    } else {
                                        d.name = name.clone();
                                    }
                                }
                                if r.double_clicked() && !*is_dir {
                                    d.name = name.clone();
                                    if let Some(p) = d.path() {
                                        answer = Answer::Done(p);
                                    }
                                }
                            }
                        });
                });
            if let Some(dir) = go {
                d.dir = dir;
                d.refresh();
            }
            ui.add_space(6.0);
            let mut enter = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, Key::DlgFile)).color(MUTED));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut d.name)
                        .desired_width(460.0)
                        .margin(egui::Margin::symmetric(6, 3)),
                );
                enter = r.lost_focus() && ui.input(|i| i.key_pressed(EKey::Enter));
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button(ui, tr(lang, Key::BtnOk)).clicked() || enter {
                    if let Some(p) = d.path() {
                        if p.is_dir() {
                            d.dir = p;
                            d.name.clear();
                            d.refresh();
                        } else {
                            answer = Answer::Done(p);
                        }
                    }
                }
                if button(ui, tr(lang, Key::BtnCancel)).clicked() {
                    answer = Answer::Cancel;
                }
            });
            if ui.input(|i| i.key_pressed(EKey::Escape)) {
                answer = Answer::Cancel;
            }
        });
    answer
}

pub fn unsaved(ctx: &egui::Context, name: &str, lang: Lang) -> Answer<bool> {
    let mut answer = Answer::Pending;
    egui::Modal::new(egui::Id::unique("unsaved"))
        .frame(modal_frame())
        .show(ctx, |ui| {
            title(ui, tr(lang, Key::DlgUnsavedTitle));
            ui.label(RichText::new(trf(lang, Key::DlgUnsaved, &[name])).color(TEXT_SOFT));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if button(ui, tr(lang, Key::BtnSave)).clicked() {
                    answer = Answer::Done(true);
                }
                if button(ui, tr(lang, Key::BtnDiscard)).clicked() {
                    answer = Answer::Done(false);
                }
                if button(ui, tr(lang, Key::BtnCancel)).clicked() {
                    answer = Answer::Cancel;
                }
            });
            if ui.input(|i| i.key_pressed(EKey::Escape)) {
                answer = Answer::Cancel;
            }
        });
    answer
}

pub fn message(ctx: &egui::Context, heading: &str, text: &str, lang: Lang) -> Answer<()> {
    let mut answer = Answer::Pending;
    egui::Modal::new(egui::Id::unique(("message", heading)))
        .frame(modal_frame())
        .show(ctx, |ui| {
            title(ui, heading);
            for line in text.lines() {
                ui.label(RichText::new(line).color(TEXT_SOFT));
            }
            ui.add_space(10.0);
            if button(ui, tr(lang, Key::BtnClose)).clicked()
                || ui.input(|i| i.key_pressed(EKey::Escape) || i.key_pressed(EKey::Enter))
            {
                answer = Answer::Cancel;
            }
        });
    answer
}

#[derive(Default)]
pub struct Palette {
    pub query: String,
    pub selected: usize,
    pub focused: bool,
}

pub fn palette(
    ctx: &egui::Context,
    st: &mut Palette,
    actions: &[Action],
    lang: Lang,
) -> Answer<Action> {
    let mut answer = Answer::Pending;
    let names: Vec<String> = actions
        .iter()
        .map(|a| match a.shortcut() {
            Some(s) => format!("{}   {s}", a.label(lang)),
            None => a.label(lang),
        })
        .collect();
    let labels: Vec<String> = actions.iter().map(|a| a.label(lang)).collect();
    let order = rank(&st.query, &labels);
    egui::Modal::new(egui::Id::unique("palette"))
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.set_width(460.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut st.query)
                    .hint_text(tr(lang, Key::PaletteHint))
                    .desired_width(f32::INFINITY)
                    .margin(egui::Margin::symmetric(6, 3)),
            );
            if !st.focused {
                r.request_focus();
                st.focused = true;
            }
            if r.changed() {
                st.selected = 0;
            }
            let (down, up, enter, esc) = ui.input(|i| {
                (
                    i.key_pressed(EKey::ArrowDown),
                    i.key_pressed(EKey::ArrowUp),
                    i.key_pressed(EKey::Enter),
                    i.key_pressed(EKey::Escape),
                )
            });
            if down {
                st.selected = (st.selected + 1).min(order.len().saturating_sub(1));
            }
            if up {
                st.selected = st.selected.saturating_sub(1);
            }
            ui.add_space(6.0);
            ScrollArea::vertical()
                .id_salt("palette_list")
                .max_height(row_height() * 12.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (k, i) in order.iter().enumerate() {
                        let sel = k == st.selected;
                        let r = select_line(ui, sel, &names[*i], TEXT_SOFT, 6.0);
                        if sel && (down || up) {
                            r.scroll_to_me(None);
                        }
                        if r.clicked() {
                            answer = Answer::Done(actions[*i]);
                        }
                    }
                });
            if enter {
                if let Some(i) = order.get(st.selected) {
                    answer = Answer::Done(actions[*i]);
                }
            }
            if esc {
                answer = Answer::Cancel;
            }
            let _ = BLUE;
        });
    answer
}

pub struct PrefsView<'a> {
    pub look: Look,
    pub pixel: i32,
    pub scale: u8,
    pub lang: Lang,

    pub file: Option<&'a Path>,
}

pub fn preferences(ctx: &egui::Context, v: &PrefsView, out: &mut Vec<Action>) -> Answer<()> {
    let lang = v.lang;
    let mut answer = Answer::Pending;
    egui::Modal::new(egui::Id::unique("preferences"))
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.set_min_width(420.0);
            title(ui, tr(lang, Key::DlgPreferences));
            egui::Grid::new("prefs_grid")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .striped(false)
                .show(ui, |ui| {
                    ui.label(RichText::new(tr(lang, Key::PrefLook)).color(MUTED));
                    ui.horizontal(|ui| {
                        for (look, key) in [
                            (Look::Pixel, Key::PrefLookPixel),
                            (Look::Sharp, Key::PrefLookSharp),
                        ] {
                            if tool_button(ui, v.look == look, tr(lang, key)).clicked()
                                && v.look != look
                            {
                                out.push(Action::ToggleSharp);
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(RichText::new(tr(lang, Key::MenuPixel)).color(MUTED));
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(v.look == Look::Pixel, |ui| {
                            for n in 1..=4u8 {
                                let t = trf(lang, Key::PrefScaleValue, &[&n.to_string()]);
                                if tool_button(ui, v.pixel == i32::from(n), &t).clicked() {
                                    out.push(Action::Pixel(n));
                                }
                            }
                        });
                        ui.label(RichText::new(tr(lang, Key::PrefPixelNote)).color(MUTED));
                    });
                    ui.end_row();
                    ui.label(RichText::new(tr(lang, Key::MenuUiScale)).color(MUTED));
                    ui.horizontal(|ui| {
                        for n in 1..=2u8 {
                            let t = trf(lang, Key::PrefScaleValue, &[&n.to_string()]);
                            if tool_button(ui, v.scale == n, &t).clicked() {
                                out.push(Action::UiScale(n));
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(RichText::new(tr(lang, Key::MenuLang)).color(MUTED));
                    ui.horizontal(|ui| {
                        for (l, key, a) in [
                            (Lang::Fr, Key::LangFrench, Action::LangFr),
                            (Lang::En, Key::LangEnglish, Action::LangEn),
                        ] {
                            if tool_button(ui, lang == l, tr(lang, key)).clicked() {
                                out.push(a);
                            }
                        }
                    });
                    ui.end_row();
                });
            ui.add_space(8.0);
            ui.label(RichText::new(tr(lang, Key::PrefLookNote)).color(TEXT_SOFT));
            if let Some(f) = v.file {
                ui.label(
                    RichText::new(trf(lang, Key::PrefFile, &[&f.display().to_string()]))
                        .color(MUTED),
                );
            }
            ui.add_space(10.0);
            if button(ui, tr(lang, Key::BtnClose)).clicked()
                || ui.input(|i| i.key_pressed(EKey::Escape) || i.key_pressed(EKey::Enter))
            {
                answer = Answer::Cancel;
            }
        });
    answer
}

pub struct DxfImport {
    pub path: PathBuf,
    pub drawing: DxfDrawing,
    pub options: ImportOptions,
    tol_text: String,
    cache: Option<(ImportOptions, Plan, Vec<String>)>,
}

impl DxfImport {
    pub fn new(path: PathBuf, drawing: DxfDrawing, m: &Model, lang: Lang) -> DxfImport {
        let options = default_options(&drawing, m);
        DxfImport {
            path,
            drawing,
            tol_text: format_plain(options.tolerance, lang),
            options,
            cache: None,
        }
    }

    pub fn file(&self) -> String {
        self.path.file_name().map_or_else(
            || self.path.display().to_string(),
            |n| n.to_string_lossy().into(),
        )
    }

    fn plan(&mut self, m: &Model, lang: Lang) -> &(ImportOptions, Plan, Vec<String>) {
        if self.cache.as_ref().is_none_or(|c| c.0 != self.options) {
            let p = plan(m, &self.drawing, &self.options, lang);
            let errs = new_errors(m, &p.model)
                .iter()
                .map(|d| diagnostic_text(d, lang))
                .collect();
            self.cache = Some((self.options.clone(), p, errs));
        }
        self.cache.as_ref().expect("just computed")
    }
}

pub fn dxf_import(ctx: &egui::Context, d: &mut DxfImport, m: &Model, lang: Lang) -> Answer<Plan> {
    let mut answer = Answer::Pending;
    egui::Modal::new(egui::Id::unique("dxf_import"))
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.set_width(620.0);
            title(ui, tr(lang, Key::DlgImportDxf));
            ui.label(RichText::new(d.path.display().to_string()).color(MUTED));
            ui.add_space(6.0);
            let roles = role_choices(m, lang);
            let names: Vec<String> = roles.iter().map(|r| r.1.clone()).collect();
            egui::Grid::new("dxf_layers")
                .num_columns(3)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    for k in [Key::DxfLayer, Key::DxfEntities, Key::DxfRole] {
                        ui.label(RichText::new(tr(lang, k)).color(MUTED));
                    }
                    ui.end_row();
                    for l in layers(&d.drawing) {
                        ui.label(RichText::new(&l.name).color(TEXT));
                        let counts = trf(
                            lang,
                            Key::DxfCounts,
                            &[&l.closed.to_string(), &l.open.to_string()],
                        );
                        ui.label(RichText::new(counts).color(TEXT_SOFT));
                        let cur_role = d
                            .options
                            .roles
                            .iter()
                            .find(|r| r.0 == l.name)
                            .map_or(LayerRole::Ignore, |r| r.1);
                        let cur = roles
                            .iter()
                            .find(|r| r.0 == cur_role)
                            .map_or_else(String::new, |r| r.1.clone());
                        if let Some(v) =
                            super::fields::choice(ui, ("dxf_role", &l.name), &cur, &names, 240.0)
                        {
                            if let Some(i) = names.iter().position(|n| *n == v) {
                                if let Some(r) = d.options.roles.iter_mut().find(|r| r.0 == l.name)
                                {
                                    r.1 = roles[i].0;
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} [{}]",
                        tr(lang, Key::DxfTolerance),
                        crate::core::format::Unit::Length.symbol()
                    ))
                    .color(TEXT_SOFT),
                );
                let r = ui.add(egui::TextEdit::singleline(&mut d.tol_text).desired_width(80.0));
                if r.changed() {
                    if let Some(v) = parse_number(&d.tol_text).filter(|v| *v >= 0.0) {
                        d.options.tolerance = v;
                    }
                }
            });
            ui.checkbox(&mut d.options.replace, tr(lang, Key::DxfReplace));
            ui.add_space(6.0);
            let (_, p, errs) = d.plan(m, lang);
            let nothing = p.regions + p.water_lines == 0;
            let line = if nothing {
                tr(lang, Key::DxfNothing).to_string()
            } else {
                summary(p, lang)
            };
            ui.add(egui::Label::new(RichText::new(line).color(TEXT_SOFT)).wrap());
            for e in errs.iter().take(3) {
                ui.add(egui::Label::new(RichText::new(e).color(theme::ORANGE)).wrap());
            }
            let ok = !nothing && errs.is_empty();
            ui.add_space(10.0);
            let mut go = false;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(ok, egui::Button::new(tr(lang, Key::DxfImport)))
                    .clicked()
                {
                    go = true;
                }
                if button(ui, tr(lang, Key::BtnCancel)).clicked() {
                    answer = Answer::Cancel;
                }
            });
            if go {
                answer = Answer::Done(p.clone());
            }
            if ui.input(|i| i.key_pressed(EKey::Escape)) {
                answer = Answer::Cancel;
            }
        });
    answer
}
