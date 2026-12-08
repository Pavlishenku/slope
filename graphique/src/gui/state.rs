use std::path::PathBuf;

use slope::{Method, MethodResult, Report};

use crate::core::calc_form::Field;
use crate::core::commands::Command;
use crate::core::entity::{Family, Target};
use crate::core::i18n::Lang;
use crate::core::palette_commands::Action;
use crate::core::prefs::Look;
use crate::core::project::Project;
use crate::core::results_view::method_result;
use crate::core::tables::Col;

use crate::core::edit::BarKind;
pub use crate::core::edit::Tool;
use crate::core::snap::Snap;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Draft {
    #[default]
    None,

    Region(Vec<Snap>),

    Water(Vec<(f64, f64)>),

    Bar((f64, f64)),
}

impl Draft {
    pub fn points(&self) -> Vec<(f64, f64)> {
        match self {
            Draft::None => Vec::new(),
            Draft::Region(v) => v.iter().map(Snap::at).collect(),
            Draft::Water(v) => v.clone(),
            Draft::Bar(h) => vec![*h],
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Draft::None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BottomTab {
    Journal,
    Tables,
    ResultTables,
    Phasing,
    Probabilistic,
    Grids,

    Sections,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Section,

    Axonometric,

    Plan,
}

impl ViewMode {
    pub const ALL: [ViewMode; 3] = [ViewMode::Section, ViewMode::Axonometric, ViewMode::Plan];

    pub fn label(self, lang: Lang) -> &'static str {
        crate::core::i18n::tr(
            lang,
            match self {
                ViewMode::Section => crate::core::i18n::Key::ViewModeSection,
                ViewMode::Axonometric => crate::core::i18n::Key::ViewModeAxo,
                ViewMode::Plan => crate::core::i18n::Key::ViewModePlan,
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightTab {
    Results,
    Calculation,
    Stages,
    Reliability,

    ThreeD,

    Yield,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultTab {
    Surfaces,
    Slices,
    Reinforcements,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditKey {
    Cell(Family, u32, Col),

    Calc(Field),

    Title,

    Load(u32, usize, crate::core::loads_table::LoadCol),

    Crack(crate::core::crack::CrackField),

    Drawdown(u32, u32, crate::core::drawdown::SoilCol),

    StageName(usize),

    StageField(usize, usize, crate::core::phasing::ActionField),

    StageLoad(usize, usize, usize, crate::core::loads_table::LoadCol),

    StageCalc(usize, Field),

    ProbaVar(usize, crate::core::proba::VarCol),

    ProbaCorr(usize, crate::core::proba::CorrCol),

    ProbaMethod(crate::core::proba::MethodField),

    Strength(u32, crate::core::strength_form::Field),

    GridName(usize),

    GridCell(usize, usize, crate::core::pore_grid::GridCol),

    Code(u32, crate::core::situation_form::CodeField),

    Newmark(u32, crate::core::situation_form::NewmarkField),

    Pile(u32, crate::core::pile_form::PileField),

    NewmarkSurface(u32, crate::core::situation_form::SurfaceField),

    SoilRu(u32, u32),

    SectionName(usize),

    SectionStation(usize),

    StudyTitle,

    ThreeD(crate::core::three_d_form::Field3d),

    Yield(usize, crate::core::yield_form::YieldField),
}

pub struct UiState {
    pub lang: Lang,

    pub scale: u8,

    pub pixel: i32,

    pub look: Look,
    pub tool: Tool,
    pub selection: Vec<Target>,

    pub load: Option<usize>,

    pub draft: Draft,

    pub draw_soil: Option<u32>,

    pub scripted: Option<Vec<(f64, f64)>>,

    pub script_cursor: Option<(f64, f64)>,

    pub bar_kind: BarKind,

    pub loads_tab: bool,

    pub situation: Option<u32>,

    pub method: Option<Method>,
    pub show_map: bool,
    pub show_slices: bool,
    pub show_trials: bool,
    pub zoom: f64,
    pub pan: (f64, f64),
    pub bottom_tab: BottomTab,
    pub right_tab: RightTab,
    pub table_family: Family,
    pub result_tab: ResultTab,

    pub edit: Option<(EditKey, String)>,

    pub bad: Option<EditKey>,

    pub surface_sort: Option<(usize, bool)>,

    pub status: String,

    pub hover: Option<(f64, f64)>,

    pub last_seconds: Option<f64>,

    pub journal_to_end: bool,

    pub stage: Option<u32>,

    pub stage_edit: usize,

    pub action_edit: Option<usize>,

    pub proba_method: usize,

    pub grid_edit: usize,

    pub grid_fill: bool,

    pub grid_paste: String,

    pub acc_in_g: bool,

    pub view_mode: ViewMode,

    pub camera: crate::core::view3d::Camera,

    pub colouring: crate::core::view3d::Colouring,

    pub method_3d: Option<Method>,

    pub mechanism: usize,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            lang: Lang::Fr,
            scale: 1,
            pixel: 2,
            look: Look::Pixel,
            tool: Tool::Select,
            selection: Vec::new(),
            load: None,
            draft: Draft::None,
            draw_soil: None,
            scripted: None,
            script_cursor: None,
            bar_kind: BarKind::Nail,
            loads_tab: false,
            situation: None,
            method: None,
            show_map: true,
            show_slices: true,
            show_trials: false,
            zoom: 1.0,
            pan: (0.0, 0.0),
            bottom_tab: BottomTab::Tables,
            right_tab: RightTab::Results,
            table_family: Family::Points,
            result_tab: ResultTab::Surfaces,
            edit: None,
            bad: None,
            surface_sort: None,
            status: String::new(),
            hover: None,
            last_seconds: None,
            journal_to_end: false,
            stage: None,
            stage_edit: 0,
            action_edit: None,
            proba_method: 0,
            grid_edit: 0,
            grid_fill: false,
            grid_paste: String::new(),
            acc_in_g: false,
            view_mode: ViewMode::Section,
            camera: crate::core::view3d::Camera::default(),
            colouring: crate::core::view3d::Colouring::default(),
            method_3d: None,
            mechanism: 0,
        }
    }
}

impl UiState {
    pub fn situation_id(&self, p: &Project) -> Option<u32> {
        let m = p.model();
        self.situation
            .filter(|id| m.situation(*id).is_some())
            .or_else(|| m.situations.first().map(|s| s.id))
    }

    pub fn method_result<'a>(&self, p: &'a Project) -> Option<&'a MethodResult> {
        let report: &Report = p.results()?;
        let sit = self.situation_id(p)?;
        let sr = report.situations.iter().find(|s| s.situation == sit)?;
        match self.method {
            Some(m) => method_result(report, sit, m).or_else(|| sr.methods.first()),
            None => sr.methods.first(),
        }
    }

    pub fn stage_id(&self, p: &Project) -> Option<u32> {
        let ph = p.model().phasing.as_ref()?;
        self.stage
            .filter(|id| ph.stages.iter().any(|s| s.id == *id))
    }

    pub fn stage_method_result<'a>(&self, p: &'a Project) -> Option<&'a MethodResult> {
        let stage = self.stage_id(p)?;
        crate::core::phasing::stage_result(p.staged()?, stage, self.method)
    }

    pub fn draw_soil_id(&self, p: &Project) -> Option<u32> {
        let m = p.model();
        self.draw_soil
            .filter(|id| m.soil(*id).is_some())
            .or_else(|| m.soils.first().map(|s| s.id))
    }

    pub fn method_result_3d<'a>(&self, p: &'a Project) -> Option<&'a slope::Method3dResult> {
        let r = p.report_3d()?;
        let sit = self.situation_id(p)?;
        crate::core::three_d_form::method_result_3d(r, sit, self.method_3d)
    }

    pub fn yield_critical<'a>(&self, p: &'a Project) -> Option<&'a slope::CriticalMechanism> {
        let r = p.yield_report()?;
        let sit = self.situation_id(p)?;
        crate::core::yield_form::mechanism_result(r, sit, self.mechanism)?
            .critical
            .as_ref()
    }

    pub fn is_selected(&self, t: Target) -> bool {
        self.selection.contains(&t)
    }
}

pub enum Msg {
    Action(Action),

    Select(Vec<Target>, bool),

    Execute(Command, bool),

    ExecuteFrom(Command, EditKey, String),

    Refused(EditKey, String, String),
    OpenRecent(PathBuf),

    ExportTable,

    SelectLoad(Option<usize>),

    DrawRefused(String),

    Status(String),

    OpenFile(super::dialogs::FileTask),

    Study(crate::core::project::StudyEdit),

    StudyFrom(crate::core::project::StudyEdit, EditKey, String),

    SelectSection(usize),
}
