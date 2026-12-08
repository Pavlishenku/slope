use serde::{Deserialize, Serialize};

use crate::model::Method;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub situations: Vec<SituationResult>,

    pub diagnostics: Vec<Diagnostic>,

    pub provenance: Provenance,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SituationResult {
    pub situation: u32,
    pub name: String,

    pub methods: Vec<MethodResult>,

    #[serde(default)]
    pub newmark: Option<NewmarkResult>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewmarkResult {
    pub method: Method,

    pub fs_static: Option<f64>,

    pub ky: Option<f64>,

    pub surface: Option<SurfaceGeometry>,

    pub displacement: Option<f64>,

    pub a_max: Option<f64>,

    pub history: Option<SlidingHistory>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlidingHistory {
    pub dt: f64,

    pub a_yield: f64,

    pub displacement: f64,

    pub max_velocity: f64,

    pub episodes: u32,

    pub first_slide: Option<f64>,

    pub sliding_time: f64,

    pub arias: f64,

    pub displacements: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MethodResult {
    pub method: Method,

    pub fs: Option<f64>,

    pub required: f64,

    pub critical: Option<SurfaceResult>,

    pub trials: Vec<Trial>,

    pub fs_map: Option<FsMap>,

    pub n_valid: u32,

    pub n_failed: u32,
}

impl MethodResult {
    pub fn ratio(&self) -> Option<f64> {
        self.fs.map(|fs| fs / self.required)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SurfaceGeometry {
    Circle { xc: f64, zc: f64, r: f64 },
    Polyline { points: Vec<(f64, f64)> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trial {
    pub surface: SurfaceGeometry,

    pub fs: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceResult {
    pub surface: SurfaceGeometry,

    pub entry: (f64, f64),
    pub exit: (f64, f64),

    pub fs: f64,

    pub fs_raw: f64,

    pub iterations: u32,

    pub lambda: Option<f64>,

    pub slices: Vec<SliceResult>,

    pub reinforcements: Vec<ReinforcementForce>,

    pub weight: f64,

    pub area: f64,

    #[serde(default)]
    pub tension_crack: Option<CrackResult>,

    #[serde(default)]
    pub drawdown: Option<DrawdownStages>,

    #[serde(default)]
    pub perturbation: Option<Perturbation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CrackResult {
    pub x: f64,

    pub z_bottom: f64,
    pub z_top: f64,

    pub depth: f64,

    pub water_level: f64,

    pub thrust: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawdownStages {
    pub procedure: crate::model::DrawdownProcedure,

    pub f1: f64,

    pub f2: f64,

    pub f3: Option<f64>,

    pub n_undrained: u32,
    pub n_drained: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Perturbation {
    pub lambda: f64,
    pub mu: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliceResult {
    pub x_left: f64,
    pub x_right: f64,

    pub z_top_left: f64,
    pub z_top_right: f64,

    pub z_base_left: f64,
    pub z_base_right: f64,

    pub alpha: f64,

    pub base_length: f64,

    pub weight: f64,

    pub load: f64,

    pub u: f64,

    pub c: f64,

    pub phi: f64,

    pub soil: u32,

    pub normal: f64,

    pub shear: f64,

    pub interslice_e: f64,

    pub interslice_x: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReinforcementForce {
    pub reinforcement: u32,

    pub at: (f64, f64),

    pub force: f64,

    pub governing: Governing,

    #[serde(default)]
    pub pile: Option<PileForce>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PileForce {
    pub soil_pressure: f64,

    pub moment: f64,

    pub depth: f64,

    pub resistance: f64,

    pub limit: PileLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PileLimit {
    SoilPressure,

    Shear,

    Bending,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Governing {
    Tensile,
    PullOut,
    Shear,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FsMap {
    pub xs: Vec<f64>,
    pub zs: Vec<f64>,

    pub fs: Vec<Option<f64>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Point,
    Soil,
    Region,
    WaterLine,
    Reinforcement,
    Situation,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub level: Level,
    pub code: String,
    pub message: String,

    pub entities: Vec<(EntityKind, u32)>,

    pub situation: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    pub kernel: String,
    pub version: String,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StagedReport {
    pub stages: Vec<StageResult>,

    pub diagnostics: Vec<Diagnostic>,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageResult {
    pub stage: u32,
    pub name: String,

    pub result: SituationResult,

    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReliabilityApproach {
    MonteCarlo,
    Fosm,
    PointEstimate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProbabilisticReport {
    pub situation: u32,
    pub approach: ReliabilityApproach,

    pub deterministic: SituationResult,

    pub methods: Vec<ReliabilityResult>,

    pub n_rejected_bounds: u32,
    pub n_rejected_domain: u32,
    pub diagnostics: Vec<Diagnostic>,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReliabilityResult {
    pub method: Method,

    pub surface: Option<SurfaceGeometry>,

    pub fs_mean_values: Option<f64>,

    pub mean: Option<f64>,
    pub std_dev: Option<f64>,

    pub beta_normal: Option<f64>,
    pub beta_lognormal: Option<f64>,

    pub pf_normal: Option<f64>,
    pub pf_lognormal: Option<f64>,

    pub pf: Option<f64>,
    pub pf_interval: Option<(f64, f64)>,

    pub n_evaluations: u32,
    pub n_valid: u32,
    pub n_failed: u32,

    pub n_below_one: u32,

    pub histogram: Option<Histogram>,

    pub values: Vec<Option<f64>>,

    pub variance_shares: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Histogram {
    pub lower: f64,
    pub upper: f64,
    pub counts: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YieldDesignReport {
    pub situations: Vec<YieldSituationResult>,
    pub diagnostics: Vec<Diagnostic>,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct YieldSituationResult {
    pub situation: u32,
    pub name: String,

    pub mechanisms: Vec<MechanismResult>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanismKind {
    LogSpiral,
    MultiWedge,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MechanismResult {
    pub kind: MechanismKind,

    pub fs: Option<f64>,

    pub required: f64,
    pub critical: Option<CriticalMechanism>,

    pub n_tried: u32,
    pub n_valid: u32,
    pub n_failed: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CriticalMechanism {
    pub fs: f64,
    pub fs_raw: f64,

    pub kh: f64,
    pub kv: f64,

    pub entry: (f64, f64),
    pub exit: (f64, f64),

    pub weight: f64,
    pub area: f64,
    pub geometry: MechanismGeometry,

    pub work: WorkRates,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MechanismGeometry {
    LogSpiral {
        xc: f64,
        zc: f64,
        clockwise: bool,
        points: Vec<(f64, f64)>,
        pieces: Vec<SpiralPiece>,
    },

    MultiWedge {
        base: Vec<(f64, f64)>,
        interfaces: Vec<((f64, f64), (f64, f64))>,
        angles: Vec<f64>,
        velocities: Vec<(f64, f64)>,
        jumps: Vec<(f64, f64)>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpiralPiece {
    pub theta_start: f64,
    pub theta_end: f64,
    pub r_start: f64,
    pub r_end: f64,

    pub tan_phi: f64,
    pub soil: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkRates {
    pub weight: f64,
    pub seismic: f64,
    pub loads: f64,
    pub water: f64,
    pub external: f64,
    pub dissipation_base: f64,
    pub dissipation_interfaces: f64,
    pub dissipation: f64,
}
