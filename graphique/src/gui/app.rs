use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, ColorImage, KeyboardShortcut, Modifiers, RichText, Ui, ViewportCommand};
use slope::{Level, Model};

use crate::core::capture::{WindowArgs, WindowRight, WindowTab};
use crate::core::commands::Command;
use crate::core::entity::{Family, Target};
use crate::core::examples::{example_study, EXAMPLES};
use crate::core::export::{export, ExportInput, ExportKind};
use crate::core::i18n::{tr, trf, Key, Lang};
use crate::core::journal::{diagnostic_text, Journal, Severity};
use crate::core::note::SectionsNote;
use crate::core::palette_commands::Action;
use crate::core::prefs::{self, Look, Preferences};
use crate::core::project::{Project, RecentFiles};
use crate::core::results_view::format_count;
use crate::core::sections;
use crate::core::tables;

use super::dialogs::{self, Answer, FileDialog, FileTask, Palette};
use super::menus::{self, MenuContext};
use super::native::{NativeDialog, Outcome as DialogOutcome};
use super::result_tables;
use super::runner::{Done, Input, JobKind, Outcome, Runner};
use super::state::{BottomTab, Draft, EditKey, Msg, ResultTab, RightTab, Tool, UiState};
use super::theme::{self, BG, BORDER, BORDER_W, GREEN, MUTED, PANEL, TEXT_SOFT};
use super::view_panel::{self, ViewCache};
use super::widgets::{dock_title, tab_bar};
use super::{
    grid_panel, inspector, journal_panel, phasing_panel, proba_panel, results_panel,
    sections_panel, tables_panel, tree_panel,
};

enum Dialog {
    File(FileDialog),
    Unsaved,
    About,
    Licenses,
    Palette(Palette),
    Preferences,
    DxfImport(Box<dialogs::DxfImport>),
}

#[derive(Clone, Debug, PartialEq)]
enum Pending {
    New,
    Open,
    Example(u32),
    Recent(PathBuf),
    Quit,
}

type ShotSlot = Arc<Mutex<Option<Arc<ColorImage>>>>;

struct Capture {
    out: PathBuf,
    run: bool,

    jobs: Vec<JobKind>,
    started: Instant,
    frames: u32,

    settled: u32,
    requested: bool,
    shot: ShotSlot,
}

pub struct SlopeApp {
    project: Project,
    st: UiState,
    journal: Journal,
    runner: Runner,
    recent: RecentFiles,
    view: ViewCache,
    dialog: Option<Dialog>,
    pending: Option<Pending>,
    capture: Option<Capture>,
    applied_scale: u8,
    applied_look: Look,

    prefs: Preferences,
    prefs_file: Option<PathBuf>,

    export_shot: Option<(PathBuf, ShotSlot, bool)>,

    native: Option<(NativeDialog, FileDialog)>,
    title: String,
    quitting: bool,
}

fn now_seconds() -> u32 {
    crate::clock::time_of_day()
}

fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("slope-graphique"))
}

fn recent_path() -> Option<PathBuf> {
    Some(config_dir()?.join("recent.txt"))
}

fn prefs_path() -> Option<PathBuf> {
    Some(config_dir()?.join(prefs::FILE_NAME))
}

impl SlopeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, args: &WindowArgs) -> SlopeApp {
        let (prefs, prefs_file) = startup_prefs(args);
        let look = if args.sharp { Look::Sharp } else { prefs.look };
        let scale = args.scale.unwrap_or(prefs.ui_scale);
        let st = UiState {
            lang: args.lang.unwrap_or(prefs.lang),
            scale,
            pixel: prefs.pixel,
            look,
            bottom_tab: match args.tab {
                Some(WindowTab::Journal) => BottomTab::Journal,
                Some(WindowTab::Results) => BottomTab::ResultTables,
                Some(WindowTab::Phasing) => BottomTab::Phasing,
                Some(WindowTab::Probabilistic) => BottomTab::Probabilistic,
                Some(WindowTab::Grids) => BottomTab::Grids,
                Some(WindowTab::Sections) => BottomTab::Sections,
                _ => BottomTab::Tables,
            },
            right_tab: match args.right {
                WindowRight::Results => RightTab::Results,
                WindowRight::Calculation => RightTab::Calculation,
                WindowRight::Stages => RightTab::Stages,
                WindowRight::Reliability => RightTab::Reliability,
                WindowRight::ThreeD => RightTab::ThreeD,
                WindowRight::Yield => RightTab::Yield,
            },
            view_mode: match args.view {
                crate::core::capture::WindowView::Section => super::state::ViewMode::Section,
                crate::core::capture::WindowView::Axonometric => {
                    super::state::ViewMode::Axonometric
                }
                crate::core::capture::WindowView::Plan => super::state::ViewMode::Plan,
            },
            camera: args.view3d_angle.map_or_else(
                crate::core::view3d::Camera::default,
                |(azimuth, elevation)| crate::core::view3d::Camera { azimuth, elevation },
            ),
            ..UiState::default()
        };
        theme::apply(&cc.egui_ctx, st.scale, st.look);
        let recent = recent_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| RecentFiles::from_text(&t))
            .unwrap_or_default();
        let mut app = SlopeApp {
            project: Project::empty(),
            st,
            journal: Journal::default(),
            runner: Runner::default(),
            recent,
            view: ViewCache::default(),
            dialog: None,
            pending: None,
            capture: None,
            applied_scale: scale,
            applied_look: look,
            prefs,
            prefs_file,
            export_shot: None,
            native: None,
            title: String::new(),
            quitting: false,
        };
        if let Some(n) = args.example {
            app.load_example(n);
        } else if let Some(f) = &args.file {
            app.open_path(f);
        }
        if let Some((kind, id)) = &args.select {
            let t = match kind.as_str() {
                "point" => Some(Target::Point(*id)),
                "soil" => Some(Target::Soil(*id)),
                "region" => Some(Target::Region(*id)),
                "water" => Some(Target::WaterLine(*id)),
                "reinforcement" => Some(Target::Reinforcement(*id)),
                "situation" => Some(Target::Situation(*id)),
                _ => None,
            };
            if let Some(t) = t {
                app.select(vec![t], false);
            }
        }
        if let Some((tool, pts)) = &args.draw {
            app.st.tool = *tool;
            app.st.scripted = Some(pts.clone());
        }
        if let Some(out) = &args.capture {
            let mut jobs = Vec::new();
            if args.run {
                jobs.push(JobKind::Analysis);
            }
            if args.run_stages {
                jobs.push(JobKind::Staged);
            }
            if args.run_proba {
                jobs.push(JobKind::Probabilistic);
            }
            if args.run_sections {
                jobs.push(JobKind::Sections);
            }
            if args.run_3d {
                jobs.push(JobKind::ThreeD);
            }
            if args.run_yield {
                jobs.push(JobKind::YieldDesign);
            }
            app.capture = Some(Capture {
                out: out.clone(),
                run: !jobs.is_empty(),
                jobs,
                started: Instant::now(),
                frames: 0,
                settled: 0,
                requested: false,
                shot: Arc::new(Mutex::new(None)),
            });
            app.next_capture_job(&cc.egui_ctx);
        }
        if let Some(n) = args.stage {
            app.st.stage = Some(n);
        }
        if let Some(n) = args.situation {
            app.st.situation = Some(n);
        }
        if let Some(n) = args.section {
            app.select_section(n.saturating_sub(1));
        }
        app
    }

    fn log(&mut self, sev: Severity, text: String) {
        self.journal.push(now_seconds(), sev, text);
        self.st.journal_to_end = true;
    }

    fn status(&mut self, text: String) {
        self.st.status = text;
    }

    fn lang(&self) -> Lang {
        self.st.lang
    }

    fn set_project(&mut self, p: Project) {
        self.project = p;
        self.st.selection.clear();
        self.st.load = None;
        self.st.draft = Draft::None;
        self.st.draw_soil = None;
        self.st.situation = None;
        self.st.method = None;
        self.st.edit = None;
        self.st.bad = None;
        self.st.zoom = 1.0;
        self.st.pan = (0.0, 0.0);
        self.st.last_seconds = None;
        self.st.surface_sort = None;
        self.st.stage = None;
        self.st.stage_edit = 0;
        self.st.action_edit = None;
        self.st.proba_method = 0;
        self.st.method_3d = None;
    }

    fn select_section(&mut self, i: usize) {
        if self.project.select_section(i) {
            self.st.selection.clear();
            self.st.load = None;
            self.st.draft = Draft::None;
            self.st.edit = None;
            self.st.bad = None;
            self.st.stage = None;
            self.st.stage_edit = 0;
            self.st.action_edit = None;
            self.st.zoom = 1.0;
            self.st.pan = (0.0, 0.0);
        }
    }

    fn execute_study(
        &mut self,
        e: crate::core::project::StudyEdit,
        from: Option<(EditKey, String)>,
    ) {
        let label = e.label(self.lang());
        match self.project.execute_study(e) {
            Ok(()) => {
                if let Some((k, _)) = &from {
                    if self.st.bad == Some(*k) {
                        self.st.bad = None;
                    }
                }
                self.prune_selection();
                self.status(label);
            }
            Err(r) => {
                let msg = r.message(self.lang());
                if let Some((k, text)) = from {
                    self.st.bad = Some(k);
                    self.st.edit = Some((k, text));
                }
                self.log(Severity::Error, msg.clone());
                self.status(msg);
            }
        }
    }

    fn load_example(&mut self, n: u32) {
        if let Some((state, kind)) = example_study(n) {
            let p = Project::from_state(state, kind);
            let name = p.name(self.lang());
            self.set_project(p);
            let msg = trf(self.lang(), Key::StatusOpened, &[&name]);
            self.log(Severity::Info, msg.clone());
            self.status(msg);
        }
    }

    fn open_path(&mut self, path: &Path) {
        match Project::open(path, self.lang()) {
            Ok(p) => {
                self.set_project(p);
                self.recent.push(path);
                self.save_recent();
                let msg = trf(
                    self.lang(),
                    Key::StatusOpened,
                    &[&path.display().to_string()],
                );
                self.log(Severity::Info, msg.clone());
                self.status(msg);
                let diags = if self.project.is_project() {
                    slope::validate_project(self.project.study())
                } else {
                    slope::validate(self.project.model())
                };
                self.journal
                    .push_diagnostics(now_seconds(), &diags, self.st.lang);
            }
            Err(e) => {
                self.recent.remove(path);
                self.log(Severity::Error, e.clone());
                self.status(e);
            }
        }
    }

    fn save_recent(&self) {
        if let Some(p) = recent_path() {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, self.recent.to_text());
        }
    }

    fn save_to(&mut self, path: &Path) -> bool {
        match self.project.save(path, self.lang()) {
            Ok(()) => {
                self.recent.push(path);
                self.save_recent();
                let msg = trf(
                    self.lang(),
                    Key::StatusSaved,
                    &[&path.display().to_string()],
                );
                self.log(Severity::Info, msg.clone());
                self.status(msg);
                true
            }
            Err(e) => {
                self.log(Severity::Error, e.clone());
                self.status(e);
                false
            }
        }
    }

    fn save(&mut self) -> bool {
        match self.project.path().map(Path::to_path_buf) {
            Some(p) => self.save_to(&p),
            None => {
                self.open_file_dialog(FileTask::SaveAs);
                false
            }
        }
    }

    fn open_file_dialog(&mut self, task: FileTask) {
        let stem = self
            .project
            .path()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "pente".into());
        let name = match task {
            t if t.opens() => String::new(),
            FileTask::SaveAs => format!("{stem}.json"),
            FileTask::ExportPng => format!("{stem}.png"),
            FileTask::ExportCsv => format!("{stem}.csv"),
            FileTask::ExportProbaCsv => format!("{stem}_F.csv"),
            t => format!("{stem}.{}", t.extension()),
        };
        let start = self
            .project
            .path()
            .or_else(|| self.recent.0.first().map(PathBuf::as_path));
        let fallback = FileDialog::new(task, start, &name);
        if self.capture.is_some() {
            self.dialog = Some(Dialog::File(fallback));
            return;
        }
        if self.native.is_some() {
            return;
        }
        let dir = start.and_then(Path::parent).map(Path::to_path_buf);
        let title = tr(self.lang(), task.title());
        self.native = Some((
            NativeDialog::spawn(task, dir.as_deref(), &name, title),
            fallback,
        ));
    }

    fn guarded(&mut self, p: Pending) {
        if self.project.dirty() {
            self.pending = Some(p);
            self.dialog = Some(Dialog::Unsaved);
        } else {
            self.do_pending(p);
        }
    }

    fn do_pending(&mut self, p: Pending) {
        match p {
            Pending::New => {
                let mut m = Model::default();
                if let Some(crate::core::commands::Item::Situation(s)) =
                    tables::new_item(&m, Family::Situations, &[], self.lang())
                {
                    m.situations.push(s);
                }
                self.set_project(Project::new(m));
            }
            Pending::Open => self.open_file_dialog(FileTask::Open),
            Pending::Example(n) => self.load_example(n),
            Pending::Recent(path) => self.open_path(&path),
            Pending::Quit => {
                self.quitting = true;
            }
        }
    }

    fn prune_selection(&mut self) {
        let m = self.project.model();
        self.st.selection.retain(|t| t.exists(m));
        let sit = self.st.situation_id(&self.project);
        let n = sit
            .and_then(|id| self.project.model().situation(id))
            .map_or(0, |s| s.loads.len());
        if self.st.load.is_some_and(|i| i >= n) {
            self.st.load = None;
        }
    }

    fn execute(&mut self, c: Command, merge: bool, from: Option<(EditKey, String)>) {
        let created = c.created;
        let label = c.label(self.lang());
        match self.project.execute(c, merge) {
            Ok(()) => {
                if let Some((k, _)) = &from {
                    if self.st.bad == Some(*k) {
                        self.st.bad = None;
                    }
                }
                if let Some(t) = created {
                    self.select(vec![t], false);
                }
                self.prune_selection();
                if !merge {
                    self.status(label);
                }
            }
            Err(r) => {
                let msg = r.message(self.lang());
                if let Some((k, text)) = from {
                    self.st.bad = Some(k);
                    self.st.edit = Some((k, text));
                }
                self.log(Severity::Error, msg.clone());
                self.status(msg);
            }
        }
    }

    fn select(&mut self, targets: Vec<Target>, toggle: bool) {
        if toggle {
            for t in targets {
                if let Some(i) = self.st.selection.iter().position(|s| *s == t) {
                    self.st.selection.remove(i);
                } else {
                    self.st.selection.push(t);
                }
            }
        } else {
            self.st.selection = targets;
        }
        self.st.load = None;
        if let Some(t) = self.st.selection.first().copied() {
            self.st.loads_tab = false;
            if let Target::Situation(id) = t {
                self.st.situation = Some(id);
            }
            self.st.table_family = t.family();
        }
    }

    fn run(&mut self, kind: JobKind, ctx: &egui::Context) {
        let lang = self.lang();
        if !self.project.is_open() {
            self.log(Severity::Warning, tr(lang, Key::JournalNoModel).into());
            return;
        }
        if self.runner.busy() {
            self.log(Severity::Warning, tr(lang, Key::JournalBusy).into());
            return;
        }
        let m = self.project.model();
        match kind {
            JobKind::Staged if m.phasing.is_none() => {
                self.log(Severity::Warning, tr(lang, Key::JournalNoPhasing).into());
                self.st.bottom_tab = BottomTab::Phasing;
                return;
            }
            JobKind::Probabilistic if m.probabilistic.is_none() => {
                self.log(Severity::Warning, tr(lang, Key::JournalNoProba).into());
                self.st.bottom_tab = BottomTab::Probabilistic;
                return;
            }
            JobKind::YieldDesign if m.yield_design.is_none() => {
                self.log(Severity::Warning, tr(lang, Key::JournalNoYield).into());
                self.st.right_tab = RightTab::Yield;
                return;
            }
            _ => {}
        }
        let slope3d = match kind {
            JobKind::ThreeD => match self.project.slope3d() {
                Some(s) => Some(s),
                None => {
                    self.log(Severity::Warning, tr(lang, Key::JournalNo3d).into());
                    self.st.right_tab = RightTab::ThreeD;
                    return;
                }
            },
            _ => None,
        };
        let diags = match (kind, &slope3d) {
            (JobKind::Sections, _) => slope::validate_project(self.project.study()),
            (_, Some(s)) => slope::validate_3d(s),
            (JobKind::YieldDesign, _) => {
                let mut d = slope::validate(m);
                d.extend(crate::core::yield_form::diagnostics(m));
                d
            }
            _ => slope::validate(m),
        };
        if diags.iter().any(|d| d.level == Level::Error) {
            let errs: Vec<_> = diags
                .into_iter()
                .filter(|d| d.level == Level::Error)
                .collect();
            self.journal.push_diagnostics(now_seconds(), &errs, lang);
            let first = diagnostic_text(&errs[0], lang);
            self.status(trf(lang, Key::StatusFailed, &[&first]));
            self.st.journal_to_end = true;
            return;
        }
        let msg = match kind {
            JobKind::Analysis => trf(
                lang,
                Key::JournalRunStart,
                &[
                    &m.situations.len().to_string(),
                    &m.calculation.methods.len().to_string(),
                ],
            ),
            JobKind::Staged => trf(
                lang,
                Key::JournalStagedStart,
                &[&m.phasing.as_ref().map_or(0, |p| p.stages.len()).to_string()],
            ),
            JobKind::Probabilistic => {
                let p = m.probabilistic.as_ref();
                trf(
                    lang,
                    Key::JournalProbaStart,
                    &[
                        p.map_or("", |p| {
                            crate::core::proba::MethodKind::of(&p.method).label(lang)
                        }),
                        &p.map_or(0, |p| p.variables.len()).to_string(),
                    ],
                )
            }
            JobKind::Sections => trf(
                lang,
                Key::JournalSectionsStart,
                &[&self.project.study().sections.len().to_string()],
            ),
            JobKind::YieldDesign => trf(
                lang,
                Key::JournalYieldStart,
                &[&m.yield_design
                    .as_ref()
                    .map_or(0, |y| y.mechanisms.len())
                    .to_string()],
            ),
            JobKind::ThreeD => trf(
                lang,
                Key::Journal3dStart,
                &[&crate::core::sections::section_label(&self.project, lang)],
            ),
        };
        let input = match (kind, slope3d) {
            (JobKind::Sections, _) => Input::Study(Box::new(self.project.study().clone())),
            (_, Some(s)) => Input::Slope3d(Box::new(s)),
            _ => Input::Model(Box::new(m.clone())),
        };
        let at = (self.project.revision(), self.project.section_id());
        self.runner.start(kind, input, at, ctx.clone());
        self.log(Severity::Info, msg);
        self.status(tr(lang, Key::StatusRunning).into());
    }

    fn poll_runner(&mut self) {
        let Some(f) = self.runner.poll() else {
            return;
        };
        let lang = self.lang();
        let secs = crate::core::format::format_number(f.seconds, lang);
        match f.outcome {
            Outcome::Done(Done::Analysis(report)) => {
                let diags = report.diagnostics.clone();
                if self.project.store_section(f.section, report, f.rev) {
                    self.st.last_seconds = Some(f.seconds);
                    self.log(Severity::Info, trf(lang, Key::JournalRunDone, &[&secs]));
                    self.journal.push_diagnostics(now_seconds(), &diags, lang);
                    self.status(tr(lang, Key::StatusDone).into());
                } else {
                    self.stale();
                }
            }
            Outcome::Done(Done::Staged(report)) => {
                if self
                    .project
                    .store_staged_of(f.section, Arc::clone(&report), f.rev)
                {
                    self.log(Severity::Info, trf(lang, Key::JournalStagedDone, &[&secs]));
                    self.journal
                        .push_diagnostics(now_seconds(), &report.diagnostics, lang);
                    for s in &report.stages {
                        self.journal.push_stage_diagnostics(
                            now_seconds(),
                            s.stage,
                            &s.diagnostics,
                            lang,
                        );
                    }
                    if let Some((stage, method, q)) = crate::core::phasing::governing(&report) {
                        let name = report
                            .stages
                            .iter()
                            .find(|s| s.stage == stage)
                            .map_or_else(String::new, |s| format!("{stage} ({})", s.name));
                        self.log(
                            Severity::Info,
                            trf(
                                lang,
                                Key::JournalStagedGoverning,
                                &[
                                    &name,
                                    crate::core::view::method_name(method, lang),
                                    &crate::core::format::format_number(q, lang),
                                ],
                            ),
                        );
                    }
                    if self.capture.is_none() {
                        self.st.right_tab = RightTab::Stages;
                    }
                    self.status(tr(lang, Key::StatusDone).into());
                } else {
                    self.stale();
                }
            }
            Outcome::Done(Done::Probabilistic(report)) => {
                if self
                    .project
                    .store_probabilistic_of(f.section, Arc::clone(&report), f.rev)
                {
                    self.log(Severity::Info, trf(lang, Key::JournalProbaDone, &[&secs]));
                    self.journal
                        .push_diagnostics(now_seconds(), &report.diagnostics, lang);
                    for line in crate::core::proba::journal_lines(&report, lang) {
                        self.log(Severity::Info, line);
                    }
                    if self.capture.is_none() {
                        self.st.right_tab = RightTab::Reliability;
                    }
                    self.status(tr(lang, Key::StatusDone).into());
                } else {
                    self.stale();
                }
            }
            Outcome::Done(Done::Sections(report)) => {
                if self.project.store_sections(Arc::clone(&report), f.rev) {
                    self.st.last_seconds = Some(f.seconds);
                    self.log(
                        Severity::Info,
                        trf(lang, Key::JournalSectionsDone, &[&secs]),
                    );
                    self.journal
                        .push_diagnostics(now_seconds(), &report.diagnostics, lang);
                    for s in &report.sections {
                        let name = crate::core::sections::result_label(s, lang);
                        self.journal.push_section_diagnostics(
                            now_seconds(),
                            &name,
                            &s.report.diagnostics,
                            lang,
                        );
                    }
                    for line in crate::core::sections::governing_lines(&report, lang) {
                        self.log(Severity::Info, line);
                    }
                    if self.capture.is_none() {
                        self.st.bottom_tab = BottomTab::Sections;
                    }
                    self.status(tr(lang, Key::StatusDone).into());
                } else {
                    self.stale();
                }
            }
            Outcome::Done(Done::ThreeD(report)) => {
                if self.project.store_3d(f.section, Arc::clone(&report), f.rev) {
                    self.log(Severity::Info, trf(lang, Key::Journal3dDone, &[&secs]));
                    self.journal
                        .push_diagnostics(now_seconds(), &report.diagnostics, lang);
                    for line in crate::core::three_d_form::journal_lines(&report, lang) {
                        self.log(Severity::Info, line);
                    }
                    if self.capture.is_none() {
                        self.st.right_tab = RightTab::ThreeD;
                    }
                    self.status(tr(lang, Key::StatusDone).into());
                } else {
                    self.stale();
                }
            }
            Outcome::Done(Done::YieldDesign(report)) => {
                if self
                    .project
                    .store_yield(f.section, Arc::clone(&report), f.rev)
                {
                    self.log(Severity::Info, trf(lang, Key::JournalYieldDone, &[&secs]));
                    self.journal
                        .push_diagnostics(now_seconds(), &report.diagnostics, lang);
                    for line in crate::core::yield_form::journal_lines(&report, lang) {
                        self.log(Severity::Info, line);
                    }
                    if self.capture.is_none() {
                        self.st.right_tab = RightTab::Yield;
                    }
                    self.status(tr(lang, Key::StatusDone).into());
                } else {
                    self.stale();
                }
            }
            Outcome::Cancelled => {
                self.log(Severity::Warning, tr(lang, Key::StatusCancelled).into());
                self.status(tr(lang, Key::StatusCancelled).into());
            }
            Outcome::Failed(slope::Error::Invalid(diags)) => {
                self.journal.push_diagnostics(now_seconds(), &diags, lang);
                let first = diags
                    .first()
                    .map(|d| diagnostic_text(d, lang))
                    .unwrap_or_default();
                self.status(trf(lang, Key::StatusFailed, &[&first]));
            }
            Outcome::Failed(e) => {
                let msg = trf(lang, Key::StatusFailed, &[&e.to_string()]);
                self.log(Severity::Error, msg.clone());
                self.status(msg);
            }
            Outcome::Panicked(p) => {
                let msg = trf(lang, Key::StatusPanic, &[&p]);
                self.log(Severity::Error, msg.clone());
                self.status(msg);
            }
        }
        self.st.journal_to_end = true;
    }

    fn stale(&mut self) {
        let lang = self.lang();
        self.log(Severity::Warning, tr(lang, Key::JournalStale).into());
        self.status(tr(lang, Key::JournalStale).into());
    }

    fn next_capture_job(&mut self, ctx: &egui::Context) {
        if self.runner.busy() {
            return;
        }
        let Some(c) = &mut self.capture else {
            return;
        };
        if c.jobs.is_empty() {
            return;
        }
        let kind = c.jobs.remove(0);
        self.run(kind, ctx);
    }

    fn action(&mut self, a: Action, ctx: &egui::Context) {
        let lang = self.lang();
        let open = self.project.is_open();
        match a {
            Action::New => self.guarded(Pending::New),
            Action::Open => self.guarded(Pending::Open),
            Action::Example(n) => self.guarded(Pending::Example(n)),
            Action::Save if open => {
                self.save();
            }
            Action::SaveAs if open => self.open_file_dialog(FileTask::SaveAs),
            Action::ImportDxf if open => self.open_file_dialog(FileTask::ImportDxf),
            Action::ImportSection if open => self.open_file_dialog(FileTask::ImportSection),
            Action::ExportPng if open => self.open_file_dialog(FileTask::ExportPng),
            Action::ExportCsv if self.project.results().is_some() => {
                self.open_file_dialog(FileTask::ExportCsv)
            }
            Action::ExportProbaCsv if self.project.probabilistic().is_some() => {
                self.open_file_dialog(FileTask::ExportProbaCsv)
            }
            Action::ExportSvg if open => self.open_file_dialog(FileTask::ExportSvg),
            Action::ExportDxf if open => self.open_file_dialog(FileTask::ExportDxf),
            Action::ExportNoteHtml if open => self.open_file_dialog(FileTask::ExportNoteHtml),
            Action::ExportNotePdf if open => self.open_file_dialog(FileTask::ExportNotePdf),
            Action::Quit => self.guarded(Pending::Quit),
            Action::Undo => {
                if let Some(l) = self.project.undo(lang) {
                    self.prune_selection();
                    let msg = trf(lang, Key::JournalUndo, &[&l]);
                    self.log(Severity::Info, msg.clone());
                    self.status(msg);
                }
            }
            Action::Redo => {
                if let Some(l) = self.project.redo(lang) {
                    self.prune_selection();
                    let msg = trf(lang, Key::JournalRedo, &[&l]);
                    self.log(Severity::Info, msg.clone());
                    self.status(msg);
                }
            }
            Action::Palette => self.dialog = Some(Dialog::Palette(Palette::default())),
            Action::Delete if open => {
                if let Some(i) = self.st.load {
                    let sit = self.st.situation_id(&self.project);
                    match crate::core::edit::delete_load(self.project.model(), sit, i) {
                        Ok(c) => {
                            self.st.load = None;
                            self.execute(c, false, None);
                        }
                        Err(e) => self.status(e.message(lang)),
                    }
                } else if let Some(c) =
                    Command::delete_many(self.project.model(), &self.st.selection)
                {
                    self.execute(c, false, None);
                }
            }
            Action::AddPoint
            | Action::AddSoil
            | Action::AddRegion
            | Action::AddWaterLine
            | Action::AddReinforcement
            | Action::AddSituation
                if open =>
            {
                let f = match a {
                    Action::AddPoint => Family::Points,
                    Action::AddSoil => Family::Soils,
                    Action::AddRegion => Family::Regions,
                    Action::AddWaterLine => Family::WaterLines,
                    Action::AddReinforcement => Family::Reinforcements,
                    _ => Family::Situations,
                };
                let pts: Vec<u32> = self
                    .st
                    .selection
                    .iter()
                    .filter_map(|t| match t {
                        Target::Point(i) => Some(*i),
                        _ => None,
                    })
                    .collect();
                match tables::add_row(self.project.model(), f, &pts, lang) {
                    Some(c) => {
                        self.st.table_family = f;
                        self.execute(c, false, None)
                    }
                    None => self.log(
                        Severity::Warning,
                        tr(lang, Key::JournalRegionNeedsPoints).into(),
                    ),
                }
            }
            Action::Run => self.run(JobKind::Analysis, ctx),
            Action::RunStaged => self.run(JobKind::Staged, ctx),
            Action::RunProbabilistic => self.run(JobKind::Probabilistic, ctx),
            Action::RunSections => self.run(JobKind::Sections, ctx),
            Action::Run3d => self.run(JobKind::ThreeD, ctx),
            Action::RunYield => self.run(JobKind::YieldDesign, ctx),
            Action::Cancel => self.runner.cancel(),
            Action::Diagnose if open => {
                let diags = if self.project.is_project() {
                    slope::validate_project(self.project.study())
                } else {
                    slope::validate(self.project.model())
                };
                if diags.is_empty() {
                    self.log(Severity::Info, tr(lang, Key::JournalDiagOk).into());
                } else {
                    self.log(
                        Severity::Info,
                        trf(lang, Key::JournalDiagCount, &[&diags.len().to_string()]),
                    );
                    self.journal.push_diagnostics(now_seconds(), &diags, lang);
                }
                self.st.bottom_tab = BottomTab::Journal;
            }
            Action::Fit => {
                self.st.zoom = 1.0;
                self.st.pan = (0.0, 0.0);
            }
            Action::ToggleFsMap => self.st.show_map = !self.st.show_map,
            Action::ToggleSlices => self.st.show_slices = !self.st.show_slices,
            Action::ToggleTrials => self.st.show_trials = !self.st.show_trials,
            Action::Tool(t) => {
                self.st.tool = t;
                self.st.draft = Draft::None;
                self.status(tr(lang, t.hint()).into());
            }
            Action::Pixel(n) => {
                self.st.pixel = i32::from(n.clamp(1, 4));
                let v = self.st.pixel;
                self.store_prefs(|p| p.pixel = v);
            }
            Action::UiScale(n) => {
                self.st.scale = n.clamp(1, 2);
                let v = self.st.scale;
                self.store_prefs(|p| p.ui_scale = v);
            }
            Action::LangFr | Action::LangEn => {
                self.st.lang = if a == Action::LangFr {
                    Lang::Fr
                } else {
                    Lang::En
                };
                let v = self.st.lang;
                self.store_prefs(|p| p.lang = v);
            }
            Action::ToggleSharp => {
                self.st.look = match self.st.look {
                    Look::Pixel => Look::Sharp,
                    Look::Sharp => Look::Pixel,
                };
                let v = self.st.look;
                self.store_prefs(|p| p.look = v);
            }
            Action::Preferences => self.dialog = Some(Dialog::Preferences),
            Action::About => self.dialog = Some(Dialog::About),
            Action::Licenses => self.dialog = Some(Dialog::Licenses),
            _ => {}
        }
    }

    fn store_prefs(&mut self, change: impl FnOnce(&mut Preferences)) {
        change(&mut self.prefs);
        let Some(path) = self.prefs_file.clone() else {
            return;
        };
        let res = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, self.prefs.to_json()));
        if let Err(e) = res {
            let msg = trf(self.lang(), Key::PrefNotStored, &[&e.to_string()]);
            self.log(Severity::Warning, msg);
        }
    }

    fn file_chosen(&mut self, task: FileTask, path: PathBuf) {
        let lang = self.lang();
        if let Some(kind) = task.export() {
            self.write_export(kind, &path);
            return;
        }
        match task {
            FileTask::Open => self.open_path(&path),
            FileTask::ImportDxf => self.read_dxf(path),
            FileTask::ImportSection => self.import_section(&path),
            FileTask::ImportGridCsv | FileTask::ImportAccelerogram => self.read_csv(task, &path),
            FileTask::SaveAs => {
                let ok = self.save_to(&path);
                if ok && self.pending == Some(Pending::Quit) {
                    self.quitting = true;
                }
            }
            FileTask::ExportPng if self.st.look == Look::Sharp => {
                self.export_shot = Some((path, Arc::new(Mutex::new(None)), false));
            }
            FileTask::ExportPng => {
                let res = self
                    .view
                    .canvas()
                    .map(|c| c.upscale(self.st.pixel).to_png(&path));
                if let Some(r) = res {
                    self.report_written(&path, r);
                }
            }

            FileTask::ExportSvg
            | FileTask::ExportDxf
            | FileTask::ExportNoteHtml
            | FileTask::ExportNotePdf => {}
            FileTask::ExportCsv => {
                if let Some(t) = result_tables::current_table(&self.project, &self.st) {
                    let res = std::fs::write(&path, t.to_csv(lang));
                    self.report_written(&path, res);
                }
            }
            FileTask::ExportProbaCsv => {
                if let Some(r) = self.project.probabilistic() {
                    let res = std::fs::write(&path, crate::core::proba::values_csv(r, lang));
                    self.report_written(&path, res);
                }
            }
        }
    }

    fn import_section(&mut self, path: &Path) {
        let lang = self.lang();
        let name = path.display().to_string();
        let stem = path
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let res = std::fs::read_to_string(path)
            .map_err(|e| trf(lang, Key::CliReadError, &[&name, &e.to_string()]))
            .and_then(|text| {
                crate::core::sections::import(&self.project, &text, &stem)
                    .map_err(|e| format!("{name} : {e}"))
            });
        match res {
            Ok(e) => {
                let before = self.project.revision();
                self.execute_study(e, None);
                if self.project.revision() != before {
                    self.log(
                        Severity::Info,
                        trf(lang, Key::JournalSectionImported, &[&name]),
                    );
                    self.st.bottom_tab = BottomTab::Sections;
                }
            }
            Err(msg) => {
                self.log(Severity::Error, msg.clone());
                self.status(msg);
            }
        }
    }

    fn read_csv(&mut self, task: FileTask, path: &Path) {
        let lang = self.lang();
        let name = path.display().to_string();
        let text = match std::fs::read(path) {
            Ok(b) => String::from_utf8(b.clone())
                .unwrap_or_else(|_| b.iter().map(|c| char::from(*c)).collect()),
            Err(e) => {
                let msg = trf(lang, Key::CliReadError, &[&name, &e.to_string()]);
                self.log(Severity::Error, msg.clone());
                self.status(msg);
                return;
            }
        };
        let m = self.project.model();
        let res = match task {
            FileTask::ImportGridCsv => {
                crate::core::pore_grid::import_points(m, self.st.grid_edit, &text)
                    .map_err(|e| e.message(lang))
            }
            _ => match self.st.situation_id(&self.project) {
                Some(sit) => crate::core::situation_form::import_accelerogram(
                    m,
                    sit,
                    &text,
                    self.st.acc_in_g,
                )
                .map_err(|e| e.message(lang)),
                None => Ok(None),
            },
        };
        match res {
            Ok(Some(c)) => self.execute(c, false, None),
            Ok(None) => {}
            Err(msg) => {
                let msg = format!("{name} : {msg}");
                self.log(Severity::Error, msg.clone());
                self.status(msg);
            }
        }
    }

    fn read_dxf(&mut self, path: PathBuf) {
        let lang = self.lang();
        let name = path.display().to_string();
        let parsed = std::fs::read(&path)
            .map_err(|e| trf(lang, Key::CliReadError, &[&name, &e.to_string()]))
            .and_then(|bytes| {
                let text = String::from_utf8(bytes.clone())
                    .unwrap_or_else(|_| bytes.iter().map(|b| char::from(*b)).collect());
                crate::core::dxf_import::parse(&text).map_err(|e| e.message(&name, lang))
            });
        match parsed {
            Ok(d) => {
                let dlg = dialogs::DxfImport::new(path, d, self.project.model(), lang);
                self.dialog = Some(Dialog::DxfImport(Box::new(dlg)));
            }
            Err(msg) => {
                self.log(Severity::Error, msg.clone());
                self.status(msg);
            }
        }
    }

    fn native_step(&mut self, ctx: &egui::Context) {
        let Some((d, _)) = &self.native else {
            return;
        };
        match d.poll() {
            DialogOutcome::Pending => ctx.request_repaint_after(Duration::from_millis(50)),
            DialogOutcome::Chosen(p) => {
                let task = d.task;
                self.native = None;
                self.file_chosen(task, p);
            }
            DialogOutcome::Cancelled => {
                self.native = None;
                if self.pending == Some(Pending::Quit) {
                    self.pending = None;
                }
            }
            DialogOutcome::Unavailable => {
                if let Some((_, fallback)) = self.native.take() {
                    self.dialog = Some(Dialog::File(fallback));
                }
            }
        }
    }

    fn write_export(&mut self, kind: ExportKind, path: &Path) {
        let lang = self.lang();
        let p = &self.project;
        let (w, h) = self.view.list().map_or((640, 400), |l| (l.width, l.height));
        let date = crate::clock::note_date(lang);
        let file = p
            .path()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned());
        let input = ExportInput {
            model: p.model(),
            report: p.results().map(|r| &**r),
            staged: p.staged().map(|r| &**r),
            probabilistic: p.probabilistic().map(|r| &**r),
            sections: p.is_project().then(|| SectionsNote {
                title: &p.study().title,
                rows: sections::section_rows(p, lang),
                report: p.sections_report().map(|r| &**r),
            }),
            three_d: p.setting_3d().map(|t| (t, p.report_3d().map(|r| &**r))),
            yield_design: p.yield_report().map(|r| &**r),
            result: self.st.method_result(p),
            view: view_panel::view_options(p, &self.st),
            size: (w, h),
            date: &date,
            file: file.as_deref(),
            lang,
        };
        let bytes = export(kind, &input);
        let res = std::fs::write(path, bytes);
        self.report_written(path, res);
    }

    fn report_written(&mut self, path: &Path, res: std::io::Result<()>) {
        let lang = self.lang();
        let name = path.display().to_string();
        match res {
            Ok(()) => {
                let msg = trf(lang, Key::StatusWritten, &[&name]);
                self.log(Severity::Info, msg.clone());
                self.status(msg);
            }
            Err(e) => {
                let msg = trf(lang, Key::CliWriteError, &[&name, &e.to_string()]);
                self.log(Severity::Error, msg.clone());
                self.status(msg);
            }
        }
    }

    fn export_step(&mut self, ctx: &egui::Context) {
        let Some((path, slot, requested)) = &mut self.export_shot else {
            return;
        };
        if !*requested {
            let s = Arc::clone(slot);
            let waker = ctx.clone();
            ctx.request_screenshot(move |img| {
                if let Ok(mut g) = s.lock() {
                    *g = Some(img);
                }
                waker.request_repaint();
            });
            *requested = true;
            return;
        }
        let got = slot.lock().ok().and_then(|mut g| g.take());
        let Some(img) = got else {
            return;
        };
        let path = path.clone();
        self.export_shot = None;
        let res = match self.view.rect() {
            Some(r) => write_png(&crop(&img, r, ctx.pixels_per_point()), &path),
            None => Ok(()),
        };
        self.report_written(&path, res);
    }

    fn handle(&mut self, msgs: Vec<Msg>, ctx: &egui::Context) {
        for m in msgs {
            match m {
                Msg::Action(a) => self.action(a, ctx),
                Msg::Select(t, toggle) => self.select(t, toggle),
                Msg::Execute(c, merge) => self.execute(c, merge, None),
                Msg::ExecuteFrom(c, k, text) => self.execute(c, false, Some((k, text))),
                Msg::Refused(k, text, msg) => {
                    self.st.bad = Some(k);
                    self.st.edit = Some((k, text));
                    self.log(Severity::Error, msg.clone());
                    self.status(msg);
                }
                Msg::OpenRecent(p) => self.guarded(Pending::Recent(p)),
                Msg::SelectLoad(i) => {
                    self.st.selection.clear();
                    self.st.load = i;
                    if i.is_some() {
                        self.st.loads_tab = true;
                    }
                }
                Msg::DrawRefused(text) => {
                    let msg = trf(self.lang(), Key::EditDrawRefused, &[&text]);
                    self.log(Severity::Error, msg.clone());
                    self.status(msg);
                }
                Msg::Status(text) => self.status(text),
                Msg::OpenFile(task) => self.open_file_dialog(task),
                Msg::Study(e) => self.execute_study(e, None),
                Msg::StudyFrom(e, k, text) => self.execute_study(e, Some((k, text))),
                Msg::SelectSection(i) => self.select_section(i),
                Msg::ExportTable => {
                    self.st.result_tab = match self.st.result_tab {
                        ResultTab::Surfaces => ResultTab::Surfaces,
                        t => t,
                    };
                    self.open_file_dialog(FileTask::ExportCsv);
                }
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context, out: &mut Vec<Msg>) {
        if self.dialog.is_some() {
            return;
        }
        let typing = ctx.text_edit_focused();
        let cmd = Modifiers::COMMAND;
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let hit = |m: Modifiers, k: egui::Key| {
            ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)))
        };
        let mut acts = Vec::new();
        if hit(cmd_shift, egui::Key::P) {
            acts.push(Action::Palette);
        }
        if hit(cmd, egui::Key::Comma) {
            acts.push(Action::Preferences);
        }
        if hit(cmd_shift, egui::Key::S) {
            acts.push(Action::SaveAs);
        }
        if hit(cmd_shift, egui::Key::Z) {
            acts.push(Action::Redo);
        }
        if hit(cmd, egui::Key::N) {
            acts.push(Action::New);
        }
        if hit(cmd, egui::Key::O) {
            acts.push(Action::Open);
        }
        if hit(cmd, egui::Key::S) {
            acts.push(Action::Save);
        }
        if hit(cmd, egui::Key::Q) {
            acts.push(Action::Quit);
        }
        if !typing {
            if hit(cmd, egui::Key::Z) {
                acts.push(Action::Undo);
            }
            if hit(cmd, egui::Key::Y) {
                acts.push(Action::Redo);
            }
        }
        if hit(Modifiers::NONE, egui::Key::F5) {
            acts.push(Action::Run);
        }
        if hit(Modifiers::NONE, egui::Key::F6) {
            acts.push(Action::RunStaged);
        }
        if hit(Modifiers::NONE, egui::Key::F7) {
            acts.push(Action::RunProbabilistic);
        }
        if hit(Modifiers::NONE, egui::Key::F8) {
            acts.push(Action::RunSections);
        }
        if hit(Modifiers::NONE, egui::Key::F9) {
            acts.push(Action::Run3d);
        }
        if hit(Modifiers::NONE, egui::Key::F10) {
            acts.push(Action::RunYield);
        }
        if !typing {
            for (k, a) in [
                (egui::Key::Delete, Action::Delete),
                (egui::Key::F, Action::Fit),
                (egui::Key::M, Action::ToggleFsMap),
                (egui::Key::T, Action::ToggleSlices),
                (egui::Key::S, Action::Tool(Tool::Select)),
                (egui::Key::P, Action::Tool(Tool::Point)),
                (egui::Key::R, Action::Tool(Tool::Region)),
                (egui::Key::W, Action::Tool(Tool::Water)),
                (egui::Key::L, Action::Tool(Tool::Load)),
                (egui::Key::N, Action::Tool(Tool::Reinforcement)),
            ] {
                if hit(Modifiers::NONE, k) {
                    acts.push(a);
                }
            }
            if hit(Modifiers::NONE, egui::Key::Escape) {
                if self.runner.busy() {
                    acts.push(Action::Cancel);
                } else if !self.st.draft.is_empty() {
                    self.st.draft = Draft::None;
                } else {
                    out.push(Msg::Select(Vec::new(), false));
                }
            }
        }
        out.extend(acts.into_iter().map(Msg::Action));
    }

    fn status_bar(&mut self, ui: &mut Ui, out: &mut Vec<Msg>) {
        let lang = self.lang();
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(&self.st.status).color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(4.0);
                if let Some(p) = self.runner.progress() {
                    if ui.button(tr(lang, Key::BtnStop)).clicked() {
                        out.push(Msg::Action(Action::Cancel));
                    }
                    progress_bar(ui, p as f32);
                    ui.add_space(8.0);
                }
                let sel = match self.st.selection.as_slice() {
                    [] => String::new(),
                    [t] => trf(
                        lang,
                        Key::SelectionOne,
                        &[&crate::core::journal::entity_name(*t, lang)],
                    ),
                    many => trf(lang, Key::SelectionMany, &[&many.len().to_string()]),
                };
                if !sel.is_empty() {
                    ui.label(RichText::new(sel).color(TEXT_SOFT));
                    ui.add_space(16.0);
                }
                if let Some((x, z)) = self.st.hover {
                    ui.label(
                        RichText::new(crate::core::pick::hover_text(x, z, lang)).color(TEXT_SOFT),
                    );
                    ui.add_space(16.0);
                }
                if let Some(r) = self.st.method_result(&self.project) {
                    let _ = format_count(r.trials.len() as u64, lang);
                }
            });
        });
    }

    fn bottom_dock(&mut self, ui: &mut Ui, out: &mut Vec<Msg>) {
        let lang = self.lang();
        let tabs = [
            BottomTab::Journal,
            BottomTab::Tables,
            BottomTab::ResultTables,
            BottomTab::Phasing,
            BottomTab::Probabilistic,
            BottomTab::Grids,
            BottomTab::Sections,
        ];
        let labels: Vec<String> = [
            Key::TabJournal,
            Key::TabTables,
            Key::TabResultTables,
            Key::TabPhasing,
            Key::TabProbabilistic,
            Key::TabGrids,
            Key::TabSections,
        ]
        .iter()
        .map(|k| tr(lang, *k).to_string())
        .collect();
        let sel = tabs
            .iter()
            .position(|t| *t == self.st.bottom_tab)
            .unwrap_or(0);
        egui::Panel::bottom("bottom_tabs")
            .resizable(false)
            .show_separator_line(true)
            .frame(egui::Frame::new().fill(PANEL).inner_margin(egui::Margin {
                left: 0,
                right: 0,
                top: 2,
                bottom: 0,
            }))
            .show(ui, |ui| {
                if let Some(i) = tab_bar(ui, &labels, sel) {
                    self.st.bottom_tab = tabs[i];
                }
            });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            dock_title(ui, &labels[sel]);
            match self.st.bottom_tab {
                BottomTab::Journal => journal_panel::show(ui, &self.journal, &mut self.st, out),
                BottomTab::Tables => {
                    if self.project.is_open() {
                        tables_panel::show(ui, &self.project, &mut self.st, out)
                    }
                }
                BottomTab::ResultTables => {
                    if self.project.is_open() {
                        result_tables::show(ui, &self.project, &mut self.st, out)
                    }
                }
                BottomTab::Phasing => {
                    if self.project.is_open() {
                        phasing_panel::show(ui, &self.project, &mut self.st, out)
                    }
                }
                BottomTab::Probabilistic => {
                    if self.project.is_open() {
                        proba_panel::show(ui, &self.project, &mut self.st, out)
                    }
                }
                BottomTab::Grids => {
                    if self.project.is_open() {
                        grid_panel::show(ui, &self.project, &mut self.st, out)
                    }
                }
                BottomTab::Sections => {
                    if self.project.is_open() {
                        sections_panel::show(ui, &self.project, &mut self.st, out)
                    }
                }
            }
        });
    }

    fn left_dock(&mut self, ui: &mut Ui, out: &mut Vec<Msg>) {
        let lang = self.lang();

        let inspector_h = (ui.available_height() * 0.45).max(200.0);
        egui::Panel::bottom("inspector")
            .resizable(true)
            .default_size(inspector_h)
            .frame(egui::Frame::new().fill(BG))
            .show(ui, |ui| {
                dock_title(ui, tr(lang, Key::PanelInspector));
                if self.project.is_open() {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            inspector::show(ui, &self.project, &mut self.st, out)
                        });
                }
            });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            dock_title(ui, tr(lang, Key::PanelModel));
            if self.project.is_open() {
                egui::Frame::new()
                    .stroke(egui::Stroke::new(BORDER_W, BORDER))
                    .inner_margin(2)
                    .show(ui, |ui| tree_panel::show(ui, &self.project, &self.st, out));
            }
        });
    }

    fn right_dock(&mut self, ui: &mut Ui, out: &mut Vec<Msg>) {
        let lang = self.lang();
        dock_title(ui, tr(lang, Key::PanelResults));
        if self.project.is_open() {
            results_panel::show(ui, &self.project, &mut self.st, out);
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, out: &mut Vec<Msg>) {
        let lang = self.lang();
        let Some(d) = &mut self.dialog else {
            return;
        };
        match d {
            Dialog::File(fd) => match dialogs::file_dialog(ctx, fd, lang) {
                Answer::Pending => {}
                Answer::Cancel => {
                    self.dialog = None;
                    if self.pending == Some(Pending::Quit) {
                        self.pending = None;
                    }
                }
                Answer::Done(p) => {
                    let task = fd.task;
                    self.dialog = None;
                    self.file_chosen(task, p);
                }
            },
            Dialog::Unsaved => {
                let name = self.project.name(lang);
                match dialogs::unsaved(ctx, &name, lang) {
                    Answer::Pending => {}
                    Answer::Cancel => {
                        self.dialog = None;
                        self.pending = None;
                    }
                    Answer::Done(save) => {
                        self.dialog = None;
                        let p = self.pending.clone();
                        if save {
                            if self.save() {
                                if let Some(p) = self.pending.take() {
                                    self.do_pending(p);
                                }
                            }
                        } else if let Some(p) = p {
                            self.pending = None;
                            self.do_pending(p);
                        }
                    }
                }
            }
            Dialog::About => {
                let text = trf(lang, Key::AboutText, &[env!("CARGO_PKG_VERSION")]);
                if let Answer::Cancel = dialogs::message(ctx, tr(lang, Key::ActAbout), &text, lang)
                {
                    self.dialog = None;
                }
            }
            Dialog::Licenses => {
                if let Answer::Cancel = dialogs::message(
                    ctx,
                    tr(lang, Key::ActLicenses),
                    tr(lang, Key::LicensesText),
                    lang,
                ) {
                    self.dialog = None;
                }
            }
            Dialog::Preferences => {
                let view = dialogs::PrefsView {
                    look: self.st.look,
                    pixel: self.st.pixel,
                    scale: self.st.scale,
                    lang,
                    file: self.prefs_file.as_deref(),
                };
                let mut acts = Vec::new();
                if let Answer::Cancel = dialogs::preferences(ctx, &view, &mut acts) {
                    self.dialog = None;
                }
                out.extend(acts.into_iter().map(Msg::Action));
            }
            Dialog::DxfImport(d) => match dialogs::dxf_import(ctx, d, self.project.model(), lang) {
                Answer::Pending => {}
                Answer::Cancel => self.dialog = None,
                Answer::Done(plan) => {
                    let file = d.file();
                    self.dialog = None;
                    let c = crate::core::dxf_import::command(self.project.model(), &plan, &file);
                    let before = self.project.revision();
                    self.execute(c, false, None);
                    if self.project.revision() != before {
                        let msg = trf(
                            lang,
                            Key::JournalDxfImported,
                            &[
                                &file,
                                &plan.regions.to_string(),
                                &plan.points.to_string(),
                                &plan.water_lines.to_string(),
                            ],
                        );
                        self.log(Severity::Info, msg);
                    }
                }
            },
            Dialog::Palette(p) => {
                let actions = Action::palette(EXAMPLES);
                match dialogs::palette(ctx, p, &actions, lang) {
                    Answer::Pending => {}
                    Answer::Cancel => self.dialog = None,
                    Answer::Done(a) => {
                        self.dialog = None;
                        out.push(Msg::Action(a));
                    }
                }
            }
        }
    }

    fn capture_step(&mut self, ctx: &egui::Context) {
        let Some(c) = &mut self.capture else {
            return;
        };
        c.frames += 1;
        let timeout = c.started.elapsed() > Duration::from_secs(300);
        let pending = !c.jobs.is_empty();
        let waiting = c.run && (self.runner.busy() || pending) && !timeout;
        if waiting {
            if pending && !self.runner.busy() {
                self.next_capture_job(ctx);
            }
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        c.settled += 1;
        let got = c.shot.lock().ok().and_then(|mut s| s.take());
        if let Some(img) = got {
            let msg = match write_png(&img, &c.out) {
                Ok(()) => format!(
                    "{} ({} × {} px)",
                    c.out.display(),
                    img.width(),
                    img.height()
                ),
                Err(e) => format!("{}: {e}", c.out.display()),
            };
            println!("{msg}");
            self.capture = None;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if c.settled >= 6 && !c.requested {
            let slot = Arc::clone(&c.shot);
            let waker = ctx.clone();
            ctx.request_screenshot(move |img| {
                if let Ok(mut s) = slot.lock() {
                    *s = Some(img);
                }
                waker.request_repaint();
            });
            c.requested = true;
        }
        ctx.request_repaint_after(Duration::from_millis(30));
    }
}

fn progress_bar(ui: &mut Ui, p: f32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(140.0, 14.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect(
        r,
        0.0,
        BG,
        egui::Stroke::new(BORDER_W, BORDER),
        egui::StrokeKind::Inside,
    );
    let inner = r.shrink(3.0);
    let w = inner.width() * p.clamp(0.0, 1.0);

    let mut x = inner.left();
    while x + 4.0 <= inner.left() + w {
        painter.rect_filled(
            egui::Rect::from_min_size(egui::pos2(x, inner.top()), egui::vec2(4.0, inner.height())),
            0.0,
            GREEN,
        );
        x += 5.0;
    }
}

fn crop(img: &ColorImage, rect: egui::Rect, ppp: f32) -> ColorImage {
    let [w, h] = img.resolution();
    let x0 = ((rect.min.x * ppp).round().max(0.0) as usize).min(w);
    let y0 = ((rect.min.y * ppp).round().max(0.0) as usize).min(h);
    let x1 = ((rect.max.x * ppp).round().max(0.0) as usize).clamp(x0, w);
    let y1 = ((rect.max.y * ppp).round().max(0.0) as usize).clamp(y0, h);
    let mut pixels = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        pixels.extend_from_slice(&img.pixels()[y * w + x0..y * w + x1]);
    }
    ColorImage::new([x1 - x0, y1 - y0], pixels)
}

fn write_png(img: &ColorImage, path: &Path) -> std::io::Result<()> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width() as u32, img.height() as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(std::io::Error::other)?;
        let data: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
        w.write_image_data(&data).map_err(std::io::Error::other)?;
    }
    std::fs::write(path, out)
}

impl eframe::App for SlopeApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.applied_look != self.st.look {
            theme::apply(&ctx, self.st.scale, self.st.look);
            self.applied_look = self.st.look;
            self.applied_scale = self.st.scale;
        }
        if self.applied_scale != self.st.scale {
            ctx.set_pixels_per_point(f32::from(self.st.scale));
            self.applied_scale = self.st.scale;
        }
        self.poll_runner();
        let mut out: Vec<Msg> = Vec::new();
        self.shortcuts(&ctx, &mut out);

        let title = self.project.window_title(self.lang());
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.project.dirty() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.guarded(Pending::Quit);
        }

        egui::Panel::top("menu_bar")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(2, 2)),
            )
            .show(ui, |ui| {
                let cx = MenuContext {
                    project: &self.project,
                    st: &self.st,
                    recent: &self.recent,
                    busy: self.runner.busy(),
                };
                menus::menu_bar(ui, &cx, &mut out);
            });
        egui::Panel::top("tool_bar")
            .frame(
                egui::Frame::new()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(4, 3)),
            )
            .show(ui, |ui| {
                menus::tool_bar(ui, &self.project, &mut self.st, &mut out)
            });
        egui::Panel::bottom("status_bar")
            .exact_size(theme::FONT_PX + 14.0)
            .frame(egui::Frame::new().fill(PANEL))
            .show(ui, |ui| self.status_bar(ui, &mut out));
        egui::Panel::bottom("bottom_dock")
            .resizable(true)
            .default_size(250.0)
            .size_range(90.0..=700.0)
            .frame(egui::Frame::new().fill(BG))
            .show(ui, |ui| self.bottom_dock(ui, &mut out));
        egui::Panel::left("left_dock")
            .resizable(true)
            .default_size(258.0)
            .size_range(160.0..=600.0)
            .frame(egui::Frame::new().fill(BG))
            .show(ui, |ui| self.left_dock(ui, &mut out));
        egui::Panel::right("right_dock")
            .resizable(true)
            .default_size(276.0)
            .size_range(180.0..=600.0)
            .frame(egui::Frame::new().fill(BG))
            .show(ui, |ui| self.right_dock(ui, &mut out));
        egui::CentralPanel::no_frame().show(ui, |ui| {
            view_panel::show(ui, &self.project, &mut self.st, &mut self.view, &mut out);
        });

        self.dialogs(&ctx, &mut out);
        self.native_step(&ctx);
        self.handle(out, &ctx);
        if self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if self.runner.busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.export_step(&ctx);
        self.capture_step(&ctx);
    }
}

pub fn icon() -> Option<egui::IconData> {
    let bytes: &[u8] = include_bytes!("../../assets/icon_64.png");
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()]
            .chunks(3)
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        _ => return None,
    };
    Some(egui::IconData {
        rgba,
        width: info.width,
        height: info.height,
    })
}

fn startup_prefs(args: &WindowArgs) -> (Preferences, Option<PathBuf>) {
    if args.capture.is_some() {
        return (Preferences::default(), None);
    }
    let file = prefs_path();
    let prefs = file
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| Preferences::from_json(&t))
        .unwrap_or_default();
    (prefs, file)
}

pub fn run(args: WindowArgs) -> eframe::Result {
    let lang = args.lang.unwrap_or_else(|| startup_prefs(&args).0.lang);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([args.size.0 as f32, args.size.1 as f32])
        .with_min_inner_size([800.0, 500.0])
        .with_title(tr(lang, Key::WindowName));
    if let Some(i) = icon() {
        viewport = viewport.with_icon(Arc::new(i));
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "slope-graphique",
        options,
        Box::new(move |cc| Ok(Box::new(SlopeApp::new(cc, &args)))),
    )
}
