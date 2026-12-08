use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use slope::{
    Calculation3d, Diagnostic, Extent, Level, Model, ProbabilisticReport, Project as Study,
    ProjectReport, ProjectSection, Report, Report3d, Slope3d, StagedReport, YieldDesignReport,
};

use super::commands::Command;
use super::i18n::{tr, trf, Key, Lang};

pub const HISTORY_LIMIT: usize = 200;

pub const RECENT_LIMIT: usize = 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setting3d {
    #[serde(default)]
    pub extent: Extent,
    pub calculation: Calculation3d,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileKind {
    #[default]
    Model,

    Slope3d,

    Project,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub study: Study,
    pub three_d: Vec<(u32, Setting3d)>,
}

impl State {
    pub fn setting(&self, section: u32) -> Option<&Setting3d> {
        self.three_d
            .iter()
            .find(|(s, _)| *s == section)
            .map(|(_, t)| t)
    }

    pub fn set_setting(&mut self, section: u32, t: Option<Setting3d>) {
        match (self.three_d.iter().position(|(s, _)| *s == section), t) {
            (Some(i), Some(t)) => self.three_d[i].1 = t,
            (Some(i), None) => {
                self.three_d.remove(i);
            }
            (None, Some(t)) => self.three_d.push((section, t)),
            (None, None) => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StudyEdit {
    pub label: Key,
    pub args: Vec<String>,
    pub after: State,
    pub focus: Option<u32>,
}

impl StudyEdit {
    pub fn label(&self, lang: Lang) -> String {
        let args: Vec<&str> = self.args.iter().map(String::as_str).collect();
        trf(lang, self.label, &args)
    }
}

#[derive(Clone, Debug)]
enum Label {
    Model(Command),
    Study(Key, Vec<String>),
}

impl Label {
    fn text(&self, lang: Lang) -> String {
        match self {
            Label::Model(c) => c.label(lang),
            Label::Study(k, args) => {
                let a: Vec<&str> = args.iter().map(String::as_str).collect();
                trf(lang, *k, &a)
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Entry {
    label: Label,
    before: State,
    after: State,

    section: u32,
    focus: u32,
}

#[derive(Debug, Default)]
pub struct Project {
    state: State,

    current: usize,

    model: Model,
    kind: FileKind,
    path: Option<PathBuf>,
    history: Vec<Entry>,
    pos: usize,

    saved: Option<usize>,
    revision: u64,

    switches: u64,

    results: (u64, Vec<(u32, Arc<Report>)>),

    staged: Option<(Arc<StagedReport>, u64, u32)>,
    probabilistic: Option<(Arc<ProbabilisticReport>, u64, u32)>,

    sections: Option<(Arc<ProjectReport>, u64)>,

    report_3d: Option<(Arc<Report3d>, u64, u32)>,

    yield_design: Option<(Arc<YieldDesignReport>, u64, u32)>,

    open: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Refused(pub Vec<Diagnostic>);

impl Refused {
    pub fn message(&self, lang: Lang) -> String {
        let msgs: Vec<String> = self
            .0
            .iter()
            .map(|d| super::journal::diagnostic_text(d, lang))
            .collect();
        trf(lang, Key::EditRefused, &[&msgs.join(" ; ")])
    }
}

type ErrorKey = (String, Vec<(slope::EntityKind, u32)>, Option<u32>, String);

fn error_key(d: &Diagnostic) -> ErrorKey {
    let extra = if d.code == "project.section_invalid" {
        let id: String = d
            .message
            .strip_prefix("section ")
            .map(|r| r.chars().take_while(char::is_ascii_digit).collect())
            .unwrap_or_default();
        let inner = d.message.split(": ").nth(1).unwrap_or_default().to_string();
        format!("{id} {inner}")
    } else {
        String::new()
    };
    (d.code.clone(), d.entities.clone(), d.situation, extra)
}

fn new_of(before: Vec<Diagnostic>, after: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut old: Vec<ErrorKey> = before
        .iter()
        .filter(|d| d.level == Level::Error)
        .map(error_key)
        .collect();
    let mut out = Vec::new();
    for d in after.into_iter().filter(|d| d.level == Level::Error) {
        let k = error_key(&d);
        match old.iter().position(|o| *o == k) {
            Some(i) => {
                old.swap_remove(i);
            }
            None => out.push(d),
        }
    }
    out
}

pub fn new_errors(before: &Model, after: &Model) -> Vec<Diagnostic> {
    new_of(slope::validate(before), slope::validate(after))
}

pub fn new_project_errors(before: &Study, after: &Study) -> Vec<Diagnostic> {
    new_of(
        slope::validate_project(before),
        slope::validate_project(after),
    )
}

pub const SETTING_CODES: [&str; 5] = [
    "three_d.no_method",
    "three_d.method_unsupported",
    "three_d.columns_too_few",
    "three_d.extent_invalid",
    "three_d.surface_invalid",
];

pub fn slope3d_of(state: &State, section: u32) -> Option<Slope3d> {
    let t = state.setting(section)?;
    Some(Slope3d {
        version: slope::three_d::SLOPE3D_FILE_VERSION,
        model: state.study.section_model(section)?,
        extent: t.extent,
        calculation: t.calculation.clone(),
    })
}

fn setting_errors(state: &State, section: u32) -> Vec<Diagnostic> {
    slope3d_of(state, section)
        .map(|p| {
            slope::validate_3d(&p)
                .into_iter()
                .filter(|d| SETTING_CODES.contains(&d.code.as_str()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn split(study: &mut Study, i: usize, m: &Model) {
    let Some(sec) = study.sections.get(i) else {
        return;
    };
    let own: Vec<u32> = sec.model.soils.iter().map(|s| s.id).collect();
    let shared: Vec<u32> = study.soils.iter().map(|s| s.id).collect();
    let is_shared = |id: u32| shared.contains(&id) && !own.contains(&id);
    let mut model = m.clone();
    model.soils.retain(|s| !is_shared(s.id));
    let mut soils = Vec::with_capacity(study.soils.len());
    for s in &study.soils {
        if !is_shared(s.id) {
            soils.push(s.clone());
        } else if let Some(new) = m.soil(s.id) {
            soils.push(new.clone());
        }
    }
    study.soils = soils;
    study.sections[i].model = model;
}

pub fn parse_document(text: &str) -> Result<(State, FileKind), String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let obj = v.as_object();
    let has = |k: &str| obj.is_some_and(|o| o.contains_key(k));
    if has("sections") {
        let mut v = v;
        let mut three_d = Vec::new();
        if let Some(secs) = v.get_mut("sections").and_then(|s| s.as_array_mut()) {
            for s in secs {
                let id = s.get("id").and_then(serde_json::Value::as_u64);
                if let Some(t) = s.as_object_mut().and_then(|o| o.remove("three_d")) {
                    let t: Setting3d = serde_json::from_value(t).map_err(|e| e.to_string())?;
                    if let Some(id) = id {
                        three_d.push((id as u32, t));
                    }
                }
            }
        }
        let study: Study = serde_json::from_value(v).map_err(|e| e.to_string())?;
        Ok((State { study, three_d }, FileKind::Project))
    } else if has("model") && has("calculation") {
        let p = Slope3d::from_json(text).map_err(|e| e.to_string())?;
        let study = Study::from_models(vec![p.model]);
        let t = Setting3d {
            extent: p.extent,
            calculation: p.calculation,
        };
        Ok((
            State {
                study,
                three_d: vec![(1, t)],
            },
            FileKind::Slope3d,
        ))
    } else {
        let m = Model::from_json(text).map_err(|e| e.to_string())?;
        Ok((
            State {
                study: Study::from_models(vec![m]),
                three_d: Vec::new(),
            },
            FileKind::Model,
        ))
    }
}

pub fn write_document(state: &State, kind: FileKind) -> String {
    let one = state.study.sections.first();
    match (kind, one) {
        (FileKind::Model, Some(s)) => state
            .study
            .section_model(s.id)
            .unwrap_or_else(|| s.model.clone())
            .to_json(),
        (FileKind::Slope3d, Some(s)) => match slope3d_of(state, s.id) {
            Some(p) => p.to_json(),
            None => s.model.to_json(),
        },
        _ => {
            let mut v = serde_json::to_value(&state.study).expect("a study always serialises");
            if let Some(secs) = v.get_mut("sections").and_then(|s| s.as_array_mut()) {
                for s in secs {
                    let id = s.get("id").and_then(serde_json::Value::as_u64);
                    let t = id.and_then(|id| state.setting(id as u32));
                    if let (Some(t), Some(o)) = (t, s.as_object_mut()) {
                        o.insert(
                            "three_d".into(),
                            serde_json::to_value(t).expect("a setting always serialises"),
                        );
                    }
                }
            }
            serde_json::to_string_pretty(&v).expect("a study always serialises")
        }
    }
}

impl Project {
    pub fn empty() -> Project {
        Project::default()
    }

    pub fn new(model: Model) -> Project {
        Project::from_state(
            State {
                study: Study::from_models(vec![model]),
                three_d: Vec::new(),
            },
            FileKind::Model,
        )
    }

    pub fn from_state(state: State, kind: FileKind) -> Project {
        let mut p = Project {
            state,
            kind,
            saved: Some(0),
            open: true,
            ..Project::default()
        };
        p.refresh();
        p
    }

    pub fn open(path: &Path, lang: Lang) -> Result<Project, String> {
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path)
            .map_err(|e| trf(lang, Key::CliReadError, &[&name, &e.to_string()]))?;
        let (state, kind) =
            parse_document(&text).map_err(|e| trf(lang, Key::CliReadError, &[&name, &e]))?;
        if state.study.sections.is_empty() {
            return Err(trf(
                lang,
                Key::CliReadError,
                &[&name, tr(lang, Key::DiagProjectNoSection)],
            ));
        }
        let mut p = Project::from_state(state, kind);
        p.path = Some(path.to_path_buf());
        Ok(p)
    }

    pub fn file_kind(&self) -> FileKind {
        if self.kind == FileKind::Project || self.state.study.sections.len() > 1 {
            FileKind::Project
        } else if self.state.three_d.is_empty() {
            FileKind::Model
        } else {
            FileKind::Slope3d
        }
    }

    pub fn save(&mut self, path: &Path, lang: Lang) -> Result<(), String> {
        let name = path.display().to_string();
        let kind = self.file_kind();
        std::fs::write(path, write_document(&self.state, kind))
            .map_err(|e| trf(lang, Key::CliWriteError, &[&name, &e.to_string()]))?;
        if kind == FileKind::Project {
            self.kind = FileKind::Project;
        }
        self.path = Some(path.to_path_buf());
        self.saved = Some(self.pos);
        Ok(())
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn model(&self) -> &Model {
        &self.model
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn study(&self) -> &Study {
        &self.state.study
    }

    pub fn is_project(&self) -> bool {
        self.file_kind() == FileKind::Project
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn section(&self) -> Option<&ProjectSection> {
        self.state.study.sections.get(self.current)
    }

    pub fn section_id(&self) -> u32 {
        self.section().map_or(0, |s| s.id)
    }

    pub fn select_section(&mut self, i: usize) -> bool {
        if i >= self.state.study.sections.len() {
            return false;
        }
        if i != self.current {
            self.current = i;
            self.refresh();
        }
        true
    }

    pub fn setting_3d(&self) -> Option<&Setting3d> {
        self.state.setting(self.section_id())
    }

    pub fn slope3d(&self) -> Option<Slope3d> {
        slope3d_of(&self.state, self.section_id())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn stamp(&self) -> (u64, u64) {
        (self.revision, self.switches)
    }

    pub fn dirty(&self) -> bool {
        self.open && self.saved != Some(self.pos)
    }

    pub fn name(&self, lang: Lang) -> String {
        if let Some(n) = self.path.as_ref().and_then(|p| p.file_name()) {
            return n.to_string_lossy().into_owned();
        }
        let study = self.state.study.title.trim();
        let t = if self.is_project() && !study.is_empty() {
            study
        } else {
            self.model.title.trim()
        };
        if t.is_empty() {
            tr(lang, Key::Untitled).to_string()
        } else {
            t.to_string()
        }
    }

    pub fn window_title(&self, lang: Lang) -> String {
        if !self.open {
            return tr(lang, Key::WindowName).to_string();
        }
        let star = if self.dirty() { "*" } else { "" };
        trf(
            lang,
            Key::WindowTitle,
            &[&format!("{}{star}", self.name(lang))],
        )
    }

    fn refresh(&mut self) {
        let n = self.state.study.sections.len();
        self.current = self.current.min(n.saturating_sub(1));
        self.model = self
            .section()
            .and_then(|s| self.state.study.section_model(s.id))
            .unwrap_or_default();
        self.switches += 1;
    }

    fn focus(&mut self, id: u32) {
        if let Some(i) = self.state.study.sections.iter().position(|s| s.id == id) {
            self.current = i;
        }
    }

    pub fn execute(&mut self, c: Command, mergeable: bool) -> Result<(), Refused> {
        let mut m = self.model.clone();
        c.apply(&mut m);
        let new = new_errors(&self.model, &m);
        if !new.is_empty() {
            return Err(Refused(new));
        }
        let mut after = self.state.clone();
        split(&mut after.study, self.current, &m);
        let own_shared = self.section().is_some_and(|s| {
            s.model
                .soils
                .iter()
                .any(|x| self.state.study.soils.iter().any(|y| y.id == x.id))
        });
        if after.study.soils != self.state.study.soils || own_shared {
            let new = new_project_errors(&self.state.study, &after.study);
            if !new.is_empty() {
                return Err(Refused(new));
            }
        }
        let id = self.section_id();
        if self.state.setting(id).is_some() {
            let new = new_of(setting_errors(&self.state, id), setting_errors(&after, id));
            if !new.is_empty() {
                return Err(Refused(new));
            }
        }
        self.record(Label::Model(c), after, mergeable, id, id);
        Ok(())
    }

    pub fn execute_study(&mut self, e: StudyEdit) -> Result<(), Refused> {
        let new = new_project_errors(&self.state.study, &e.after.study);
        if !new.is_empty() {
            return Err(Refused(new));
        }
        for s in &e.after.study.sections {
            let t = e.after.setting(s.id);
            let changed = t != self.state.setting(s.id)
                || self.state.study.section_model(s.id) != e.after.study.section_model(s.id);
            if t.is_some() && changed {
                let new = new_of(
                    setting_errors(&self.state, s.id),
                    setting_errors(&e.after, s.id),
                );
                if !new.is_empty() {
                    return Err(Refused(new));
                }
            }
        }
        let id = self.section_id();
        let focus = e.focus.unwrap_or(id);
        self.record(Label::Study(e.label, e.args), e.after, false, id, focus);
        Ok(())
    }

    fn record(&mut self, label: Label, after: State, mergeable: bool, section: u32, focus: u32) {
        self.revision += 1;
        if mergeable
            && self.pos > 0
            && self.saved != Some(self.pos)
            && self.pos == self.history.len()
        {
            let e = &mut self.history[self.pos - 1];
            if let (Label::Model(prev), Label::Model(next)) = (&mut e.label, &label) {
                if e.section == section && prev.merge(next) {
                    e.after = after.clone();
                    self.state = after;
                    self.focus(focus);
                    self.refresh();
                    return;
                }
            }
        }
        let before = std::mem::replace(&mut self.state, after.clone());
        self.history.truncate(self.pos);
        if self.saved.is_some_and(|s| s > self.pos) {
            self.saved = None;
        }
        self.history.push(Entry {
            label,
            before,
            after,
            section,
            focus,
        });
        self.pos += 1;
        if self.history.len() > HISTORY_LIMIT {
            self.history.remove(0);
            self.pos -= 1;
            self.saved = match self.saved {
                Some(0) | None => None,
                Some(s) => Some(s - 1),
            };
        }
        self.focus(focus);
        self.refresh();
    }

    pub fn can_undo(&self) -> bool {
        self.pos > 0
    }

    pub fn can_redo(&self) -> bool {
        self.pos < self.history.len()
    }

    pub fn undo(&mut self, lang: Lang) -> Option<String> {
        if !self.can_undo() {
            return None;
        }
        self.pos -= 1;
        let e = &self.history[self.pos];
        let (label, section) = (e.label.text(lang), e.section);
        self.state = e.before.clone();
        self.revision += 1;
        self.focus(section);
        self.refresh();
        Some(label)
    }

    pub fn redo(&mut self, lang: Lang) -> Option<String> {
        if !self.can_redo() {
            return None;
        }
        let e = &self.history[self.pos];
        let (label, focus) = (e.label.text(lang), e.focus);
        self.state = e.after.clone();
        self.pos += 1;
        self.revision += 1;
        self.focus(focus);
        self.refresh();
        Some(label)
    }

    pub fn undo_label(&self, lang: Lang) -> Option<String> {
        self.can_undo()
            .then(|| self.history[self.pos - 1].label.text(lang))
    }

    pub fn redo_label(&self, lang: Lang) -> Option<String> {
        self.can_redo()
            .then(|| self.history[self.pos].label.text(lang))
    }

    pub fn store(&mut self, report: Arc<Report>, rev: u64) -> bool {
        let id = self.section_id();
        self.store_section(id, report, rev)
    }

    pub fn store_section(&mut self, section: u32, report: Arc<Report>, rev: u64) -> bool {
        if rev != self.revision {
            return false;
        }
        if self.results.0 != rev {
            self.results = (rev, Vec::new());
        }
        self.results.1.retain(|(s, _)| *s != section);
        self.results.1.push((section, report));
        true
    }

    pub fn results(&self) -> Option<&Arc<Report>> {
        self.results_of(self.section_id())
    }

    pub fn results_of(&self, section: u32) -> Option<&Arc<Report>> {
        if self.results.0 != self.revision {
            return None;
        }
        self.results
            .1
            .iter()
            .find(|(s, _)| *s == section)
            .map(|(_, r)| r)
    }

    pub fn store_sections(&mut self, report: Arc<ProjectReport>, rev: u64) -> bool {
        if rev != self.revision {
            return false;
        }
        for s in &report.sections {
            self.store_section(s.section, Arc::new(s.report.clone()), rev);
        }
        self.sections = Some((report, rev));
        true
    }

    pub fn sections_report(&self) -> Option<&Arc<ProjectReport>> {
        self.sections
            .as_ref()
            .filter(|(_, rev)| *rev == self.revision)
            .map(|(r, _)| r)
    }

    pub fn store_staged_of(&mut self, section: u32, report: Arc<StagedReport>, rev: u64) -> bool {
        if rev != self.revision {
            return false;
        }
        self.staged = Some((report, rev, section));
        true
    }

    pub fn store_staged(&mut self, report: Arc<StagedReport>, rev: u64) -> bool {
        let id = self.section_id();
        self.store_staged_of(id, report, rev)
    }

    pub fn staged(&self) -> Option<&Arc<StagedReport>> {
        let id = self.section_id();
        self.staged
            .as_ref()
            .filter(|(_, rev, s)| *rev == self.revision && *s == id)
            .map(|(r, _, _)| r)
    }

    pub fn store_probabilistic_of(
        &mut self,
        section: u32,
        report: Arc<ProbabilisticReport>,
        rev: u64,
    ) -> bool {
        if rev != self.revision {
            return false;
        }
        self.probabilistic = Some((report, rev, section));
        true
    }

    pub fn store_probabilistic(&mut self, report: Arc<ProbabilisticReport>, rev: u64) -> bool {
        let id = self.section_id();
        self.store_probabilistic_of(id, report, rev)
    }

    pub fn probabilistic(&self) -> Option<&Arc<ProbabilisticReport>> {
        let id = self.section_id();
        self.probabilistic
            .as_ref()
            .filter(|(_, rev, s)| *rev == self.revision && *s == id)
            .map(|(r, _, _)| r)
    }

    pub fn store_3d(&mut self, section: u32, report: Arc<Report3d>, rev: u64) -> bool {
        if rev != self.revision {
            return false;
        }
        self.report_3d = Some((report, rev, section));
        true
    }

    pub fn store_yield(&mut self, section: u32, report: Arc<YieldDesignReport>, rev: u64) -> bool {
        if rev != self.revision {
            return false;
        }
        self.yield_design = Some((report, rev, section));
        true
    }

    pub fn yield_report(&self) -> Option<&Arc<YieldDesignReport>> {
        let id = self.section_id();
        self.yield_design
            .as_ref()
            .filter(|(_, rev, s)| *rev == self.revision && *s == id)
            .map(|(r, _, _)| r)
    }

    pub fn report_3d(&self) -> Option<&Arc<Report3d>> {
        let id = self.section_id();
        self.report_3d
            .as_ref()
            .filter(|(_, rev, s)| *rev == self.revision && *s == id)
            .map(|(r, _, _)| r)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecentFiles(pub Vec<PathBuf>);

impl RecentFiles {
    pub fn push(&mut self, path: &Path) {
        self.0.retain(|p| p != path);
        self.0.insert(0, path.to_path_buf());
        self.0.truncate(RECENT_LIMIT);
    }

    pub fn remove(&mut self, path: &Path) {
        self.0.retain(|p| p != path);
    }

    pub fn to_text(&self) -> String {
        self.0
            .iter()
            .map(|p| format!("{}\n", p.display()))
            .collect()
    }

    pub fn from_text(text: &str) -> RecentFiles {
        let mut r = RecentFiles::default();
        for line in text.lines().rev() {
            let l = line.trim();
            if !l.is_empty() {
                r.push(Path::new(l));
            }
        }
        r
    }
}
