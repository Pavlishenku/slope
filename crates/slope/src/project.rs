use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::model::{Method, Model, Soil};
use crate::results::{Diagnostic, Level, Provenance, Report};
use crate::{Hooks, Request};

pub const PROJECT_FILE_VERSION: u32 = 1;

fn project_version() -> u32 {
    PROJECT_FILE_VERSION
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(default = "project_version")]
    pub version: u32,

    #[serde(default)]
    pub title: String,

    #[serde(default)]
    pub soils: Vec<Soil>,

    #[serde(default)]
    pub sections: Vec<ProjectSection>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: PROJECT_FILE_VERSION,
            title: String::new(),
            soils: Vec::new(),
            sections: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectSection {
    pub id: u32,

    #[serde(default)]
    pub name: String,

    #[serde(default)]
    pub station: Option<f64>,

    pub model: Model,
}

impl Project {
    pub fn from_models(models: Vec<Model>) -> Project {
        Project {
            sections: models
                .into_iter()
                .enumerate()
                .map(|(i, m)| ProjectSection {
                    id: i as u32 + 1,
                    name: m.title.clone(),
                    station: None,
                    model: m,
                })
                .collect(),
            ..Project::default()
        }
    }

    pub fn section(&self, id: u32) -> Option<&ProjectSection> {
        self.sections.iter().find(|s| s.id == id)
    }

    pub fn section_model(&self, id: u32) -> Option<Model> {
        self.section(id).map(|s| self.resolve(s))
    }
    fn resolve(&self, s: &ProjectSection) -> Model {
        let mut m = s.model.clone();
        for soil in &self.soils {
            if m.soil(soil.id).is_none() {
                m.soils.push(soil.clone());
            }
        }
        m
    }

    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a project always serialises")
    }
}

fn diag(level: Level, code: &str, message: String) -> Diagnostic {
    Diagnostic {
        level,
        code: code.into(),
        message,
        entities: Vec::new(),
        situation: None,
    }
}

fn label(s: &ProjectSection) -> String {
    if s.name.is_empty() {
        format!("section {}", s.id)
    } else {
        format!("section {} « {} »", s.id, s.name)
    }
}

pub fn validate_project(p: &Project) -> Vec<Diagnostic> {
    let mut out = project_rules(p);
    for s in &p.sections {
        for d in crate::validate(&p.resolve(s)) {
            if d.level == Level::Error {
                out.push(Diagnostic {
                    level: Level::Error,
                    code: "project.section_invalid".into(),
                    message: format!("{}: {}: {}", label(s), d.code, d.message),
                    entities: d.entities,
                    situation: d.situation,
                });
            }
        }
    }
    out
}

fn project_rules(p: &Project) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if p.sections.is_empty() {
        out.push(diag(
            Level::Error,
            "project.no_section",
            "the project has no section".into(),
        ));
    }
    let mut seen: Vec<u32> = Vec::new();
    for s in &p.sections {
        if seen.contains(&s.id) {
            out.push(diag(
                Level::Error,
                "project.duplicate_section_id",
                format!("two sections have the id {}", s.id),
            ));
        }
        seen.push(s.id);
    }
    let mut soils: Vec<u32> = Vec::new();
    for soil in &p.soils {
        if soils.contains(&soil.id) {
            out.push(diag(
                Level::Error,
                "project.duplicate_soil_id",
                format!("two shared soils have the id {}", soil.id),
            ));
        }
        soils.push(soil.id);
    }
    for soil in &p.soils {
        let mut used = false;
        for s in &p.sections {
            if let Some(own) = s.model.soil(soil.id) {
                if own != soil {
                    out.push(diag(
                        Level::Error,
                        "project.soil_inconsistent",
                        format!(
                            "{} defines soil {} differently from the shared soil of that id",
                            label(s),
                            soil.id
                        ),
                    ));
                }
            }
            if s.model.regions.iter().any(|r| r.soil == soil.id) {
                used = true;
            }
        }
        if !used {
            out.push(diag(
                Level::Info,
                "project.soil_unused",
                format!("shared soil {} is used by no section", soil.id),
            ));
        }
    }

    let mut names: Vec<(u32, &str, &ProjectSection)> = Vec::new();
    for s in &p.sections {
        for sit in &s.model.situations {
            match names.iter().find(|(id, _, _)| *id == sit.id) {
                Some((_, name, first)) if *name != sit.name => out.push(Diagnostic {
                    level: Level::Warning,
                    code: "project.situation_name_mismatch".into(),
                    message: format!(
                        "situation {} is « {} » in {} and « {} » in {}",
                        sit.id,
                        name,
                        label(first),
                        sit.name,
                        label(s)
                    ),
                    entities: Vec::new(),
                    situation: Some(sit.id),
                }),
                Some(_) => {}
                None => names.push((sit.id, &sit.name, s)),
            }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectReport {
    pub sections: Vec<SectionResult>,

    pub governing: Vec<GoverningResult>,

    pub diagnostics: Vec<Diagnostic>,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionResult {
    pub section: u32,
    pub name: String,
    pub station: Option<f64>,

    pub report: Report,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GoverningResult {
    pub situation: u32,

    pub name: String,
    pub method: Method,

    pub fs: Option<f64>,

    pub required: f64,

    pub section: Option<u32>,
    pub section_name: Option<String>,

    pub n_sections: u32,
    pub n_without: u32,
}

impl GoverningResult {
    pub fn ratio(&self) -> Option<f64> {
        self.fs.map(|fs| fs / self.required)
    }
}

pub fn analyze_sections(
    project: &Project,
    request: &Request,
    hooks: &Hooks,
) -> Result<ProjectReport, Error> {
    let mut diags = project_rules(project);
    let mut errors: Vec<Diagnostic> = diags
        .iter()
        .filter(|d| d.level == Level::Error)
        .cloned()
        .collect();
    errors.extend(
        validate_project(project)
            .into_iter()
            .filter(|d| d.code == "project.section_invalid"),
    );
    if !errors.is_empty() {
        return Err(Error::Invalid(errors));
    }
    let n = project.sections.len().max(1) as f64;
    let mut sections = Vec::with_capacity(project.sections.len());
    for (i, s) in project.sections.iter().enumerate() {
        if hooks
            .cancel
            .is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed))
        {
            return Err(Error::Cancelled);
        }
        let map = |p: f64| {
            if let Some(f) = hooks.progress {
                f((i as f64 + p) / n);
            }
        };
        let sub = Hooks {
            cancel: hooks.cancel,
            progress: Some(&map),
        };
        let model = project.resolve(s);
        let report = crate::analyze(&model, request, &sub).map_err(|e| match e {
            Error::Request(m) => Error::Request(format!("{}: {m}", label(s))),
            other => other,
        })?;
        sections.push(SectionResult {
            section: s.id,
            name: s.name.clone(),
            station: s.station,
            report,
        });
    }
    let governing = governing(&sections);
    diags.retain(|d| d.level != Level::Error);
    Ok(ProjectReport {
        sections,
        governing,
        diagnostics: diags,
        provenance: crate::provenance(),
    })
}

pub fn governing(sections: &[SectionResult]) -> Vec<GoverningResult> {
    let mut out: Vec<GoverningResult> = Vec::new();
    for s in sections {
        for sit in &s.report.situations {
            for m in &sit.methods {
                let k = match out
                    .iter()
                    .position(|g| g.situation == sit.situation && g.method == m.method)
                {
                    Some(k) => k,
                    None => {
                        out.push(GoverningResult {
                            situation: sit.situation,
                            name: sit.name.clone(),
                            method: m.method,
                            fs: None,
                            required: m.required,
                            section: None,
                            section_name: None,
                            n_sections: 0,
                            n_without: 0,
                        });
                        out.len() - 1
                    }
                };
                let g = &mut out[k];
                g.n_sections += 1;
                match m.fs {
                    None => g.n_without += 1,
                    Some(fs) => {
                        if g.fs.is_none_or(|best| fs < best) {
                            g.fs = Some(fs);
                            g.required = m.required;
                            g.section = Some(s.section);
                            g.section_name = Some(s.name.clone());
                        }
                    }
                }
            }
        }
    }
    out
}
