use slope::{
    Correlation, Distribution, Histogram, Model, PoreCondition, Probabilistic, ProbabilisticMethod,
    ProbabilisticReport, RandomTarget, RandomVariable, ReliabilityApproach, ReliabilityResult,
    Strength,
};

use super::commands::Command;
use super::display::{Align, DisplayList, Prim, Role};
use super::format::{format_number, format_round, nice_near, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::note::{Block, NoteCell, NoteTable, FIGURE};
use super::palette::{
    BG_BOTTOM, BG_TOP, BLUE, BLUE_FILL, BORDER, MUTED, ORANGE, PINK, TEXT_SOFT, YELLOW,
};
use super::raster::{text_width, Pattern};
use super::tables::{
    display, format_plain, parse_choice, parse_si, Cell, CellError, NOT_APPLICABLE,
};
use super::view::{method_name, situation_label};

pub fn settings(m: &Model) -> Option<&Probabilistic> {
    m.probabilistic.as_ref()
}

fn id_name(id: u32, name: &str) -> String {
    format!("{id} — {name}")
}

fn with(m: &Model, after: Probabilistic) -> Option<Command> {
    Command::set_probabilistic(m, Some(after), Key::CmdProbaEdit, &[])
}

fn edit(
    m: &Model,
    f: impl FnOnce(&mut Probabilistic) -> Result<(), CellError>,
) -> Result<Option<Command>, CellError> {
    let mut p = settings(m).cloned().ok_or(CellError::NotApplicable)?;
    f(&mut p)?;
    Ok(with(m, p))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetKind {
    Cohesion,
    FrictionAngle,
    TanFriction,
    UnitWeight,
    SaturatedUnitWeight,
    UndrainedStrength,
    PoreRatio,
    WaterLevel,
    LoadFactor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RefFamily {
    Soil,
    WaterLine,

    Load,
}

impl TargetKind {
    pub const ALL: [TargetKind; 9] = [
        TargetKind::Cohesion,
        TargetKind::FrictionAngle,
        TargetKind::TanFriction,
        TargetKind::UnitWeight,
        TargetKind::SaturatedUnitWeight,
        TargetKind::UndrainedStrength,
        TargetKind::PoreRatio,
        TargetKind::WaterLevel,
        TargetKind::LoadFactor,
    ];

    pub fn of(t: &RandomTarget) -> TargetKind {
        match t {
            RandomTarget::Cohesion { .. } => TargetKind::Cohesion,
            RandomTarget::FrictionAngle { .. } => TargetKind::FrictionAngle,
            RandomTarget::TanFriction { .. } => TargetKind::TanFriction,
            RandomTarget::UnitWeight { .. } => TargetKind::UnitWeight,
            RandomTarget::SaturatedUnitWeight { .. } => TargetKind::SaturatedUnitWeight,
            RandomTarget::UndrainedStrength { .. } => TargetKind::UndrainedStrength,
            RandomTarget::PoreRatio { .. } => TargetKind::PoreRatio,
            RandomTarget::WaterLevel { .. } => TargetKind::WaterLevel,
            RandomTarget::LoadFactor { .. } => TargetKind::LoadFactor,
        }
    }

    pub fn unit(self) -> Unit {
        match self {
            TargetKind::Cohesion | TargetKind::UndrainedStrength => Unit::Pressure,
            TargetKind::FrictionAngle => Unit::Angle,
            TargetKind::UnitWeight | TargetKind::SaturatedUnitWeight => Unit::UnitWeight,
            TargetKind::WaterLevel => Unit::Length,
            TargetKind::TanFriction | TargetKind::PoreRatio | TargetKind::LoadFactor => Unit::None,
        }
    }

    pub fn family(self) -> RefFamily {
        match self {
            TargetKind::WaterLevel => RefFamily::WaterLine,
            TargetKind::LoadFactor => RefFamily::Load,
            _ => RefFamily::Soil,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                TargetKind::Cohesion => Key::ColC,
                TargetKind::FrictionAngle => Key::ColPhi,
                TargetKind::TanFriction => Key::TargetTanPhi,
                TargetKind::UnitWeight => Key::ColGamma,
                TargetKind::SaturatedUnitWeight => Key::ColGammaSat,
                TargetKind::UndrainedStrength => Key::ColCu,
                TargetKind::PoreRatio => Key::TargetRu,
                TargetKind::WaterLevel => Key::TargetWaterLevel,
                TargetKind::LoadFactor => Key::TargetLoadFactor,
            },
        )
    }

    pub fn target(self, id: u32) -> RandomTarget {
        match self {
            TargetKind::Cohesion => RandomTarget::Cohesion { soil: id },
            TargetKind::FrictionAngle => RandomTarget::FrictionAngle { soil: id },
            TargetKind::TanFriction => RandomTarget::TanFriction { soil: id },
            TargetKind::UnitWeight => RandomTarget::UnitWeight { soil: id },
            TargetKind::SaturatedUnitWeight => RandomTarget::SaturatedUnitWeight { soil: id },
            TargetKind::UndrainedStrength => RandomTarget::UndrainedStrength { soil: id },
            TargetKind::PoreRatio => RandomTarget::PoreRatio { soil: id },
            TargetKind::WaterLevel => RandomTarget::WaterLevel { line: id },
            TargetKind::LoadFactor => RandomTarget::LoadFactor { load: id },
        }
    }

    fn default_spread(self) -> f64 {
        match self {
            TargetKind::Cohesion | TargetKind::UndrainedStrength => 0.3,
            TargetKind::FrictionAngle | TargetKind::TanFriction => 0.1,
            TargetKind::UnitWeight | TargetKind::SaturatedUnitWeight => 0.05,
            TargetKind::PoreRatio | TargetKind::LoadFactor => 0.2,
            TargetKind::WaterLevel => 0.5,
        }
    }
}

pub fn target_ref(t: &RandomTarget) -> u32 {
    match *t {
        RandomTarget::Cohesion { soil }
        | RandomTarget::FrictionAngle { soil }
        | RandomTarget::TanFriction { soil }
        | RandomTarget::UnitWeight { soil }
        | RandomTarget::SaturatedUnitWeight { soil }
        | RandomTarget::UndrainedStrength { soil }
        | RandomTarget::PoreRatio { soil } => soil,
        RandomTarget::WaterLevel { line } => line,
        RandomTarget::LoadFactor { load } => load,
    }
}

pub fn ref_options(m: &Model, fam: RefFamily, situation: u32, lang: Lang) -> Vec<(u32, String)> {
    match fam {
        RefFamily::Soil => m
            .soils
            .iter()
            .map(|s| (s.id, id_name(s.id, &s.name)))
            .collect(),
        RefFamily::WaterLine => m
            .water_lines
            .iter()
            .map(|w| (w.id, id_name(w.id, &w.name)))
            .collect(),
        RefFamily::Load => m
            .situation(situation)
            .map(|s| {
                s.loads
                    .iter()
                    .enumerate()
                    .map(|(i, l)| {
                        let k = i as u32 + 1;
                        (k, id_name(k, &load_text(l, lang)))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn load_text(l: &slope::Load, lang: Lang) -> String {
    match l {
        slope::Load::Strip { x1, x2, .. } => trf(
            lang,
            Key::TargetStripLoad,
            &[&format_plain(*x1, lang), &format_plain(*x2, lang)],
        ),
        slope::Load::Line { x, .. } => trf(lang, Key::TargetLineLoad, &[&format_plain(*x, lang)]),
    }
}

pub fn model_value(m: &Model, situation: u32, t: &RandomTarget) -> Option<f64> {
    let soil = |id: u32| m.soil(id);
    Some(match *t {
        RandomTarget::Cohesion { soil: id } => match soil(id)?.strength {
            Strength::MohrCoulomb { c, .. } => c,
            _ => return None,
        },
        RandomTarget::FrictionAngle { soil: id } => match soil(id)?.strength {
            Strength::MohrCoulomb { phi, .. } => phi,
            _ => return None,
        },
        RandomTarget::TanFriction { soil: id } => match soil(id)?.strength {
            Strength::MohrCoulomb { phi, .. } => phi.tan(),
            _ => return None,
        },
        RandomTarget::UnitWeight { soil: id } => soil(id)?.gamma,
        RandomTarget::SaturatedUnitWeight { soil: id } => soil(id)?.gamma_sat_or_gamma(),
        RandomTarget::UndrainedStrength { soil: id } => match soil(id)?.strength {
            Strength::Undrained { cu, .. } => cu,
            _ => return None,
        },
        RandomTarget::PoreRatio { soil: id } => m
            .situation(situation)?
            .water
            .soils
            .iter()
            .find_map(|o| match o.condition {
                PoreCondition::Ru { ru } if o.soil == id => Some(ru),
                _ => None,
            })?,
        RandomTarget::WaterLevel { line } => {
            m.water_line(line)?;
            0.0
        }
        RandomTarget::LoadFactor { load } => {
            let s = m.situation(situation)?;
            if load == 0 || load as usize > s.loads.len() {
                return None;
            }
            1.0
        }
    })
}

pub fn new_variable(m: &Model, situation: u32, t: RandomTarget) -> Option<RandomVariable> {
    let mean = model_value(m, situation, &t)?;
    let kind = TargetKind::of(&t);
    let std_dev = match kind {
        TargetKind::WaterLevel => kind.default_spread(),
        _ => (kind.default_spread() * mean).abs(),
    };
    Some(RandomVariable {
        target: t,
        distribution: Distribution::Normal,
        mean,
        std_dev,
        min: None,
        max: None,
    })
}

fn applicable(m: &Model, situation: u32, t: RandomTarget) -> bool {
    let Some(v) = new_variable(m, situation, t) else {
        return false;
    };
    let p = Probabilistic {
        situation,
        variables: vec![v],
        correlations: Vec::new(),
        method: ProbabilisticMethod::Fosm,
        bins: 20,
    };
    !slope::validate::probabilistic(m, &p)
        .iter()
        .any(|d| d.code == "probabilistic.unknown_target")
}

pub fn available_targets(m: &Model, situation: u32, lang: Lang) -> Vec<RandomTarget> {
    TargetKind::ALL
        .iter()
        .flat_map(|k| {
            ref_options(m, k.family(), situation, lang)
                .into_iter()
                .map(move |(id, _)| k.target(id))
        })
        .filter(|t| applicable(m, situation, *t))
        .collect()
}

pub fn target_label(m: &Model, situation: u32, t: &RandomTarget, lang: Lang) -> String {
    let k = TargetKind::of(t);
    let id = target_ref(t);
    let ent = ref_options(m, k.family(), situation, lang)
        .into_iter()
        .find(|(i, _)| *i == id)
        .map_or_else(|| id.to_string(), |(_, n)| n);
    format!("{} — {ent}", k.label(lang))
}

pub fn enable(m: &Model, lang: Lang) -> Option<Command> {
    if m.probabilistic.is_some() {
        return None;
    }
    let situation = m.situations.first()?.id;
    let t = *available_targets(m, situation, lang).first()?;
    let p = Probabilistic {
        situation,
        variables: vec![new_variable(m, situation, t)?],
        correlations: Vec::new(),
        method: ProbabilisticMethod::MonteCarlo {
            samples: 1000,
            seed: 1,
            research: false,
        },
        bins: 20,
    };
    Command::set_probabilistic(m, Some(p), Key::CmdProbaOn, &[])
}

pub fn disable(m: &Model) -> Option<Command> {
    m.probabilistic.as_ref()?;
    Command::set_probabilistic(m, None, Key::CmdProbaOff, &[])
}

pub fn situation_choices(m: &Model, lang: Lang) -> Vec<String> {
    m.situations
        .iter()
        .map(|s| id_name(s.id, &situation_label(s, lang)))
        .collect()
}

pub fn situation_text(m: &Model, lang: Lang) -> String {
    let Some(p) = settings(m) else {
        return String::new();
    };
    match m.situation(p.situation) {
        Some(s) => id_name(s.id, &situation_label(s, lang)),
        None => p.situation.to_string(),
    }
}

pub fn set_situation(m: &Model, text: &str, lang: Lang) -> Result<Option<Command>, CellError> {
    let i = parse_choice(text, &situation_choices(m, lang))
        .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))?;
    let id = m.situations[i].id;
    edit(m, |p| {
        p.situation = id;
        Ok(())
    })
}

pub fn add_variable(m: &Model, lang: Lang) -> Option<Command> {
    let p = settings(m)?;
    let t = available_targets(m, p.situation, lang)
        .into_iter()
        .find(|t| !p.variables.iter().any(|v| same_parameter(&v.target, t)))?;
    let v = new_variable(m, p.situation, t)?;
    edit(m, |p| {
        p.variables.push(v);
        Ok(())
    })
    .ok()
    .flatten()
}

fn same_parameter(a: &RandomTarget, b: &RandomTarget) -> bool {
    let key = |t: &RandomTarget| match TargetKind::of(t) {
        TargetKind::TanFriction => (TargetKind::FrictionAngle, target_ref(t)),
        k => (k, target_ref(t)),
    };
    key(a) == key(b)
}

pub fn delete_variable(m: &Model, i: usize) -> Option<Command> {
    edit(m, |p| {
        if i >= p.variables.len() {
            return Err(CellError::NotApplicable);
        }
        p.variables.remove(i);
        let k = i as u32 + 1;
        p.correlations.retain(|c| c.first != k && c.second != k);
        for c in &mut p.correlations {
            if c.first > k {
                c.first -= 1;
            }
            if c.second > k {
                c.second -= 1;
            }
        }
        Ok(())
    })
    .ok()
    .flatten()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VarCol {
    Index,
    Kind,
    Ref,
    Distribution,
    Mean,
    StdDev,

    Cov,
    Min,
    Max,
}

impl VarCol {
    pub const ALL: [VarCol; 9] = [
        VarCol::Index,
        VarCol::Kind,
        VarCol::Ref,
        VarCol::Distribution,
        VarCol::Mean,
        VarCol::StdDev,
        VarCol::Cov,
        VarCol::Min,
        VarCol::Max,
    ];

    pub fn header(self, lang: Lang) -> String {
        tr(
            lang,
            match self {
                VarCol::Index => Key::ColId,
                VarCol::Kind => Key::ColParameter,
                VarCol::Ref => Key::ColEntity,
                VarCol::Distribution => Key::ColDistribution,
                VarCol::Mean => Key::ColMean,
                VarCol::StdDev => Key::ColStdDev,
                VarCol::Cov => Key::ColCov,
                VarCol::Min => Key::ColMin,
                VarCol::Max => Key::ColMax,
            },
        )
        .to_string()
    }

    pub fn is_choice(self) -> bool {
        matches!(self, VarCol::Kind | VarCol::Ref | VarCol::Distribution)
    }

    pub fn is_numeric(self) -> bool {
        !self.is_choice()
    }
}

pub fn kind_with_unit(k: TargetKind, lang: Lang) -> String {
    match k.unit().symbol() {
        "" => k.label(lang).to_string(),
        u => format!("{} [{u}]", k.label(lang)),
    }
}

pub fn var_choices(m: &Model, i: usize, col: VarCol, lang: Lang) -> Vec<String> {
    let Some(p) = settings(m) else {
        return Vec::new();
    };
    match col {
        VarCol::Kind => TargetKind::ALL
            .iter()
            .map(|k| kind_with_unit(*k, lang))
            .collect(),
        VarCol::Ref => match p.variables.get(i) {
            Some(v) => ref_options(m, TargetKind::of(&v.target).family(), p.situation, lang)
                .into_iter()
                .map(|(_, n)| n)
                .collect(),
            None => Vec::new(),
        },
        VarCol::Distribution => vec![
            tr(lang, Key::DistNormal).to_string(),
            tr(lang, Key::DistLognormal).to_string(),
        ],
        _ => Vec::new(),
    }
}

pub fn var_cell(m: &Model, i: usize, col: VarCol, lang: Lang) -> Cell {
    let na = Cell {
        text: NOT_APPLICABLE.into(),
        editable: false,
    };
    let Some(p) = settings(m) else {
        return na;
    };
    let Some(v) = p.variables.get(i) else {
        return na;
    };
    let k = TargetKind::of(&v.target);
    let num = |si: f64| Cell {
        text: display(si, k.unit(), lang),
        editable: true,
    };
    match col {
        VarCol::Index => Cell {
            text: (i + 1).to_string(),
            editable: false,
        },
        VarCol::Kind => Cell {
            text: kind_with_unit(k, lang),
            editable: true,
        },
        VarCol::Ref => {
            let id = target_ref(&v.target);
            Cell {
                text: ref_options(m, k.family(), p.situation, lang)
                    .into_iter()
                    .find(|(x, _)| *x == id)
                    .map_or_else(|| id.to_string(), |(_, n)| n),
                editable: true,
            }
        }
        VarCol::Distribution => Cell {
            text: var_choices(m, i, col, lang)
                [usize::from(v.distribution == Distribution::Lognormal)]
            .clone(),
            editable: true,
        },
        VarCol::Mean => num(v.mean),
        VarCol::StdDev => num(v.std_dev),
        VarCol::Cov => Cell {
            text: if v.mean != 0.0 {
                format_round(v.std_dev / v.mean.abs(), lang)
            } else {
                NOT_APPLICABLE.into()
            },
            editable: false,
        },
        VarCol::Min => v.min.map_or(
            Cell {
                text: NOT_APPLICABLE.into(),
                editable: true,
            },
            num,
        ),
        VarCol::Max => v.max.map_or(
            Cell {
                text: NOT_APPLICABLE.into(),
                editable: true,
            },
            num,
        ),
    }
}

pub fn set_var(
    m: &Model,
    i: usize,
    col: VarCol,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let p = settings(m).ok_or(CellError::NotApplicable)?;
    let v = p.variables.get(i).ok_or(CellError::NotApplicable)?.clone();
    let sit = p.situation;
    let unit = TargetKind::of(&v.target).unit();
    let pick = || {
        let opts = var_choices(m, i, col, lang);
        parse_choice(text, &opts).ok_or_else(|| CellError::UnknownChoice(text.trim().into()))
    };
    let new = match col {
        VarCol::Kind => {
            let k = TargetKind::ALL[pick()?];
            if k == TargetKind::of(&v.target) {
                return Ok(None);
            }

            let same = k.target(target_ref(&v.target));
            let t = if k.family() == TargetKind::of(&v.target).family() && applicable(m, sit, same)
            {
                same
            } else {
                ref_options(m, k.family(), sit, lang)
                    .into_iter()
                    .map(|(id, _)| k.target(id))
                    .find(|t| applicable(m, sit, *t))
                    .unwrap_or(same)
            };
            new_variable(m, sit, t).unwrap_or(RandomVariable { target: t, ..v })
        }
        VarCol::Ref => {
            let k = TargetKind::of(&v.target);
            let (id, _) = ref_options(m, k.family(), sit, lang)
                .into_iter()
                .nth(pick()?)
                .ok_or(CellError::NotApplicable)?;
            let t = k.target(id);
            if t == v.target {
                return Ok(None);
            }
            new_variable(m, sit, t).unwrap_or(RandomVariable { target: t, ..v })
        }
        VarCol::Distribution => RandomVariable {
            distribution: if pick()? == 1 {
                Distribution::Lognormal
            } else {
                Distribution::Normal
            },
            ..v
        },
        VarCol::Mean => RandomVariable {
            mean: parse_si(text, unit)?,
            ..v
        },
        VarCol::StdDev => RandomVariable {
            std_dev: parse_si(text, unit)?,
            ..v
        },
        VarCol::Min | VarCol::Max => {
            let t = text.trim();
            let b = if t.is_empty() || t == NOT_APPLICABLE {
                None
            } else {
                Some(parse_si(t, unit)?)
            };
            if col == VarCol::Min {
                RandomVariable { min: b, ..v }
            } else {
                RandomVariable { max: b, ..v }
            }
        }
        VarCol::Index | VarCol::Cov => return Err(CellError::NotApplicable),
    };
    edit(m, |p| {
        p.variables[i] = new;
        Ok(())
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CorrCol {
    First,
    Second,
    Rho,
}

impl CorrCol {
    pub const ALL: [CorrCol; 3] = [CorrCol::First, CorrCol::Second, CorrCol::Rho];

    pub fn header(self, lang: Lang) -> String {
        tr(
            lang,
            match self {
                CorrCol::First => Key::ColVariable1,
                CorrCol::Second => Key::ColVariable2,
                CorrCol::Rho => Key::ColRho,
            },
        )
        .to_string()
    }
}

pub fn variable_choices(m: &Model, lang: Lang) -> Vec<String> {
    let Some(p) = settings(m) else {
        return Vec::new();
    };
    p.variables
        .iter()
        .enumerate()
        .map(|(i, v)| id_name(i as u32 + 1, &target_label(m, p.situation, &v.target, lang)))
        .collect()
}

pub fn corr_cell(m: &Model, i: usize, col: CorrCol, lang: Lang) -> Cell {
    let Some(c) = settings(m).and_then(|p| p.correlations.get(i)) else {
        return Cell {
            text: NOT_APPLICABLE.into(),
            editable: false,
        };
    };
    let var = |k: u32| {
        variable_choices(m, lang)
            .get((k as usize).wrapping_sub(1))
            .cloned()
            .unwrap_or_else(|| k.to_string())
    };
    Cell {
        text: match col {
            CorrCol::First => var(c.first),
            CorrCol::Second => var(c.second),
            CorrCol::Rho => format_plain(c.rho, lang),
        },
        editable: true,
    }
}

pub fn add_correlation(m: &Model) -> Option<Command> {
    let p = settings(m)?;
    let n = p.variables.len() as u32;
    let listed = |a: u32, b: u32| {
        p.correlations
            .iter()
            .any(|c| (c.first.min(c.second), c.first.max(c.second)) == (a, b))
    };
    let (a, b) = (1..=n)
        .flat_map(|a| (a + 1..=n).map(move |b| (a, b)))
        .find(|(a, b)| !listed(*a, *b))?;
    edit(m, |p| {
        p.correlations.push(Correlation {
            first: a,
            second: b,
            rho: 0.0,
        });
        Ok(())
    })
    .ok()
    .flatten()
}

pub fn delete_correlation(m: &Model, i: usize) -> Option<Command> {
    edit(m, |p| {
        if i >= p.correlations.len() {
            return Err(CellError::NotApplicable);
        }
        p.correlations.remove(i);
        Ok(())
    })
    .ok()
    .flatten()
}

pub fn set_corr(
    m: &Model,
    i: usize,
    col: CorrCol,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let opts = variable_choices(m, lang);
    edit(m, |p| {
        let c = p.correlations.get_mut(i).ok_or(CellError::NotApplicable)?;
        match col {
            CorrCol::Rho => c.rho = parse_si(text, Unit::None)?,
            CorrCol::First | CorrCol::Second => {
                let k = parse_choice(text, &opts)
                    .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))?
                    as u32
                    + 1;
                if col == CorrCol::First {
                    c.first = k;
                } else {
                    c.second = k;
                }
            }
        }
        Ok(())
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MethodKind {
    MonteCarlo,
    Fosm,
    PointEstimate,
}

impl MethodKind {
    pub const ALL: [MethodKind; 3] = [
        MethodKind::MonteCarlo,
        MethodKind::Fosm,
        MethodKind::PointEstimate,
    ];

    pub fn of(m: &ProbabilisticMethod) -> MethodKind {
        match m {
            ProbabilisticMethod::MonteCarlo { .. } => MethodKind::MonteCarlo,
            ProbabilisticMethod::Fosm => MethodKind::Fosm,
            ProbabilisticMethod::PointEstimate => MethodKind::PointEstimate,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                MethodKind::MonteCarlo => Key::ProbaMonteCarlo,
                MethodKind::Fosm => Key::ProbaFosm,
                MethodKind::PointEstimate => Key::ProbaPointEstimate,
            },
        )
    }
}

pub fn approach_label(a: ReliabilityApproach, lang: Lang) -> &'static str {
    match a {
        ReliabilityApproach::MonteCarlo => MethodKind::MonteCarlo,
        ReliabilityApproach::Fosm => MethodKind::Fosm,
        ReliabilityApproach::PointEstimate => MethodKind::PointEstimate,
    }
    .label(lang)
}

pub fn set_method(m: &Model, k: MethodKind) -> Option<Command> {
    let p = settings(m)?;
    if MethodKind::of(&p.method) == k {
        return None;
    }
    edit(m, |p| {
        p.method = match k {
            MethodKind::MonteCarlo => ProbabilisticMethod::MonteCarlo {
                samples: 1000,
                seed: 1,
                research: false,
            },
            MethodKind::Fosm => ProbabilisticMethod::Fosm,
            MethodKind::PointEstimate => ProbabilisticMethod::PointEstimate,
        };
        Ok(())
    })
    .ok()
    .flatten()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MethodField {
    Samples,
    Seed,
    Bins,
}

impl MethodField {
    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                MethodField::Samples => Key::ProbaSamples,
                MethodField::Seed => Key::ProbaSeed,
                MethodField::Bins => Key::ProbaBins,
            },
        )
    }
}

pub fn method_fields(p: &Probabilistic) -> Vec<MethodField> {
    match p.method {
        ProbabilisticMethod::MonteCarlo { .. } => {
            vec![MethodField::Samples, MethodField::Seed, MethodField::Bins]
        }
        _ => Vec::new(),
    }
}

pub fn method_field_text(p: &Probabilistic, f: MethodField) -> String {
    match (f, &p.method) {
        (MethodField::Samples, ProbabilisticMethod::MonteCarlo { samples, .. }) => {
            samples.to_string()
        }
        (MethodField::Seed, ProbabilisticMethod::MonteCarlo { seed, .. }) => seed.to_string(),
        (MethodField::Bins, _) => p.bins.to_string(),
        _ => NOT_APPLICABLE.into(),
    }
}

pub fn set_method_field(
    m: &Model,
    f: MethodField,
    text: &str,
) -> Result<Option<Command>, CellError> {
    let t = text.trim().replace([' ', '\u{a0}', '\u{202f}'], "");
    let bad = || CellError::NotACount(text.trim().into());
    edit(m, |p| {
        match (f, &mut p.method) {
            (MethodField::Samples, ProbabilisticMethod::MonteCarlo { samples, .. }) => {
                *samples = t.parse().map_err(|_| bad())?
            }
            (MethodField::Seed, ProbabilisticMethod::MonteCarlo { seed, .. }) => {
                *seed = t.parse().map_err(|_| bad())?
            }
            (MethodField::Bins, _) => p.bins = t.parse().map_err(|_| bad())?,
            _ => return Err(CellError::NotApplicable),
        }
        Ok(())
    })
}

pub fn research(p: &Probabilistic) -> Option<bool> {
    match p.method {
        ProbabilisticMethod::MonteCarlo { research, .. } => Some(research),
        _ => None,
    }
}

pub fn set_research(m: &Model, on: bool) -> Option<Command> {
    edit(m, |p| match &mut p.method {
        ProbabilisticMethod::MonteCarlo { research, .. } if *research != on => {
            *research = on;
            Ok(())
        }
        _ => Err(CellError::NotApplicable),
    })
    .ok()
    .flatten()
}

pub fn probability(p: f64, lang: Lang) -> String {
    format_number(p, lang)
}

pub fn summary_rows(
    r: &ReliabilityResult,
    approach: ReliabilityApproach,
    lang: Lang,
) -> Vec<(String, String)> {
    let n = |v: Option<f64>| v.map_or_else(|| NOT_APPLICABLE.into(), |x| format_number(x, lang));
    let pr = |v: Option<f64>| v.map_or_else(|| NOT_APPLICABLE.into(), |x| probability(x, lang));
    let mut rows = vec![
        (
            tr(lang, Key::ProbaFsMeanValues).to_string(),
            n(r.fs_mean_values),
        ),
        (tr(lang, Key::ProbaMean).to_string(), n(r.mean)),
        (tr(lang, Key::ProbaStd).to_string(), n(r.std_dev)),
        (tr(lang, Key::ProbaBeta).to_string(), n(r.beta_normal)),
        (tr(lang, Key::ProbaBetaLn).to_string(), n(r.beta_lognormal)),
        (tr(lang, Key::ProbaPfNormal).to_string(), pr(r.pf_normal)),
        (
            tr(lang, Key::ProbaPfLognormal).to_string(),
            pr(r.pf_lognormal),
        ),
    ];
    if approach == ReliabilityApproach::MonteCarlo {
        let pf = match (r.pf, r.pf_interval) {
            (Some(p), Some((a, b))) => trf(
                lang,
                Key::ProbaPfInterval,
                &[
                    &probability(p, lang),
                    &probability(a, lang),
                    &probability(b, lang),
                ],
            ),
            (p, _) => pr(p),
        };
        rows.push((tr(lang, Key::ProbaPf).to_string(), pf));
    }
    rows.push((
        tr(lang, Key::ProbaEvaluations).to_string(),
        trf(
            lang,
            Key::ProbaEvaluationsValue,
            &[
                &r.n_evaluations.to_string(),
                &r.n_valid.to_string(),
                &r.n_failed.to_string(),
                &r.n_below_one.to_string(),
            ],
        ),
    ));
    rows
}

pub fn journal_lines(r: &ProbabilisticReport, lang: Lang) -> Vec<String> {
    let n = |v: Option<f64>| v.map_or_else(|| NOT_APPLICABLE.into(), |x| format_number(x, lang));
    r.methods
        .iter()
        .map(|x| {
            let pf = if r.approach == ReliabilityApproach::MonteCarlo {
                x.pf
            } else {
                x.pf_lognormal
            };
            trf(
                lang,
                Key::JournalProbaSummary,
                &[
                    method_name(x.method, lang),
                    &n(x.mean),
                    &n(x.std_dev),
                    &n(x.beta_lognormal.or(x.beta_normal)),
                    &pf.map_or_else(|| NOT_APPLICABLE.into(), |p| probability(p, lang)),
                ],
            )
        })
        .collect()
}

pub fn rejections_text(r: &ProbabilisticReport, lang: Lang) -> String {
    trf(
        lang,
        Key::ProbaRejections,
        &[
            &r.n_rejected_bounds.to_string(),
            &r.n_rejected_domain.to_string(),
        ],
    )
}

pub fn variance_rows(
    m: &Model,
    p: &Probabilistic,
    r: &ReliabilityResult,
    lang: Lang,
) -> Vec<(String, String)> {
    r.variance_shares
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let name = p.variables.get(i).map_or_else(
                || (i + 1).to_string(),
                |v| id_name(i as u32 + 1, &target_label(m, p.situation, &v.target, lang)),
            );
            (name, format!("{} %", format_round(100.0 * s, lang)))
        })
        .collect()
}

pub fn values_csv(r: &ProbabilisticReport, lang: Lang) -> String {
    let sep = match lang {
        Lang::Fr => ";",
        Lang::En => ",",
    };
    let mut out = String::new();
    let mut head = vec![tr(lang, Key::ColId).to_string()];
    head.extend(
        r.methods
            .iter()
            .map(|x| format!("F {}", method_name(x.method, lang))),
    );
    out.push_str(&head.join(sep));
    out.push('\n');
    let n = r.methods.iter().map(|x| x.values.len()).max().unwrap_or(0);
    for k in 0..n {
        let mut row = vec![(k + 1).to_string()];
        for x in &r.methods {
            row.push(
                x.values
                    .get(k)
                    .copied()
                    .flatten()
                    .map_or_else(String::new, |v| format_plain(v, lang)),
            );
        }
        out.push_str(&row.join(sep));
        out.push('\n');
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistFrame {
    pub f0: f64,
    pub f1: f64,

    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,

    pub count_max: u32,
}

impl HistFrame {
    pub fn x(&self, f: f64) -> f64 {
        self.left as f64 + (f - self.f0) / (self.f1 - self.f0) * (self.right - self.left) as f64
    }

    pub fn y(&self, count: u32) -> f64 {
        self.bottom as f64
            - count as f64 / self.count_max.max(1) as f64 * (self.bottom - self.top) as f64
    }
}

pub fn axis_range(h: &Histogram) -> (f64, f64) {
    let (mut a, mut b) = (h.lower, h.upper);
    if b <= a {
        a -= 0.05;
        b += 0.05;
    }
    let w = b - a;
    if (a - 2.0 * w..=b + 2.0 * w).contains(&1.0) {
        a = a.min(1.0);
        b = b.max(1.0);
    }
    let pad = 0.03 * (b - a);
    (a - pad, b + pad)
}

pub fn ticks(a: f64, b: f64, n: usize) -> Vec<f64> {
    let step = nice_near((b - a) / n.max(1) as f64);
    if step <= 0.0 {
        return Vec::new();
    }
    let k0 = (a / step).ceil() as i64;
    let k1 = (b / step).floor() as i64;
    (k0..=k1).map(|k| k as f64 * step).collect()
}

pub fn histogram_list(
    h: &Histogram,
    r: &ReliabilityResult,
    (w, ht): (i32, i32),
    lang: Lang,
) -> (DisplayList, HistFrame) {
    let mut l = DisplayList::new(w, ht);
    let (w, ht) = (l.width, l.height);
    l.push(
        Role::Background,
        Prim::Background {
            top: BG_TOP,
            bottom: BG_BOTTOM,
            band: 4,
        },
    );
    let count_max_raw = h.counts.iter().copied().max().unwrap_or(0);
    let yt = ticks(0.0, count_max_raw.max(1) as f64, 4);
    let count_max = yt.last().map_or(1, |t| *t as u32).max(count_max_raw).max(1);
    let label_w = yt
        .iter()
        .map(|t| text_width(&format_round(*t, lang), 1))
        .max()
        .unwrap_or(6);
    let (f0, f1) = axis_range(h);
    let frame = HistFrame {
        f0,
        f1,
        left: 6 + label_w + 4,
        top: 24,
        right: w - 10,
        bottom: ht - 18,
        count_max,
    };
    let outline = Some(BG_TOP);

    let mut title = trf(
        lang,
        Key::HistTitle,
        &[method_name(r.method, lang), &r.n_valid.to_string()],
    );
    if text_width(&title, 1) > w - 12 {
        title = format!("F — {}", method_name(r.method, lang));
    }
    l.text(
        Role::Title,
        (6, 12),
        &title,
        TEXT_SOFT,
        outline,
        1,
        Align::Left,
    );

    for t in &yt {
        let y = frame.y(*t as u32).round() as i32;
        l.push(
            Role::Grid,
            Prim::Polyline {
                pts: vec![
                    (frame.left as f64, y as f64 + 0.5),
                    (frame.right as f64, y as f64 + 0.5),
                ],
                colour: BORDER,
                width: 1,
                dash: Some((1, 2)),
            },
        );
        let s = format_round(*t, lang);
        l.text(
            Role::Legend,
            (frame.left - 4 - text_width(&s, 1), y + 4),
            &s,
            MUTED,
            None,
            1,
            Align::Right,
        );
    }

    let n = h.counts.len().max(1);
    let bw = (h.upper - h.lower) / n as f64;
    for (i, c) in h.counts.iter().enumerate() {
        if *c == 0 {
            continue;
        }
        let a = h.lower + i as f64 * bw;
        let b = a + bw;
        let x0 = frame.x(a).round() as i32;
        let x1 = (frame.x(b).round() as i32).max(x0 + 1);
        let gap = i32::from(x1 - x0 >= 4);
        let y0 = frame.y(*c).round() as i32;
        let below = 0.5 * (a + b) < 1.0;
        let (fill, edge) = if below {
            (PINK.mix(BG_TOP, 0.35), PINK)
        } else {
            (BLUE_FILL, BLUE)
        };
        let (bx, bwid, bh) = (x0, (x1 - x0 - gap).max(1), (frame.bottom - y0).max(1));
        l.push(
            Role::HistogramBar,
            Prim::Rect {
                x: bx,
                y: frame.bottom - bh,
                w: bwid,
                h: bh,
                colour: fill,
                pattern: Pattern::Solid,
            },
        );
        l.push(
            Role::HistogramBar,
            Prim::Rect {
                x: bx,
                y: frame.bottom - bh,
                w: bwid,
                h: 1,
                colour: edge,
                pattern: Pattern::Solid,
            },
        );
    }

    let axis_y = frame.bottom as f64 + 0.5;
    l.push(
        Role::Axis,
        Prim::Polyline {
            pts: vec![
                (frame.left as f64 - 0.5, axis_y),
                (frame.right as f64, axis_y),
            ],
            colour: TEXT_SOFT,
            width: 1,
            dash: None,
        },
    );
    l.push(
        Role::Axis,
        Prim::Polyline {
            pts: vec![
                (frame.left as f64 - 0.5, frame.top as f64),
                (frame.left as f64 - 0.5, axis_y),
            ],
            colour: TEXT_SOFT,
            width: 1,
            dash: None,
        },
    );
    let xt = ticks(f0, f1, ((frame.right - frame.left) / 40).max(2) as usize);
    for t in &xt {
        let x = frame.x(*t).floor() + 0.5;
        l.push(
            Role::Axis,
            Prim::Polyline {
                pts: vec![(x, axis_y), (x, axis_y + 3.0)],
                colour: TEXT_SOFT,
                width: 1,
                dash: None,
            },
        );
        let s = format_round(*t, lang);
        let tw = text_width(&s, 1);
        l.text(
            Role::Legend,
            (x as i32 - tw / 2, frame.bottom + 13),
            &s,
            MUTED,
            None,
            1,
            Align::Centre,
        );
    }
    l.text(
        Role::Legend,
        (frame.right + 2, frame.bottom + 13),
        "F",
        TEXT_SOFT,
        None,
        1,
        Align::Left,
    );

    let mut marks = Vec::new();
    if (f0..=f1).contains(&1.0) {
        marks.push((1.0, ORANGE, trf(lang, Key::HistOne, &[]), Some((2, 2))));
    }
    if let Some(mu) = r.mean.filter(|v| (f0..=f1).contains(v)) {
        marks.push((mu, YELLOW, trf(lang, Key::HistMean, &[]), None));
    }
    for (k, (f, colour, text, dash)) in marks.into_iter().enumerate() {
        let x = frame.x(f).floor() + 0.5;
        l.push(
            Role::Threshold,
            Prim::Polyline {
                pts: vec![(x, frame.top as f64 - 2.0), (x, axis_y)],
                colour,
                width: 1,
                dash,
            },
        );
        let tw = text_width(&text, 1);
        let right_side = (x as i32 + 3 + tw) < frame.right;
        let tx = if right_side {
            x as i32 + 3
        } else {
            x as i32 - 2 - tw
        };
        l.text(
            Role::Threshold,
            (tx, frame.top + 7 + 10 * k as i32),
            &text,
            colour,
            outline,
            1,
            if right_side {
                Align::Left
            } else {
                Align::Right
            },
        );
    }
    (l, frame)
}

use super::note::pairs_table;

pub fn note_blocks(m: &Model, report: Option<&ProbabilisticReport>, lang: Lang) -> Vec<Block> {
    let mut out = Vec::new();
    let Some(p) = settings(m) else {
        return out;
    };
    out.push(Block::Heading(tr(lang, Key::NoteProba).into()));
    let mut rows = vec![
        (
            tr(lang, Key::ColSituation).to_string(),
            situation_text(m, lang),
        ),
        (
            tr(lang, Key::ProbaMethodLabel).to_string(),
            MethodKind::of(&p.method).label(lang).to_string(),
        ),
    ];
    for f in method_fields(p) {
        rows.push((f.label(lang).to_string(), method_field_text(p, f)));
    }
    if let Some(on) = research(p) {
        rows.push((
            tr(lang, Key::ProbaResearch).to_string(),
            tr(lang, if on { Key::NoteYes } else { Key::NoteNo }).to_string(),
        ));
    }
    out.push(Block::Table(pairs_table(rows, lang)));
    out.push(Block::SubHeading(tr(lang, Key::ProbaVariables).into()));
    out.push(Block::Table(NoteTable {
        headers: VarCol::ALL.iter().map(|c| c.header(lang)).collect(),
        rows: (0..p.variables.len())
            .map(|i| {
                VarCol::ALL
                    .iter()
                    .map(|c| {
                        let t = var_cell(m, i, *c, lang).text;
                        if c.is_numeric() {
                            NoteCell::num(t)
                        } else {
                            NoteCell::text(t)
                        }
                    })
                    .collect()
            })
            .collect(),
    }));
    if p.correlations.is_empty() {
        out.push(Block::Para(tr(lang, Key::ProbaNoCorrelation).into()));
    } else {
        out.push(Block::SubHeading(tr(lang, Key::ProbaCorrelations).into()));
        out.push(Block::Table(NoteTable {
            headers: CorrCol::ALL.iter().map(|c| c.header(lang)).collect(),
            rows: (0..p.correlations.len())
                .map(|i| {
                    CorrCol::ALL
                        .iter()
                        .map(|c| NoteCell::text(corr_cell(m, i, *c, lang).text))
                        .collect()
                })
                .collect(),
        }));
    }
    let Some(r) = report else {
        out.push(Block::Para(tr(lang, Key::NoteNoProba).into()));
        return out;
    };
    for x in &r.methods {
        out.push(Block::SubHeading(trf(
            lang,
            Key::ResProbaHead,
            &[method_name(x.method, lang), &r.situation.to_string()],
        )));
        out.push(Block::Table(pairs_table(
            summary_rows(x, r.approach, lang),
            lang,
        )));
        if let Some(h) = &x.histogram {
            let (list, _) = histogram_list(h, x, FIGURE, lang);
            out.push(Block::Figure {
                list,
                caption: trf(
                    lang,
                    Key::NoteFigHist,
                    &[method_name(x.method, lang), &x.n_valid.to_string()],
                ),
            });
        }
        let shares = variance_rows(m, p, x, lang);
        if !shares.is_empty() {
            out.push(Block::Para(tr(lang, Key::ProbaVarianceShares).into()));
            out.push(Block::Table(NoteTable {
                headers: vec![
                    tr(lang, Key::ProbaVariables).into(),
                    tr(lang, Key::ColShare).into(),
                ],
                rows: shares
                    .into_iter()
                    .map(|(a, b)| vec![NoteCell::text(a), NoteCell::num(b)])
                    .collect(),
            }));
        }
    }
    if r.approach == ReliabilityApproach::MonteCarlo {
        out.push(Block::Para(rejections_text(r, lang)));
    }
    out
}
