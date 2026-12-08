use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use pyo3::exceptions::{PyException, PyKeyError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use pythonize::{depythonize, pythonize};
use serde::de::DeserializeOwned;
use serde::Serialize;
use slope::{
    Calculation, Calculation3d, Diagnostic, Drawdown, Extent, Factors, Level, Load, Mechanism,
    Model as KModel, Newmark, Phasing, Point, PoreCondition, PoreGrid, Probabilistic, Project,
    ProjectSection, RandomTarget, Region, Reinforcement, Seismic, SeismicCode, Situation, Slope3d,
    Soil, SoilWater, Stage, StageAction, Strength, TensionCrack, Water, WaterLine, YieldDesign,
};

pyo3::create_exception!(
    _slope,
    _InvalidModelError,
    PyValueError,
    "The kernel refused an invalid model; `.diagnostics` lists the errors (dicts)."
);
pyo3::create_exception!(
    _slope,
    _RequestError,
    PyValueError,
    "An analysis request out of range."
);
pyo3::create_exception!(
    _slope,
    _SpecError,
    PyValueError,
    "Data that is not in the kernel's serde form."
);
pyo3::create_exception!(
    _slope,
    _NotFoundError,
    PyKeyError,
    "No entity of that kind and id; `.kind`, `.id`."
);
pyo3::create_exception!(
    _slope,
    _InUseError,
    PyValueError,
    "An entity still referenced; `.kind`, `.id`, `.users` (list of (kind, id))."
);
pyo3::create_exception!(
    _slope,
    _CancelledError,
    PyException,
    "The analysis was cancelled."
);

const KINDS: [&str; 8] = [
    "point",
    "soil",
    "region",
    "water_line",
    "reinforcement",
    "situation",
    "stage",
    "pore_grid",
];

fn to_py<'py, T: Serialize>(py: Python<'py>, value: &T) -> PyResult<Bound<'py, PyAny>> {
    pythonize(py, value).map_err(|e| _SpecError::new_err(e.to_string()))
}

fn from_py<T: DeserializeOwned>(obj: &Bound<'_, PyAny>, what: &str) -> PyResult<T> {
    depythonize(obj).map_err(|e| _SpecError::new_err(format!("{what}: {e}")))
}

fn not_found(py: Python<'_>, kind: &str, id: u32) -> PyErr {
    let err = _NotFoundError::new_err(format!("no {kind} {id}"));
    let v = err.value(py);
    let _ = v.setattr("kind", kind);
    let _ = v.setattr("id", id);
    err
}

fn check_kind(kind: &str) -> PyResult<()> {
    if KINDS.contains(&kind) {
        Ok(())
    } else {
        Err(PyValueError::new_err(format!(
            "unknown kind {kind:?} (one of {})",
            KINDS.join(", ")
        )))
    }
}

fn with_id<'py>(spec: &Bound<'py, PyDict>, id: u32) -> PyResult<Bound<'py, PyDict>> {
    let d = spec.copy()?;
    d.set_item("id", id)?;
    Ok(d)
}

fn action_uses(a: &StageAction, kind: &str, id: u32) -> bool {
    match a {
        StageAction::RemoveRegions { regions } | StageAction::AddRegions { regions } => {
            kind == "region" && regions.contains(&id)
        }
        StageAction::SetRegionSoil { region, soil } => {
            (kind == "region" && *region == id) || (kind == "soil" && *soil == id)
        }
        StageAction::SetStrength { soil, .. } | StageAction::SetUnitWeights { soil, .. } => {
            kind == "soil" && *soil == id
        }
        StageAction::SetWater { water } => water_uses(water, kind, id),
        StageAction::SetPhreatic { line } => kind == "water_line" && *line == Some(id),
        StageAction::ActivateReinforcements { reinforcements }
        | StageAction::DeactivateReinforcements { reinforcements } => {
            kind == "reinforcement" && reinforcements.contains(&id)
        }
        StageAction::AddLoads { .. }
        | StageAction::SetLoads { .. }
        | StageAction::SetSeismic { .. }
        | StageAction::SetFactors { .. } => false,
    }
}

fn water_uses(water: &Water, kind: &str, id: u32) -> bool {
    match kind {
        "soil" => {
            water.soils.iter().any(|w| w.soil == id)
                || water
                    .drawdown
                    .as_ref()
                    .is_some_and(|d| d.soils.iter().any(|ds| ds.soil == id))
        }
        "water_line" => {
            water.phreatic == Some(id)
                || water
                    .soils
                    .iter()
                    .any(|w| matches!(w.condition, PoreCondition::Line { line } if line == id))
                || water.drawdown.as_ref().is_some_and(|d| d.before == id)
        }
        "pore_grid" => {
            water.grid == Some(id)
                || water
                    .soils
                    .iter()
                    .any(|w| matches!(w.condition, PoreCondition::Grid { grid } if grid == id))
        }
        _ => false,
    }
}

fn user_name(kind: &str, id: u32) -> String {
    match kind {
        "phasing" => "the construction stages".into(),
        "probabilistic" => "the probabilistic settings".into(),
        "random_variable" => format!("random variable {id}"),
        _ => format!("{kind} {id}"),
    }
}

fn kernel_error(py: Python<'_>, e: slope::Error) -> PyErr {
    match e {
        slope::Error::Invalid(diags) => {
            let err = _InvalidModelError::new_err(slope::Error::Invalid(diags.clone()).to_string());
            let attach = to_py(py, &diags).and_then(|d| err.value(py).setattr("diagnostics", d));
            match attach {
                Ok(()) => err,
                Err(e) => e,
            }
        }
        slope::Error::Request(msg) => _RequestError::new_err(msg),
        slope::Error::Cancelled => _CancelledError::new_err("analysis cancelled"),
    }
}

#[pyclass(module = "slope._slope")]
pub struct CancelFlag {
    flag: Arc<AtomicBool>,
}

#[pymethods]
impl CancelFlag {
    #[new]
    fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
        }
    }

    fn set(&self) {
        self.flag.store(true, Ordering::Relaxed);
    }

    fn is_set(&self) -> bool {
        self.flag.load(Ordering::Relaxed)
    }
}

#[pyclass(module = "slope._slope")]
pub struct Model {
    inner: KModel,
}

impl Model {
    fn situation_mut(&mut self, py: Python<'_>, id: u32) -> PyResult<&mut Situation> {
        self.inner
            .situations
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| not_found(py, "situation", id))
    }

    fn ids(&self, kind: &str) -> Vec<u32> {
        let m = &self.inner;
        match kind {
            "point" => m.points.iter().map(|p| p.id).collect(),
            "soil" => m.soils.iter().map(|s| s.id).collect(),
            "region" => m.regions.iter().map(|r| r.id).collect(),
            "water_line" => m.water_lines.iter().map(|w| w.id).collect(),
            "reinforcement" => m.reinforcements.iter().map(Reinforcement::id).collect(),
            "stage" => m
                .phasing
                .as_ref()
                .map(|p| p.stages.iter().map(|s| s.id).collect())
                .unwrap_or_default(),
            "pore_grid" => m.pore_grids.iter().map(|g| g.id).collect(),
            _ => m.situations.iter().map(|s| s.id).collect(),
        }
    }

    fn next(&self, kind: &str) -> u32 {
        KModel::next_id(self.ids(kind).into_iter())
    }

    fn users(&self, kind: &str, id: u32) -> Vec<(&'static str, u32)> {
        let m = &self.inner;
        let mut out = Vec::new();
        match kind {
            "point" => {
                for r in &m.regions {
                    if r.points.contains(&id) {
                        out.push(("region", r.id));
                    }
                }
            }
            "soil" | "water_line" | "pore_grid" => {
                if kind == "soil" {
                    for r in &m.regions {
                        if r.soil == id {
                            out.push(("region", r.id));
                        }
                    }
                }
                for s in &m.situations {
                    if water_uses(&s.water, kind, id) {
                        out.push(("situation", s.id));
                    }
                }
            }
            "reinforcement" => {
                for s in &m.situations {
                    if s.inactive_reinforcements.contains(&id) {
                        out.push(("situation", s.id));
                    }
                }
            }
            _ => {}
        }
        out.extend(self.stage_users(kind, id));
        out.extend(self.random_users(kind, id));
        out
    }

    fn stage_users(&self, kind: &str, id: u32) -> Vec<(&'static str, u32)> {
        let Some(ph) = &self.inner.phasing else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let base = match kind {
            "situation" => ph.situation == id,
            "region" => ph.inactive_regions.contains(&id),
            _ => false,
        };
        if base {
            out.push(("phasing", 0));
        }
        for st in &ph.stages {
            if st.actions.iter().any(|a| action_uses(a, kind, id)) {
                out.push(("stage", st.id));
            }
        }
        out
    }

    fn random_users(&self, kind: &str, id: u32) -> Vec<(&'static str, u32)> {
        let Some(p) = &self.inner.probabilistic else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if kind == "situation" && p.situation == id {
            out.push(("probabilistic", 0));
        }
        for (k, v) in p.variables.iter().enumerate() {
            let hit = match v.target {
                RandomTarget::Cohesion { soil }
                | RandomTarget::FrictionAngle { soil }
                | RandomTarget::TanFriction { soil }
                | RandomTarget::UnitWeight { soil }
                | RandomTarget::SaturatedUnitWeight { soil }
                | RandomTarget::UndrainedStrength { soil }
                | RandomTarget::PoreRatio { soil } => kind == "soil" && soil == id,
                RandomTarget::WaterLevel { line } => kind == "water_line" && line == id,
                RandomTarget::LoadFactor { .. } => false,
            };
            if hit {
                out.push(("random_variable", k as u32 + 1));
            }
        }
        out
    }

    fn slope3d(
        &self,
        extent: &Bound<'_, PyAny>,
        calculation: &Bound<'_, PyAny>,
    ) -> PyResult<Slope3d> {
        Ok(Slope3d {
            version: slope::three_d::SLOPE3D_FILE_VERSION,
            model: self.inner.clone(),
            extent: from_py::<Extent>(extent, "extent")?,
            calculation: from_py::<Calculation3d>(calculation, "3-D calculation")?,
        })
    }

    fn run<'py, R, F>(
        &self,
        py: Python<'py>,
        cancel: Option<PyRef<'py, CancelFlag>>,
        analysis: F,
    ) -> PyResult<Bound<'py, PyAny>>
    where
        R: Serialize + Send,
        F: FnOnce(&KModel, &slope::Hooks) -> Result<R, slope::Error> + Send,
    {
        let model = &self.inner;
        run_analysis(py, cancel, |hooks| analysis(model, hooks))
    }
}

fn run_analysis<'py, R, F>(
    py: Python<'py>,
    cancel: Option<PyRef<'py, CancelFlag>>,
    analysis: F,
) -> PyResult<Bound<'py, PyAny>>
where
    R: Serialize + Send,
    F: FnOnce(&slope::Hooks) -> Result<R, slope::Error> + Send,
{
    let flag = match &cancel {
        Some(c) => c.flag.clone(),
        None => Arc::new(AtomicBool::new(false)),
    };
    let interrupt: Mutex<Option<PyErr>> = Mutex::new(None);
    let result = py.detach(|| {
        let poll = |_: f64| {
            Python::attach(|py| {
                if let Err(e) = py.check_signals() {
                    flag.store(true, Ordering::Relaxed);
                    if let Ok(mut slot) = interrupt.lock() {
                        slot.get_or_insert(e);
                    }
                }
            });
        };
        let hooks = slope::Hooks {
            cancel: Some(&flag),
            progress: Some(&poll),
        };
        analysis(&hooks)
    });
    if let Some(e) = interrupt.lock().ok().and_then(|mut s| s.take()) {
        return Err(e);
    }
    match result {
        Ok(report) => to_py(py, &report),
        Err(e) => Err(kernel_error(py, e)),
    }
}

#[pymethods]
impl Model {
    #[new]
    fn new() -> Self {
        Self {
            inner: KModel::default(),
        }
    }

    #[staticmethod]
    #[pyo3(signature = (text))]
    fn from_json(text: &str) -> PyResult<Self> {
        KModel::from_json(text)
            .map(|inner| Self { inner })
            .map_err(|e| _SpecError::new_err(format!("not a slope model file: {e}")))
    }

    fn to_json(&self) -> String {
        self.inner.to_json()
    }

    fn _copy(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }

    fn _title(&self) -> String {
        self.inner.title.clone()
    }

    #[pyo3(signature = (title))]
    fn set_title(&mut self, title: String) {
        self.inner.title = title;
    }

    fn _gamma_w(&self) -> f64 {
        self.inner.gamma_w
    }

    #[pyo3(signature = (gamma_w))]
    fn set_gamma_w(&mut self, gamma_w: f64) {
        self.inner.gamma_w = gamma_w;
    }

    fn _tension_crack<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .tension_crack
            .as_ref()
            .map(|t| to_py(py, t))
            .transpose()
    }

    #[pyo3(signature = (spec))]
    fn set_tension_crack(&mut self, spec: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        self.inner.tension_crack = match spec {
            Some(s) => Some(from_py::<TensionCrack>(s, "tension crack")?),
            None => None,
        };
        Ok(())
    }

    fn _calculation<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        to_py(py, &self.inner.calculation)
    }

    #[pyo3(signature = (spec))]
    fn set_calculation(&mut self, spec: &Bound<'_, PyAny>) -> PyResult<()> {
        self.inner.calculation = from_py::<Calculation>(spec, "calculation")?;
        Ok(())
    }

    #[pyo3(signature = (kind))]
    fn _ids(&self, kind: &str) -> PyResult<Vec<u32>> {
        check_kind(kind)?;
        Ok(self.ids(kind))
    }

    #[pyo3(signature = (id))]
    fn _point(&self, py: Python<'_>, id: u32) -> PyResult<(f64, f64)> {
        self.inner
            .point(id)
            .map(|p| (p.x, p.z))
            .ok_or_else(|| not_found(py, "point", id))
    }

    #[pyo3(signature = (id))]
    fn _soil<'py>(&self, py: Python<'py>, id: u32) -> PyResult<Bound<'py, PyAny>> {
        let s = self
            .inner
            .soil(id)
            .ok_or_else(|| not_found(py, "soil", id))?;
        to_py(py, s)
    }

    #[pyo3(signature = (id))]
    fn _region(&self, py: Python<'_>, id: u32) -> PyResult<(u32, Vec<u32>)> {
        self.inner
            .region(id)
            .map(|r| (r.soil, r.points.clone()))
            .ok_or_else(|| not_found(py, "region", id))
    }

    #[pyo3(signature = (id))]
    fn _water_line(&self, py: Python<'_>, id: u32) -> PyResult<(String, Vec<(f64, f64)>)> {
        self.inner
            .water_line(id)
            .map(|w| (w.name.clone(), w.points.clone()))
            .ok_or_else(|| not_found(py, "water_line", id))
    }

    #[pyo3(signature = (id))]
    fn _reinforcement<'py>(&self, py: Python<'py>, id: u32) -> PyResult<Bound<'py, PyAny>> {
        let r = self
            .inner
            .reinforcement(id)
            .ok_or_else(|| not_found(py, "reinforcement", id))?;
        to_py(py, r)
    }

    #[pyo3(signature = (id))]
    fn _pore_grid<'py>(&self, py: Python<'py>, id: u32) -> PyResult<Bound<'py, PyAny>> {
        let g = self
            .inner
            .pore_grid(id)
            .ok_or_else(|| not_found(py, "pore_grid", id))?;
        to_py(py, g)
    }

    #[pyo3(signature = (id))]
    fn _situation<'py>(&self, py: Python<'py>, id: u32) -> PyResult<Bound<'py, PyAny>> {
        let s = self
            .inner
            .situation(id)
            .ok_or_else(|| not_found(py, "situation", id))?;
        to_py(py, s)
    }

    #[pyo3(signature = (x, z))]
    fn add_point(&mut self, x: f64, z: f64) -> u32 {
        let id = self.next("point");
        self.inner.points.push(Point { id, x, z });
        id
    }

    #[pyo3(signature = (id, x, z))]
    fn set_point(&mut self, py: Python<'_>, id: u32, x: f64, z: f64) -> PyResult<()> {
        let p = self
            .inner
            .points
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| not_found(py, "point", id))?;
        p.x = x;
        p.z = z;
        Ok(())
    }

    #[pyo3(signature = (spec))]
    fn add_soil(&mut self, spec: &Bound<'_, PyDict>) -> PyResult<u32> {
        let id = self.next("soil");
        let soil: Soil = from_py(with_id(spec, id)?.as_any(), "soil")?;
        self.inner.soils.push(soil);
        Ok(id)
    }

    #[pyo3(signature = (spec))]
    fn insert_soil(&mut self, spec: &Bound<'_, PyDict>) -> PyResult<()> {
        let soil: Soil = from_py(spec.as_any(), "soil")?;
        if self.inner.soil(soil.id).is_some() {
            return Err(_RequestError::new_err(format!(
                "a soil of id {} exists already",
                soil.id
            )));
        }
        self.inner.soils.push(soil);
        Ok(())
    }

    #[pyo3(signature = (id, strength))]
    fn set_soil_strength(
        &mut self,
        py: Python<'_>,
        id: u32,
        strength: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let st: Strength = from_py(strength, "strength")?;
        let s = self
            .inner
            .soils
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| not_found(py, "soil", id))?;
        s.strength = st;
        Ok(())
    }

    #[pyo3(signature = (soil, points))]
    fn add_region(&mut self, soil: u32, points: Vec<u32>) -> u32 {
        let id = self.next("region");
        self.inner.regions.push(Region { id, soil, points });
        id
    }

    #[pyo3(signature = (name, points))]
    fn add_water_line(&mut self, name: String, points: Vec<(f64, f64)>) -> u32 {
        let id = self.next("water_line");
        self.inner.water_lines.push(WaterLine { id, name, points });
        id
    }

    #[pyo3(signature = (spec))]
    fn add_reinforcement(&mut self, spec: &Bound<'_, PyDict>) -> PyResult<u32> {
        let id = self.next("reinforcement");
        let r: Reinforcement = from_py(with_id(spec, id)?.as_any(), "reinforcement")?;
        self.inner.reinforcements.push(r);
        Ok(id)
    }

    #[pyo3(signature = (spec))]
    fn add_pore_grid(&mut self, spec: &Bound<'_, PyDict>) -> PyResult<u32> {
        let id = self.next("pore_grid");
        let g: PoreGrid = from_py(with_id(spec, id)?.as_any(), "pore-pressure grid")?;
        self.inner.pore_grids.push(g);
        Ok(id)
    }

    #[pyo3(signature = (id, points))]
    fn set_pore_grid_points(
        &mut self,
        py: Python<'_>,
        id: u32,
        points: Vec<(f64, f64, f64)>,
    ) -> PyResult<()> {
        let g = self
            .inner
            .pore_grids
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or_else(|| not_found(py, "pore_grid", id))?;
        g.points = points;
        Ok(())
    }

    #[pyo3(signature = (spec))]
    fn add_situation(&mut self, spec: &Bound<'_, PyDict>) -> PyResult<u32> {
        let id = self.next("situation");
        let s: Situation = from_py(with_id(spec, id)?.as_any(), "situation")?;
        self.inner.situations.push(s);
        Ok(id)
    }

    #[pyo3(signature = (situation, line))]
    fn set_phreatic(&mut self, py: Python<'_>, situation: u32, line: Option<u32>) -> PyResult<()> {
        self.situation_mut(py, situation)?.water.phreatic = line;
        Ok(())
    }

    #[pyo3(signature = (situation, grid))]
    fn set_water_grid(
        &mut self,
        py: Python<'_>,
        situation: u32,
        grid: Option<u32>,
    ) -> PyResult<()> {
        self.situation_mut(py, situation)?.water.grid = grid;
        Ok(())
    }

    #[pyo3(signature = (situation, soil, condition))]
    fn set_soil_water(
        &mut self,
        py: Python<'_>,
        situation: u32,
        soil: u32,
        condition: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let cond: Option<PoreCondition> = match condition {
            Some(c) => Some(from_py(c, "pore condition")?),
            None => None,
        };
        let s = self.situation_mut(py, situation)?;
        s.water.soils.retain(|w| w.soil != soil);
        if let Some(condition) = cond {
            s.water.soils.push(SoilWater { soil, condition });
        }
        Ok(())
    }

    #[pyo3(signature = (situation, spec))]
    fn set_drawdown(
        &mut self,
        py: Python<'_>,
        situation: u32,
        spec: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let d: Option<Drawdown> = match spec {
            Some(s) => Some(from_py(s, "drawdown")?),
            None => None,
        };
        self.situation_mut(py, situation)?.water.drawdown = d;
        Ok(())
    }

    #[pyo3(signature = (situation, load))]
    fn add_load(
        &mut self,
        py: Python<'_>,
        situation: u32,
        load: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let l: Load = from_py(load, "load")?;
        self.situation_mut(py, situation)?.loads.push(l);
        Ok(())
    }

    #[pyo3(signature = (situation))]
    fn clear_loads(&mut self, py: Python<'_>, situation: u32) -> PyResult<()> {
        self.situation_mut(py, situation)?.loads.clear();
        Ok(())
    }

    #[pyo3(signature = (situation, coefficients))]
    fn set_seismic(
        &mut self,
        py: Python<'_>,
        situation: u32,
        coefficients: Option<(f64, f64)>,
    ) -> PyResult<()> {
        self.situation_mut(py, situation)?.seismic =
            coefficients.map(|(kh, kv)| Seismic { kh, kv });
        Ok(())
    }

    #[pyo3(signature = (situation, spec))]
    fn set_seismic_code(
        &mut self,
        py: Python<'_>,
        situation: u32,
        spec: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let c: Option<SeismicCode> = match spec {
            Some(s) => Some(from_py(s, "seismic code")?),
            None => None,
        };
        self.situation_mut(py, situation)?.seismic_code = c.map(Box::new);
        Ok(())
    }

    #[pyo3(signature = (situation, spec))]
    fn set_newmark(
        &mut self,
        py: Python<'_>,
        situation: u32,
        spec: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        let n: Option<Newmark> = match spec {
            Some(s) => Some(from_py(s, "Newmark analysis")?),
            None => None,
        };
        self.situation_mut(py, situation)?.newmark = n.map(Box::new);
        Ok(())
    }

    #[pyo3(signature = (situation, factors))]
    fn set_factors(
        &mut self,
        py: Python<'_>,
        situation: u32,
        factors: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        let f: Factors = from_py(factors, "factors")?;
        self.situation_mut(py, situation)?.factors = f;
        Ok(())
    }

    #[pyo3(signature = (situation, reinforcement, active))]
    fn set_reinforcement_active(
        &mut self,
        py: Python<'_>,
        situation: u32,
        reinforcement: u32,
        active: bool,
    ) -> PyResult<()> {
        let s = self.situation_mut(py, situation)?;
        s.inactive_reinforcements.retain(|r| *r != reinforcement);
        if !active {
            s.inactive_reinforcements.push(reinforcement);
        }
        Ok(())
    }

    #[pyo3(signature = (kind, id))]
    fn _remove(&mut self, py: Python<'_>, kind: &str, id: u32) -> PyResult<()> {
        check_kind(kind)?;
        if !self.ids(kind).contains(&id) {
            return Err(not_found(py, kind, id));
        }
        let users = self.users(kind, id);
        if !users.is_empty() {
            let err = _InUseError::new_err(format!(
                "{kind} {id} is still used by {}",
                users
                    .iter()
                    .map(|(k, i)| user_name(k, *i))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            let v = err.value(py);
            v.setattr("kind", kind)?;
            v.setattr("id", id)?;
            v.setattr("users", users)?;
            return Err(err);
        }
        let m = &mut self.inner;
        match kind {
            "point" => m.points.retain(|p| p.id != id),
            "soil" => m.soils.retain(|s| s.id != id),
            "region" => m.regions.retain(|r| r.id != id),
            "water_line" => m.water_lines.retain(|w| w.id != id),
            "reinforcement" => m.reinforcements.retain(|r| r.id() != id),
            "stage" => {
                if let Some(p) = m.phasing.as_mut() {
                    p.stages.retain(|s| s.id != id);
                }
            }
            "pore_grid" => m.pore_grids.retain(|g| g.id != id),
            _ => m.situations.retain(|s| s.id != id),
        }
        Ok(())
    }

    fn _phasing<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .phasing
            .as_ref()
            .map(|p| to_py(py, p))
            .transpose()
    }

    #[pyo3(signature = (spec))]
    fn set_phasing(&mut self, spec: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        self.inner.phasing = match spec {
            Some(s) => Some(from_py::<Phasing>(s, "phasing")?),
            None => None,
        };
        Ok(())
    }

    #[pyo3(signature = (spec))]
    fn add_stage(&mut self, spec: &Bound<'_, PyDict>) -> PyResult<u32> {
        let id = self.next("stage");
        let st: Stage = from_py(with_id(spec, id)?.as_any(), "stage")?;
        match self.inner.phasing.as_mut() {
            Some(p) => {
                p.stages.push(st);
                Ok(id)
            }
            None => Err(_RequestError::new_err(
                "the model has no construction stages (set their starting situation first)",
            )),
        }
    }

    #[pyo3(signature = (id))]
    fn _stage<'py>(&self, py: Python<'py>, id: u32) -> PyResult<Bound<'py, PyAny>> {
        let st = self
            .inner
            .phasing
            .as_ref()
            .and_then(|p| p.stages.iter().find(|s| s.id == id))
            .ok_or_else(|| not_found(py, "stage", id))?;
        to_py(py, st)
    }

    fn _probabilistic<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .probabilistic
            .as_ref()
            .map(|p| to_py(py, p))
            .transpose()
    }

    #[pyo3(signature = (spec))]
    fn set_probabilistic(&mut self, spec: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        self.inner.probabilistic = match spec {
            Some(s) => Some(from_py::<Probabilistic>(s, "probabilistic settings")?),
            None => None,
        };
        Ok(())
    }

    fn validate<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        to_py(py, &slope::validate(&self.inner))
    }

    #[pyo3(signature = (situations, calculation, threads, cancel))]
    fn analyze<'py>(
        &self,
        py: Python<'py>,
        situations: Option<Vec<u32>>,
        calculation: Option<&Bound<'py, PyAny>>,
        threads: Option<usize>,
        cancel: Option<PyRef<'py, CancelFlag>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let calculation: Option<Calculation> = match calculation {
            Some(c) => Some(from_py(c, "calculation")?),
            None => None,
        };
        let request = slope::Request {
            situations,
            calculation,
            threads,
        };
        self.run(py, cancel, |model, hooks| {
            slope::analyze(model, &request, hooks)
        })
    }

    #[pyo3(signature = (calculation, threads, cancel))]
    fn analyze_staged<'py>(
        &self,
        py: Python<'py>,
        calculation: Option<&Bound<'py, PyAny>>,
        threads: Option<usize>,
        cancel: Option<PyRef<'py, CancelFlag>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let calculation: Option<Calculation> = match calculation {
            Some(c) => Some(from_py(c, "calculation")?),
            None => None,
        };
        let request = slope::Request {
            situations: None,
            calculation,
            threads,
        };
        self.run(py, cancel, |model, hooks| {
            slope::analyze_staged(model, &request, hooks)
        })
    }

    #[pyo3(signature = (settings, calculation, threads, cancel))]
    fn analyze_probabilistic<'py>(
        &self,
        py: Python<'py>,
        settings: Option<&Bound<'py, PyAny>>,
        calculation: Option<&Bound<'py, PyAny>>,
        threads: Option<usize>,
        cancel: Option<PyRef<'py, CancelFlag>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let settings: Option<Probabilistic> = match settings {
            Some(s) => Some(from_py(s, "probabilistic settings")?),
            None => None,
        };
        let calculation: Option<Calculation> = match calculation {
            Some(c) => Some(from_py(c, "calculation")?),
            None => None,
        };
        let request = slope::Request {
            situations: None,
            calculation,
            threads,
        };
        self.run(py, cancel, |model, hooks| match settings {
            Some(p) => {
                let mut m = model.clone();
                m.probabilistic = Some(p);
                slope::analyze_probabilistic(&m, &request, hooks)
            }
            None => slope::analyze_probabilistic(model, &request, hooks),
        })
    }

    #[pyo3(signature = (extent, calculation))]
    fn validate_3d<'py>(
        &self,
        py: Python<'py>,
        extent: &Bound<'py, PyAny>,
        calculation: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let p = self.slope3d(extent, calculation)?;
        to_py(py, &slope::validate_3d(&p))
    }

    #[pyo3(signature = (extent, calculation, situations, threads, cancel))]
    fn analyze_3d<'py>(
        &self,
        py: Python<'py>,
        extent: &Bound<'py, PyAny>,
        calculation: &Bound<'py, PyAny>,
        situations: Option<Vec<u32>>,
        threads: Option<usize>,
        cancel: Option<PyRef<'py, CancelFlag>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let p = self.slope3d(extent, calculation)?;
        let request = slope::Request {
            situations,
            calculation: None,
            threads,
        };
        run_analysis(py, cancel, |hooks| slope::analyze_3d(&p, &request, hooks))
    }

    #[pyo3(signature = (extent, calculation))]
    fn to_json_3d(
        &self,
        extent: &Bound<'_, PyAny>,
        calculation: &Bound<'_, PyAny>,
    ) -> PyResult<String> {
        Ok(self.slope3d(extent, calculation)?.to_json())
    }

    #[staticmethod]
    #[pyo3(signature = (text))]
    fn from_json_3d<'py>(
        py: Python<'py>,
        text: &str,
    ) -> PyResult<(Model, Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let p = Slope3d::from_json(text)
            .map_err(|e| _SpecError::new_err(format!("not a slope 3-D problem file: {e}")))?;
        let extent = to_py(py, &p.extent)?;
        let calc = to_py(py, &p.calculation)?;
        Ok((Model { inner: p.model }, extent, calc))
    }

    fn _yield_design<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .yield_design
            .as_ref()
            .map(|y| to_py(py, y))
            .transpose()
    }

    #[pyo3(signature = (spec))]
    fn set_yield_design(&mut self, spec: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        self.inner.yield_design = match spec {
            Some(s) => Some(from_py::<YieldDesign>(s, "yield-design settings")?),
            None => None,
        };
        Ok(())
    }

    #[pyo3(signature = (settings))]
    fn validate_yield_design<'py>(
        &self,
        py: Python<'py>,
        settings: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let y: YieldDesign = from_py(settings, "yield-design settings")?;
        let m = &self.inner;
        let sits: Vec<&Situation> = m.situations.iter().collect();
        let mut d = slope::validate::entities(m);
        d.extend(slope::yield_design::check(m, &y, &sits));
        for mech in &y.mechanisms {
            if let Mechanism::MultiWedge { start, method, .. } = mech {
                if !matches!(
                    start,
                    slope::Search::Polyline { .. } | slope::Search::Circle { .. }
                ) {
                    d.extend(slope::validate::calculation(&Calculation {
                        methods: vec![*method],
                        search: start.clone(),
                        slices: m.calculation.slices.clone(),
                    }));
                }
            }
        }
        to_py(py, &d)
    }

    #[pyo3(signature = (settings, situations, threads, cancel))]
    fn analyze_yield_design<'py>(
        &self,
        py: Python<'py>,
        settings: Option<&Bound<'py, PyAny>>,
        situations: Option<Vec<u32>>,
        threads: Option<usize>,
        cancel: Option<PyRef<'py, CancelFlag>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let settings: Option<YieldDesign> = match settings {
            Some(s) => Some(from_py(s, "yield-design settings")?),
            None => None,
        };
        let request = slope::Request {
            situations,
            calculation: None,
            threads,
        };
        self.run(py, cancel, |model, hooks| match settings {
            Some(y) => {
                let mut m = model.clone();
                m.yield_design = Some(y);
                slope::analyze_yield_design(&m, &request, hooks)
            }
            None => slope::analyze_yield_design(model, &request, hooks),
        })
    }
}

#[pyfunction]
fn examples() -> Vec<(String, Model)> {
    slope::examples::all()
        .into_iter()
        .map(|(t, inner)| (t.to_string(), Model { inner }))
        .collect()
}

#[pyfunction]
fn factors_catalog(py: Python<'_>) -> PyResult<Bound<'_, PyList>> {
    let out = PyList::empty(py);
    for (k, f) in slope::factors::catalog() {
        out.append((k, to_py(py, &f)?))?;
    }
    Ok(out)
}

#[pyfunction]
#[pyo3(signature = (spec))]
fn seismic_coefficients(spec: &Bound<'_, PyAny>) -> PyResult<(f64, f64)> {
    let c: SeismicCode = from_py(spec, "seismic code")?;
    Ok(slope::seismic::coefficients(&c))
}

#[pyfunction]
fn seismic_tables(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    use slope::seismic as s;
    let d = PyDict::new(py);
    d.set_item("g", s::G)?;
    d.set_item("r_slope", s::R_SLOPE)?;
    d.set_item("vertical_ratio_threshold", s::VERTICAL_RATIO_THRESHOLD)?;
    d.set_item("kv_ratio_high", s::KV_RATIO_HIGH)?;
    d.set_item("kv_ratio_low", s::KV_RATIO_LOW)?;
    d.set_item("r_retaining", s::R_RETAINING.to_vec())?;
    d.set_item("topographic", s::TOPOGRAPHIC.to_vec())?;
    Ok(d)
}

#[pyfunction]
#[pyo3(signature = (dt, acc, a_yield))]
fn sliding_block(
    py: Python<'_>,
    dt: f64,
    acc: Vec<f64>,
    a_yield: f64,
) -> PyResult<Bound<'_, PyAny>> {
    if !(dt > 0.0 && dt.is_finite() && a_yield > 0.0 && a_yield.is_finite()) || acc.is_empty() {
        return Err(_RequestError::new_err(
            "sliding_block: dt > 0, a_yield > 0 and at least one sample are needed",
        ));
    }
    to_py(py, &slope::newmark::sliding_block(dt, &acc, a_yield))
}

type RawSection<'py> = (u32, String, Option<f64>, PyRef<'py, Model>);

fn project(
    title: String,
    soils: &Bound<'_, PyAny>,
    sections: Vec<RawSection<'_>>,
) -> PyResult<Project> {
    let soils: Vec<Soil> = from_py(soils, "shared soils")?;
    Ok(Project {
        version: slope::project::PROJECT_FILE_VERSION,
        title,
        soils,
        sections: sections
            .into_iter()
            .map(|(id, name, station, m)| ProjectSection {
                id,
                name,
                station,
                model: m.inner.clone(),
            })
            .collect(),
    })
}

fn resolved(p: &Project, s: &ProjectSection) -> KModel {
    let mut m = s.model.clone();
    for soil in &p.soils {
        if m.soil(soil.id).is_none() {
            m.soils.push(soil.clone());
        }
    }
    m
}

fn project_diagnostics<'py>(
    py: Python<'py>,
    p: &Project,
    diags: &[Diagnostic],
) -> PyResult<Bound<'py, PyList>> {
    let mut queue: Vec<(u32, String)> = Vec::new();
    for s in &p.sections {
        for d in slope::validate(&resolved(p, s)) {
            if d.level == Level::Error {
                queue.push((s.id, d.code));
            }
        }
    }
    let mut next = queue.into_iter();
    let out = PyList::empty(py);
    for d in diags {
        let item = to_py(py, d)?;
        let (section, inner) = if d.code == "project.section_invalid" {
            match next.next() {
                Some((id, code)) => (Some(id), Some(code)),
                None => (None, None),
            }
        } else {
            (None, None)
        };
        item.set_item("section", section)?;
        item.set_item("inner_code", inner)?;
        out.append(item)?;
    }
    Ok(out)
}

#[pyfunction]
#[pyo3(signature = (title, soils, sections))]
fn validate_project<'py>(
    py: Python<'py>,
    title: String,
    soils: &Bound<'py, PyAny>,
    sections: Vec<RawSection<'py>>,
) -> PyResult<Bound<'py, PyList>> {
    let p = project(title, soils, sections)?;
    project_diagnostics(py, &p, &slope::validate_project(&p))
}

#[pyfunction]
#[pyo3(signature = (title, soils, sections, calculations, situations, threads, cancel))]
#[allow(clippy::too_many_arguments)]
fn analyze_sections<'py>(
    py: Python<'py>,
    title: String,
    soils: &Bound<'py, PyAny>,
    sections: Vec<RawSection<'py>>,
    calculations: Option<&Bound<'py, PyAny>>,
    situations: Option<Vec<u32>>,
    threads: Option<usize>,
    cancel: Option<PyRef<'py, CancelFlag>>,
) -> PyResult<Bound<'py, PyAny>> {
    let mut p = project(title, soils, sections)?;
    if let Some(c) = calculations {
        let calcs: Vec<Calculation> = from_py(c, "calculations")?;
        if calcs.len() != p.sections.len() {
            return Err(_RequestError::new_err(format!(
                "{} calculations for {} sections",
                calcs.len(),
                p.sections.len()
            )));
        }
        for (s, c) in p.sections.iter_mut().zip(calcs) {
            s.model.calculation = c;
        }
    }
    let request = slope::Request {
        situations,
        calculation: None,
        threads,
    };
    let out = run_analysis(py, cancel, |hooks| {
        slope::analyze_sections(&p, &request, hooks)
    });
    match out {
        Err(e) if e.is_instance_of::<_InvalidModelError>(py) => {
            let v = e.value(py);
            let raw: Vec<Diagnostic> = from_py(&v.getattr("diagnostics")?, "diagnostics")?;
            v.setattr("diagnostics", project_diagnostics(py, &p, &raw)?)?;
            Err(e)
        }
        other => other,
    }
}

#[pyfunction]
#[pyo3(signature = (title, soils, sections))]
fn project_to_json<'py>(
    title: String,
    soils: &Bound<'py, PyAny>,
    sections: Vec<RawSection<'py>>,
) -> PyResult<String> {
    let mut p = project(title, soils, sections)?;
    let shared = p.soils.clone();
    for s in &mut p.sections {
        s.model.soils.retain(|soil| !shared.contains(soil));
    }
    Ok(p.to_json())
}

#[pyfunction]
#[pyo3(signature = (text))]
#[allow(clippy::type_complexity)]
fn project_from_json<'py>(
    py: Python<'py>,
    text: &str,
) -> PyResult<(
    String,
    Bound<'py, PyAny>,
    Vec<(u32, String, Option<f64>, Model)>,
)> {
    let p = Project::from_json(text)
        .map_err(|e| _SpecError::new_err(format!("not a slope project file: {e}")))?;
    let dup: Vec<Diagnostic> = slope::validate_project(&p)
        .into_iter()
        .filter(|d| {
            d.code == "project.duplicate_section_id" || d.code == "project.duplicate_soil_id"
        })
        .collect();
    if !dup.is_empty() {
        let err = kernel_error(py, slope::Error::Invalid(dup.clone()));
        err.value(py)
            .setattr("diagnostics", project_diagnostics(py, &p, &dup)?)?;
        return Err(err);
    }
    let sections = p
        .sections
        .iter()
        .map(|s| {
            (
                s.id,
                s.name.clone(),
                s.station,
                Model {
                    inner: resolved(&p, s),
                },
            )
        })
        .collect();
    Ok((p.title.clone(), to_py(py, &p.soils)?, sections))
}

#[pymodule]
fn _slope(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("FILE_VERSION", slope::FILE_VERSION)?;
    m.add_class::<Model>()?;
    m.add_class::<CancelFlag>()?;
    m.add_function(wrap_pyfunction!(examples, m)?)?;
    m.add_function(wrap_pyfunction!(factors_catalog, m)?)?;
    m.add_function(wrap_pyfunction!(seismic_coefficients, m)?)?;
    m.add_function(wrap_pyfunction!(seismic_tables, m)?)?;
    m.add_function(wrap_pyfunction!(sliding_block, m)?)?;
    m.add_function(wrap_pyfunction!(validate_project, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_sections, m)?)?;
    m.add_function(wrap_pyfunction!(project_to_json, m)?)?;
    m.add_function(wrap_pyfunction!(project_from_json, m)?)?;
    m.add("PROJECT_FILE_VERSION", slope::project::PROJECT_FILE_VERSION)?;
    m.add("SLOPE3D_FILE_VERSION", slope::three_d::SLOPE3D_FILE_VERSION)?;
    m.add("_InvalidModelError", py.get_type::<_InvalidModelError>())?;
    m.add("_RequestError", py.get_type::<_RequestError>())?;
    m.add("_SpecError", py.get_type::<_SpecError>())?;
    m.add("_NotFoundError", py.get_type::<_NotFoundError>())?;
    m.add("_InUseError", py.get_type::<_InUseError>())?;
    m.add("_CancelledError", py.get_type::<_CancelledError>())?;
    Ok(())
}
