use serde::{Deserialize, Serialize};

use crate::model::*;
use crate::results::{Diagnostic, EntityKind, Level, StageResult, StagedReport};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Phasing {
    pub situation: u32,

    #[serde(default)]
    pub inactive_regions: Vec<u32>,

    pub stages: Vec<Stage>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    pub id: u32,
    pub name: String,

    #[serde(default)]
    pub actions: Vec<StageAction>,

    #[serde(default)]
    pub calculation: Option<Calculation>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StageAction {
    RemoveRegions {
        regions: Vec<u32>,
    },

    AddRegions {
        regions: Vec<u32>,
    },

    SetRegionSoil {
        region: u32,
        soil: u32,
    },

    SetStrength {
        soil: u32,
        strength: Strength,
    },

    SetUnitWeights {
        soil: u32,
        gamma: f64,
        #[serde(default)]
        gamma_sat: Option<f64>,
    },

    SetWater {
        water: Water,
    },

    SetPhreatic {
        line: Option<u32>,
    },

    AddLoads {
        loads: Vec<Load>,
    },

    SetLoads {
        loads: Vec<Load>,
    },

    ActivateReinforcements {
        reinforcements: Vec<u32>,
    },

    DeactivateReinforcements {
        reinforcements: Vec<u32>,
    },

    SetSeismic {
        seismic: Option<Seismic>,
    },

    SetFactors {
        factors: Factors,
    },
}

fn diag(level: Level, code: &str, message: String, entities: Vec<(EntityKind, u32)>) -> Diagnostic {
    Diagnostic {
        level,
        code: code.into(),
        message,
        entities,
        situation: None,
    }
}

pub fn stage_models(model: &Model, phasing: &Phasing) -> (Vec<(Stage, Model)>, Vec<Diagnostic>) {
    use EntityKind as K;
    use Level::*;
    let mut diags = Vec::new();
    let mut base = model.clone();
    base.phasing = None;
    base.probabilistic = None;
    let mut sit = match model.situation(phasing.situation) {
        Some(s) => s.clone(),
        None => {
            diags.push(diag(
                Error,
                "phasing.unknown_situation",
                format!("phasing: unknown situation {}", phasing.situation),
                vec![(K::Situation, phasing.situation)],
            ));
            Situation {
                id: phasing.situation,
                name: String::new(),
                kind: SituationKind::default(),
                water: Water::default(),
                loads: Vec::new(),
                seismic: None,
                factors: Factors::default(),
                inactive_reinforcements: Vec::new(),
                newmark: None,
                seismic_code: None,
            }
        }
    };
    if phasing.stages.is_empty() {
        diags.push(diag(
            Error,
            "phasing.no_stage",
            "phasing without any stage".into(),
            vec![],
        ));
    }
    let mut ids: Vec<u32> = phasing.stages.iter().map(|s| s.id).collect();
    ids.sort_unstable();
    let mut dup: Vec<u32> = ids
        .windows(2)
        .filter(|w| w[0] == w[1])
        .map(|w| w[0])
        .collect();
    dup.dedup();
    for id in dup {
        diags.push(diag(
            Error,
            "stage.duplicate_id",
            format!("duplicate stage id {id}"),
            vec![],
        ));
    }
    let mut active: Vec<bool> = model
        .regions
        .iter()
        .map(|r| !phasing.inactive_regions.contains(&r.id))
        .collect();
    for id in &phasing.inactive_regions {
        if model.region(*id).is_none() {
            diags.push(diag(
                Error,
                "stage.unknown_region",
                format!("phasing: unknown inactive region {id}"),
                vec![(K::Region, *id)],
            ));
        }
    }
    let mut out = Vec::with_capacity(phasing.stages.len());
    for st in &phasing.stages {
        let who = format!("stage {} ({})", st.id, st.name);
        let mut push = |level, code: &str, msg: String, ent: Vec<(K, u32)>| {
            diags.push(diag(level, code, format!("{who}: {msg}"), ent));
        };
        for a in &st.actions {
            match a {
                StageAction::RemoveRegions { regions } | StageAction::AddRegions { regions } => {
                    let add = matches!(a, StageAction::AddRegions { .. });
                    for id in regions {
                        match base.regions.iter().position(|r| r.id == *id) {
                            None => push(
                                Error,
                                "stage.unknown_region",
                                format!("unknown region {id}"),
                                vec![(K::Region, *id)],
                            ),
                            Some(k) if active[k] == add => push(
                                Error,
                                if add {
                                    "stage.region_present"
                                } else {
                                    "stage.region_absent"
                                },
                                format!(
                                    "region {id} is {} at this stage",
                                    if add {
                                        "already present"
                                    } else {
                                        "not present"
                                    }
                                ),
                                vec![(K::Region, *id)],
                            ),
                            Some(k) => active[k] = add,
                        }
                    }
                }
                StageAction::SetRegionSoil { region, soil } => {
                    if base.soil(*soil).is_none() {
                        push(
                            Error,
                            "stage.unknown_soil",
                            format!("unknown soil {soil}"),
                            vec![(K::Soil, *soil)],
                        );
                    } else if let Some(r) = base.regions.iter_mut().find(|r| r.id == *region) {
                        r.soil = *soil;
                    } else {
                        push(
                            Error,
                            "stage.unknown_region",
                            format!("unknown region {region}"),
                            vec![(K::Region, *region)],
                        );
                    }
                }
                StageAction::SetStrength { soil, strength } => {
                    match base.soils.iter_mut().find(|s| s.id == *soil) {
                        Some(s) => s.strength = strength.clone(),
                        None => push(
                            Error,
                            "stage.unknown_soil",
                            format!("unknown soil {soil}"),
                            vec![(K::Soil, *soil)],
                        ),
                    }
                }
                StageAction::SetUnitWeights {
                    soil,
                    gamma,
                    gamma_sat,
                } => match base.soils.iter_mut().find(|s| s.id == *soil) {
                    Some(s) => {
                        s.gamma = *gamma;
                        s.gamma_sat = *gamma_sat;
                    }
                    None => push(
                        Error,
                        "stage.unknown_soil",
                        format!("unknown soil {soil}"),
                        vec![(K::Soil, *soil)],
                    ),
                },
                StageAction::SetWater { water } => sit.water = water.clone(),
                StageAction::SetPhreatic { line } => sit.water.phreatic = *line,
                StageAction::AddLoads { loads } => sit.loads.extend(loads.iter().cloned()),
                StageAction::SetLoads { loads } => sit.loads = loads.clone(),
                StageAction::ActivateReinforcements { reinforcements }
                | StageAction::DeactivateReinforcements { reinforcements } => {
                    let on = matches!(a, StageAction::ActivateReinforcements { .. });
                    for id in reinforcements {
                        if base.reinforcement(*id).is_none() {
                            push(
                                Warning,
                                "stage.unknown_reinforcement",
                                format!("unknown reinforcement {id}"),
                                vec![(K::Reinforcement, *id)],
                            );
                            continue;
                        }
                        sit.inactive_reinforcements.retain(|r| r != id);
                        if !on {
                            sit.inactive_reinforcements.push(*id);
                        }
                    }
                }
                StageAction::SetSeismic { seismic } => sit.seismic = *seismic,
                StageAction::SetFactors { factors } => sit.factors = factors.clone(),
            }
        }
        let mut m = base.clone();
        m.regions = base
            .regions
            .iter()
            .zip(&active)
            .filter(|(_, a)| **a)
            .map(|(r, _)| r.clone())
            .collect();
        let mut s = sit.clone();
        s.id = st.id;
        s.name = st.name.clone();
        m.situations = vec![s];
        out.push((st.clone(), m));
    }
    (out, diags)
}

fn geometric(code: &str) -> bool {
    code.starts_with("model.") || code.starts_with("region.") || code.starts_with("point.")
}

pub fn check(model: &Model, phasing: &Phasing) -> Vec<Diagnostic> {
    let (stages, mut out) = stage_models(model, phasing);
    for (st, m) in &stages {
        let mut inner = crate::validate::entities(m);
        if let Some(c) = &st.calculation {
            inner.extend(crate::validate::calculation(c));
        }
        for d in inner.into_iter().filter(|d| d.level == Level::Error) {
            let code = if geometric(&d.code) {
                "stage.geometry_invalid"
            } else {
                "stage.invalid"
            };
            out.push(Diagnostic {
                level: Level::Error,
                code: code.into(),
                message: format!("stage {} ({}): {}: {}", st.id, st.name, d.code, d.message),
                entities: d.entities,
                situation: None,
            });
        }
    }
    out
}

pub fn analyze_staged(
    model: &Model,
    request: &crate::Request,
    hooks: &crate::Hooks,
) -> Result<StagedReport, crate::Error> {
    use crate::Error;
    let phasing = model
        .phasing
        .as_ref()
        .ok_or_else(|| Error::Request("the model has no phasing".into()))?;
    if request.situations.is_some() {
        return Err(Error::Request(
            "a staged analysis analyses its stages: leave `situations` unset".into(),
        ));
    }
    let mut diags = check(model, phasing);
    if let Some(c) = &request.calculation {
        diags.extend(crate::validate::calculation(c));
    }
    let errors: Vec<Diagnostic> = diags
        .iter()
        .filter(|d| d.level == Level::Error)
        .cloned()
        .collect();
    if !errors.is_empty() {
        return Err(Error::Invalid(errors));
    }
    let (stages, _) = stage_models(model, phasing);
    let n = stages.len().max(1) as f64;
    let mut out = Vec::with_capacity(stages.len());
    for (i, (st, m)) in stages.into_iter().enumerate() {
        let map = |p: f64| {
            if let Some(f) = hooks.progress {
                f((i as f64 + p) / n);
            }
        };
        let sub = crate::Hooks {
            cancel: hooks.cancel,
            progress: Some(&map),
        };
        let req = crate::Request {
            situations: None,
            calculation: st
                .calculation
                .clone()
                .or_else(|| request.calculation.clone()),
            threads: request.threads,
        };
        let mut r = crate::analyze(&m, &req, &sub)?;
        let result = r.situations.remove(0);
        out.push(StageResult {
            stage: st.id,
            name: st.name.clone(),
            result,
            diagnostics: r.diagnostics,
        });
    }
    Ok(StagedReport {
        stages: out,
        diagnostics: diags,
        provenance: crate::provenance(),
    })
}
