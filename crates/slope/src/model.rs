use serde::{Deserialize, Serialize};

pub const FILE_VERSION: u32 = 1;

pub const GAMMA_W_DEFAULT: f64 = 9.81e3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Model {
    #[serde(default = "file_version")]
    pub version: u32,

    #[serde(default)]
    pub title: String,

    #[serde(default)]
    pub points: Vec<Point>,

    #[serde(default)]
    pub soils: Vec<Soil>,

    #[serde(default)]
    pub regions: Vec<Region>,

    #[serde(default)]
    pub water_lines: Vec<WaterLine>,

    #[serde(default)]
    pub reinforcements: Vec<Reinforcement>,

    #[serde(default)]
    pub situations: Vec<Situation>,

    #[serde(default)]
    pub calculation: Calculation,

    #[serde(default = "gamma_w_default")]
    pub gamma_w: f64,

    #[serde(default)]
    pub tension_crack: Option<TensionCrack>,

    #[serde(default)]
    pub phasing: Option<crate::phasing::Phasing>,

    #[serde(default)]
    pub probabilistic: Option<crate::probabilistic::Probabilistic>,

    #[serde(default)]
    pub pore_grids: Vec<PoreGrid>,

    #[serde(default)]
    pub yield_design: Option<crate::yield_design::YieldDesign>,
}

fn file_version() -> u32 {
    FILE_VERSION
}
fn gamma_w_default() -> f64 {
    GAMMA_W_DEFAULT
}

impl Default for Model {
    fn default() -> Self {
        Self {
            version: FILE_VERSION,
            title: String::new(),
            points: Vec::new(),
            soils: Vec::new(),
            regions: Vec::new(),
            water_lines: Vec::new(),
            reinforcements: Vec::new(),
            situations: Vec::new(),
            calculation: Calculation::default(),
            gamma_w: GAMMA_W_DEFAULT,
            tension_crack: None,
            phasing: None,
            probabilistic: None,
            pore_grids: Vec::new(),
            yield_design: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub id: u32,
    pub x: f64,
    pub z: f64,
}

pub type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Soil {
    pub id: u32,
    pub name: String,

    #[serde(default = "default_colour")]
    pub color: Rgb,

    pub gamma: f64,

    #[serde(default)]
    pub gamma_sat: Option<f64>,

    pub strength: Strength,
}

fn default_colour() -> Rgb {
    [139, 148, 158]
}

impl Soil {
    pub fn gamma_sat_or_gamma(&self) -> f64 {
        self.gamma_sat.unwrap_or(self.gamma)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Strength {
    MohrCoulomb {
        c: f64,
        phi: f64,
    },

    Undrained {
        cu: f64,
        #[serde(default)]
        gradient: f64,
        #[serde(default)]
        z_ref: f64,
    },

    PowerLaw {
        a: f64,
        b: f64,
        #[serde(default)]
        t: f64,
        #[serde(default = "atmospheric")]
        pa: f64,
    },

    HoekBrown {
        sigma_ci: f64,
        gsi: f64,
        mi: f64,
        #[serde(default)]
        d: f64,
    },

    Anisotropic {
        c_h: f64,
        c_v: f64,
        #[serde(default)]
        phi_h: f64,
        #[serde(default)]
        phi_v: f64,
        #[serde(default)]
        undrained: bool,
    },

    AnisotropicTable {
        points: Vec<(f64, f64, f64)>,
        #[serde(default)]
        undrained: bool,
    },
}

pub const ATMOSPHERIC: f64 = 101_325.0;

fn atmospheric() -> f64 {
    ATMOSPHERIC
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: u32,
    pub soil: u32,
    pub points: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaterLine {
    pub id: u32,
    pub name: String,

    pub points: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reinforcement {
    Nail {
        id: u32,
        name: String,
        head: (f64, f64),
        angle: f64,
        length: f64,
        spacing: f64,
        tensile: f64,
        bond: f64,
        diameter: f64,
    },

    Anchor {
        id: u32,
        name: String,
        head: (f64, f64),
        angle: f64,
        free_length: f64,
        bond_length: f64,
        spacing: f64,
        tensile: f64,
        bond: f64,
        diameter: f64,
        #[serde(default)]
        prestress: f64,
    },

    Geosynthetic {
        id: u32,
        name: String,
        z: f64,
        x1: f64,
        x2: f64,
        tensile: f64,
        #[serde(default = "one")]
        interface: f64,
    },

    Pile {
        id: u32,
        name: String,
        x: f64,
        z_top: f64,
        z_bottom: f64,
        spacing: f64,
        shear: f64,
        #[serde(default)]
        soil_pressure: Option<PileSoilPressure>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PileSoilPressure {
    pub diameter: f64,

    #[serde(default = "yes")]
    pub shear_limit: bool,

    #[serde(default)]
    pub moment: Option<f64>,

    #[serde(default)]
    pub mobilized: bool,
}

fn yes() -> bool {
    true
}

fn one() -> f64 {
    1.0
}

impl Reinforcement {
    pub fn id(&self) -> u32 {
        match self {
            Reinforcement::Nail { id, .. }
            | Reinforcement::Anchor { id, .. }
            | Reinforcement::Geosynthetic { id, .. }
            | Reinforcement::Pile { id, .. } => *id,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Reinforcement::Nail { name, .. }
            | Reinforcement::Anchor { name, .. }
            | Reinforcement::Geosynthetic { name, .. }
            | Reinforcement::Pile { name, .. } => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Situation {
    pub id: u32,
    pub name: String,

    #[serde(default)]
    pub kind: SituationKind,

    #[serde(default)]
    pub water: Water,

    #[serde(default)]
    pub loads: Vec<Load>,

    #[serde(default)]
    pub seismic: Option<Seismic>,

    #[serde(default)]
    pub factors: Factors,

    #[serde(default)]
    pub inactive_reinforcements: Vec<u32>,

    #[serde(default)]
    pub newmark: Option<Box<Newmark>>,

    #[serde(default)]
    pub seismic_code: Option<Box<SeismicCode>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Newmark {
    pub method: Method,

    #[serde(default)]
    pub surface: Option<Search>,

    pub motion: GroundMotion,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GroundMotion {
    Accelerogram { dt: f64, acc: Vec<f64> },

    AmbraseysMenu1988 { a_max: f64 },

    Jibson2007 { a_max: f64 },

    Jibson2007Magnitude { a_max: f64, magnitude: f64 },

    Jibson2007Arias { arias: f64 },

    Jibson2007AriasRatio { a_max: f64, arias: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SituationKind {
    #[default]
    Durable,
    Transient,
    Accidental,
    Seismic,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Water {
    #[serde(default)]
    pub phreatic: Option<u32>,

    #[serde(default)]
    pub soils: Vec<SoilWater>,

    #[serde(default)]
    pub drawdown: Option<Drawdown>,

    #[serde(default)]
    pub grid: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawdown {
    pub before: u32,

    #[serde(default)]
    pub procedure: DrawdownProcedure,

    #[serde(default)]
    pub soils: Vec<DrawdownSoil>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawdownProcedure {
    #[default]
    ThreeStage,

    TwoStage,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawdownSoil {
    pub soil: u32,
    pub c_r: f64,
    pub phi_r: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TensionCrack {
    #[serde(default)]
    pub depth: Option<f64>,

    #[serde(default)]
    pub fill: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoilWater {
    pub soil: u32,
    pub condition: PoreCondition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PoreCondition {
    Dry,

    Line { line: u32 },

    Ru { ru: f64 },

    Grid { grid: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoreGrid {
    pub id: u32,
    pub name: String,

    #[serde(default)]
    pub quantity: GridQuantity,

    pub points: Vec<(f64, f64, f64)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GridQuantity {
    #[default]
    Pressure,

    Head,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Load {
    Strip {
        x1: f64,
        x2: f64,
        q1: f64,
        q2: f64,
        #[serde(default)]
        nature: LoadNature,
    },

    Line {
        x: f64,
        fx: f64,
        fz: f64,
        #[serde(default)]
        nature: LoadNature,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoadNature {
    Permanent,
    #[default]
    Variable,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seismic {
    pub kh: f64,
    #[serde(default)]
    pub kv: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeismicCode {
    pub ag: f64,

    pub s: f64,

    #[serde(default = "one")]
    pub st: f64,

    #[serde(default = "two")]
    pub r: f64,

    pub vertical_ratio: f64,
}

fn two() -> f64 {
    2.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Factors {
    pub name: String,
    pub gamma_c: f64,
    pub gamma_phi: f64,
    pub gamma_cu: f64,
    pub gamma_gamma: f64,
    pub gamma_g: f64,
    pub gamma_q: f64,

    pub gamma_r: f64,

    pub required: f64,

    #[serde(default = "one")]
    pub gamma_reinforcement: f64,
}

impl Default for Factors {
    fn default() -> Self {
        Self {
            name: "Traditionnel FS ≥ 1,5".into(),
            gamma_c: 1.0,
            gamma_phi: 1.0,
            gamma_cu: 1.0,
            gamma_gamma: 1.0,
            gamma_g: 1.0,
            gamma_q: 1.0,
            gamma_r: 1.0,
            required: 1.5,
            gamma_reinforcement: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calculation {
    pub methods: Vec<Method>,

    pub search: Search,

    #[serde(default)]
    pub slices: Slicing,
}

impl Default for Calculation {
    fn default() -> Self {
        Self {
            methods: vec![Method::Bishop],
            search: Search::default(),
            slices: Slicing::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    Fellenius,

    Bishop,

    Janbu,

    Spencer,

    MorgensternPrice,

    FelleniusModified,

    Perturbations,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterSliceFunction {
    Constant,
    #[default]
    HalfSine,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Search {
    Circle {
        xc: f64,
        zc: f64,
        r: f64,
    },

    Polyline {
        points: Vec<(f64, f64)>,
    },

    CircleGrid {
        #[serde(deserialize_with = "grid_axis")]
        x: (f64, f64, u32),

        #[serde(deserialize_with = "grid_axis")]
        z: (f64, f64, u32),
        radii: Radii,
        #[serde(default)]
        refine: bool,
    },

    EntryExit {
        entry: (f64, f64, u32),
        exit: (f64, f64, u32),
        radii: u32,
        #[serde(default)]
        refine: bool,
    },

    NonCircular {
        start: Box<Search>,
        vertices: u32,
    },

    Random {
        entry: (f64, f64),
        exit: (f64, f64),
        count: u32,
        vertices: u32,
        #[serde(default = "default_optimise")]
        optimise: u32,
        #[serde(default = "default_seed")]
        seed: u64,
        #[serde(default = "default_max_inclination")]
        max_inclination: f64,
        #[serde(default = "default_max_kink")]
        max_kink: f64,
    },

    Block {
        entry: (f64, f64, u32),
        exit: (f64, f64, u32),

        base: Vec<(f64, f64)>,
        base_entry: (f64, f64, u32),
        base_exit: (f64, f64, u32),
        #[serde(default)]
        optimise: u32,
    },
}

fn default_optimise() -> u32 {
    5
}
fn default_seed() -> u64 {
    1
}

pub fn default_max_inclination() -> f64 {
    70f64.to_radians()
}

pub fn default_max_kink() -> f64 {
    10f64.to_radians()
}

impl Default for Search {
    fn default() -> Self {
        Search::CircleGrid {
            x: (f64::NAN, f64::NAN, 15),
            z: (f64::NAN, f64::NAN, 12),
            radii: Radii::Auto { count: 12 },
            refine: true,
        }
    }
}

fn grid_axis<'de, D>(d: D) -> Result<(f64, f64, u32), D::Error>
where
    D: serde::Deserializer<'de>,
{
    let (a, b, n) = <(Option<f64>, Option<f64>, u32)>::deserialize(d)?;
    Ok((a.unwrap_or(f64::NAN), b.unwrap_or(f64::NAN), n))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Radii {
    Auto { count: u32 },

    Tangent { z1: f64, z2: f64, count: u32 },

    Through { x: f64, z: f64 },

    Range { r1: f64, r2: f64, count: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slicing {
    pub count: u32,

    #[serde(default)]
    pub function: InterSliceFunction,
}

impl Default for Slicing {
    fn default() -> Self {
        Self {
            count: 40,
            function: InterSliceFunction::HalfSine,
        }
    }
}

impl Model {
    pub fn point(&self, id: u32) -> Option<&Point> {
        self.points.iter().find(|p| p.id == id)
    }

    pub fn soil(&self, id: u32) -> Option<&Soil> {
        self.soils.iter().find(|s| s.id == id)
    }

    pub fn region(&self, id: u32) -> Option<&Region> {
        self.regions.iter().find(|r| r.id == id)
    }

    pub fn water_line(&self, id: u32) -> Option<&WaterLine> {
        self.water_lines.iter().find(|w| w.id == id)
    }

    pub fn situation(&self, id: u32) -> Option<&Situation> {
        self.situations.iter().find(|s| s.id == id)
    }

    pub fn pore_grid(&self, id: u32) -> Option<&PoreGrid> {
        self.pore_grids.iter().find(|g| g.id == id)
    }

    pub fn reinforcement(&self, id: u32) -> Option<&Reinforcement> {
        self.reinforcements.iter().find(|r| r.id() == id)
    }

    pub fn region_polygon(&self, region: &Region) -> Option<Vec<(f64, f64)>> {
        region
            .points
            .iter()
            .map(|id| self.point(*id).map(|p| (p.x, p.z)))
            .collect()
    }

    pub fn next_id(ids: impl Iterator<Item = u32>) -> u32 {
        ids.max().map_or(1, |m| m + 1)
    }

    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a model always serialises")
    }
}
