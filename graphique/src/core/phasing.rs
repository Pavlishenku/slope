use slope::{
    Calculation, Factors, Load, LoadNature, Method, MethodResult, Model, Phasing, Seismic, Stage,
    StageAction, StagedReport, Strength, Water,
};

use super::commands::Command;
use super::format::{format_number, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::loads_table::{edited_load, LoadCol};
use super::note::{Block, NoteCell, NoteTable, FIGURE};
use super::strength_form::{self, Field as LawField, Law};
use super::tables::{display, parse_choice, parse_si, CellError, NOT_APPLICABLE};
use super::view::{fs_step, method_name, section_list, situation_label, FsStep, ViewOptions};

pub fn phasing(m: &Model) -> Option<&Phasing> {
    m.phasing.as_ref()
}

fn id_name(id: u32, name: &str) -> String {
    format!("{id} — {name}")
}

fn with(m: &Model, after: Phasing, label: Key, args: &[String]) -> Option<Command> {
    Command::set_phasing(m, Some(after), label, args)
}

fn edit_stage(m: &Model, stage: usize, f: impl FnOnce(&mut Stage) -> bool) -> Option<Command> {
    let mut ph = phasing(m)?.clone();
    let st = ph.stages.get_mut(stage)?;
    let id = st.id;
    if !f(st) {
        return None;
    }
    with(m, ph, Key::CmdStageEdit, &[id.to_string()])
}

fn edit_action(
    m: &Model,
    stage: usize,
    action: usize,
    f: impl FnOnce(&mut StageAction) -> Result<(), CellError>,
) -> Result<Option<Command>, CellError> {
    let mut ph = phasing(m).cloned().ok_or(CellError::NotApplicable)?;
    let st = ph.stages.get_mut(stage).ok_or(CellError::NotApplicable)?;
    let id = st.id;
    let a = st.actions.get_mut(action).ok_or(CellError::NotApplicable)?;
    f(a)?;
    Ok(with(m, ph, Key::CmdStageEdit, &[id.to_string()]))
}

pub fn enable(m: &Model, lang: Lang) -> Option<Command> {
    if m.phasing.is_some() {
        return None;
    }
    let situation = m.situations.first()?.id;
    let ph = Phasing {
        situation,
        inactive_regions: Vec::new(),
        stages: vec![Stage {
            id: 1,
            name: trf(lang, Key::StageDefaultName, &["1"]),
            actions: Vec::new(),
            calculation: None,
        }],
    };
    Command::set_phasing(m, Some(ph), Key::CmdPhasingOn, &[])
}

pub fn disable(m: &Model) -> Option<Command> {
    m.phasing.as_ref()?;
    Command::set_phasing(m, None, Key::CmdPhasingOff, &[])
}

pub fn situation_choices(m: &Model, lang: Lang) -> Vec<String> {
    m.situations
        .iter()
        .map(|s| id_name(s.id, &situation_label(s, lang)))
        .collect()
}

pub fn situation_text(m: &Model, lang: Lang) -> String {
    let Some(ph) = phasing(m) else {
        return String::new();
    };
    match m.situation(ph.situation) {
        Some(s) => id_name(s.id, &situation_label(s, lang)),
        None => ph.situation.to_string(),
    }
}

pub fn set_situation(m: &Model, text: &str, lang: Lang) -> Result<Option<Command>, CellError> {
    let mut ph = phasing(m).cloned().ok_or(CellError::NotApplicable)?;
    let i = parse_choice(text, &situation_choices(m, lang))
        .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))?;
    ph.situation = m.situations[i].id;
    Ok(with(m, ph, Key::CmdPhasingEdit, &[]))
}

pub fn toggle_inactive_region(m: &Model, region: u32) -> Option<Command> {
    let mut ph = phasing(m)?.clone();
    if let Some(i) = ph.inactive_regions.iter().position(|r| *r == region) {
        ph.inactive_regions.remove(i);
    } else {
        ph.inactive_regions.push(region);
        ph.inactive_regions.sort_unstable();
    }
    with(m, ph, Key::CmdPhasingEdit, &[])
}

pub fn add_stage(m: &Model, lang: Lang) -> Option<Command> {
    let mut ph = phasing(m)?.clone();
    let id = Model::next_id(ph.stages.iter().map(|s| s.id));
    ph.stages.push(Stage {
        id,
        name: trf(lang, Key::StageDefaultName, &[&id.to_string()]),
        actions: Vec::new(),
        calculation: None,
    });
    with(m, ph, Key::CmdStageAdd, &[id.to_string()])
}

pub fn delete_stage(m: &Model, stage: usize) -> Option<Command> {
    let mut ph = phasing(m)?.clone();
    if stage >= ph.stages.len() {
        return None;
    }
    let st = ph.stages.remove(stage);
    with(m, ph, Key::CmdStageDelete, &[st.id.to_string()])
}

pub fn move_stage(m: &Model, stage: usize, up: bool) -> Option<Command> {
    let mut ph = phasing(m)?.clone();
    let other = if up { stage.checked_sub(1)? } else { stage + 1 };
    if other >= ph.stages.len() || stage >= ph.stages.len() {
        return None;
    }
    ph.stages.swap(stage, other);
    let id = ph.stages[other].id;
    with(m, ph, Key::CmdStageMove, &[id.to_string()])
}

pub fn rename_stage(m: &Model, stage: usize, name: &str) -> Option<Command> {
    edit_stage(m, stage, |s| {
        if s.name == name {
            return false;
        }
        s.name = name.to_string();
        true
    })
}

pub fn set_own_calculation(m: &Model, stage: usize, on: bool) -> Option<Command> {
    edit_stage(m, stage, |s| {
        if s.calculation.is_some() == on {
            return false;
        }
        s.calculation = on.then(|| m.calculation.clone());
        true
    })
}

pub fn set_stage_calculation(m: &Model, stage: usize, c: Calculation) -> Option<Command> {
    edit_stage(m, stage, |s| {
        if s.calculation.as_ref() == Some(&c) {
            return false;
        }
        s.calculation = Some(c);
        true
    })
}

pub fn stage_line(s: &Stage, lang: Lang) -> String {
    trf(
        lang,
        Key::StageLine,
        &[&s.id.to_string(), &s.name, &s.actions.len().to_string()],
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionKind {
    RemoveRegions,
    AddRegions,
    SetRegionSoil,
    SetStrength,
    SetUnitWeights,
    SetWater,
    SetPhreatic,
    AddLoads,
    SetLoads,
    ActivateReinforcements,
    DeactivateReinforcements,
    SetSeismic,
    SetFactors,
}

impl ActionKind {
    pub const ALL: [ActionKind; 13] = [
        ActionKind::RemoveRegions,
        ActionKind::AddRegions,
        ActionKind::SetRegionSoil,
        ActionKind::SetStrength,
        ActionKind::SetUnitWeights,
        ActionKind::SetWater,
        ActionKind::SetPhreatic,
        ActionKind::AddLoads,
        ActionKind::SetLoads,
        ActionKind::ActivateReinforcements,
        ActionKind::DeactivateReinforcements,
        ActionKind::SetSeismic,
        ActionKind::SetFactors,
    ];

    pub fn of(a: &StageAction) -> ActionKind {
        match a {
            StageAction::RemoveRegions { .. } => ActionKind::RemoveRegions,
            StageAction::AddRegions { .. } => ActionKind::AddRegions,
            StageAction::SetRegionSoil { .. } => ActionKind::SetRegionSoil,
            StageAction::SetStrength { .. } => ActionKind::SetStrength,
            StageAction::SetUnitWeights { .. } => ActionKind::SetUnitWeights,
            StageAction::SetWater { .. } => ActionKind::SetWater,
            StageAction::SetPhreatic { .. } => ActionKind::SetPhreatic,
            StageAction::AddLoads { .. } => ActionKind::AddLoads,
            StageAction::SetLoads { .. } => ActionKind::SetLoads,
            StageAction::ActivateReinforcements { .. } => ActionKind::ActivateReinforcements,
            StageAction::DeactivateReinforcements { .. } => ActionKind::DeactivateReinforcements,
            StageAction::SetSeismic { .. } => ActionKind::SetSeismic,
            StageAction::SetFactors { .. } => ActionKind::SetFactors,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                ActionKind::RemoveRegions => Key::ActionRemoveRegions,
                ActionKind::AddRegions => Key::ActionAddRegions,
                ActionKind::SetRegionSoil => Key::ActionSetRegionSoil,
                ActionKind::SetStrength => Key::ActionSetStrength,
                ActionKind::SetUnitWeights => Key::ActionSetUnitWeights,
                ActionKind::SetWater => Key::ActionSetWater,
                ActionKind::SetPhreatic => Key::ActionSetPhreatic,
                ActionKind::AddLoads => Key::ActionAddLoads,
                ActionKind::SetLoads => Key::ActionSetLoads,
                ActionKind::ActivateReinforcements => Key::ActionActivate,
                ActionKind::DeactivateReinforcements => Key::ActionDeactivate,
                ActionKind::SetSeismic => Key::ActionSetSeismic,
                ActionKind::SetFactors => Key::ActionSetFactors,
            },
        )
    }
}

fn base_situation(m: &Model) -> Option<&slope::Situation> {
    m.situation(phasing(m)?.situation)
        .or_else(|| m.situations.first())
}

pub fn new_action(m: &Model, kind: ActionKind) -> Option<StageAction> {
    let base = base_situation(m);
    Some(match kind {
        ActionKind::RemoveRegions => StageAction::RemoveRegions {
            regions: Vec::new(),
        },
        ActionKind::AddRegions => StageAction::AddRegions {
            regions: Vec::new(),
        },
        ActionKind::SetRegionSoil => {
            let r = m.regions.first()?;
            StageAction::SetRegionSoil {
                region: r.id,
                soil: r.soil,
            }
        }
        ActionKind::SetStrength => {
            let s = m.soils.first()?;
            StageAction::SetStrength {
                soil: s.id,
                strength: s.strength.clone(),
            }
        }
        ActionKind::SetUnitWeights => {
            let s = m.soils.first()?;
            StageAction::SetUnitWeights {
                soil: s.id,
                gamma: s.gamma,
                gamma_sat: s.gamma_sat,
            }
        }
        ActionKind::SetWater => StageAction::SetWater {
            water: base.map(|s| s.water.clone()).unwrap_or_default(),
        },
        ActionKind::SetPhreatic => StageAction::SetPhreatic {
            line: base.and_then(|s| s.water.phreatic),
        },
        ActionKind::AddLoads => StageAction::AddLoads { loads: Vec::new() },
        ActionKind::SetLoads => StageAction::SetLoads { loads: Vec::new() },
        ActionKind::ActivateReinforcements => StageAction::ActivateReinforcements {
            reinforcements: Vec::new(),
        },
        ActionKind::DeactivateReinforcements => StageAction::DeactivateReinforcements {
            reinforcements: Vec::new(),
        },
        ActionKind::SetSeismic => StageAction::SetSeismic { seismic: None },
        ActionKind::SetFactors => StageAction::SetFactors {
            factors: base.map(|s| s.factors.clone()).unwrap_or_default(),
        },
    })
}

pub fn add_action(m: &Model, stage: usize, kind: ActionKind) -> Option<Command> {
    let a = new_action(m, kind)?;
    edit_stage(m, stage, |s| {
        s.actions.push(a);
        true
    })
}

pub fn delete_action(m: &Model, stage: usize, action: usize) -> Option<Command> {
    edit_stage(m, stage, |s| {
        if action >= s.actions.len() {
            return false;
        }
        s.actions.remove(action);
        true
    })
}

pub fn move_action(m: &Model, stage: usize, action: usize, up: bool) -> Option<Command> {
    edit_stage(m, stage, |s| {
        let other = if up {
            match action.checked_sub(1) {
                Some(o) => o,
                None => return false,
            }
        } else {
            action + 1
        };
        if other >= s.actions.len() || action >= s.actions.len() {
            return false;
        }
        s.actions.swap(action, other);
        true
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionField {
    Region,
    Soil,

    Model,

    Law(LawField),
    Gamma,
    GammaSat,

    WaterFrom,
    Phreatic,

    LoadsFrom,

    Seismic,
    Kh,
    Kv,
    FactorSet,
    Required,
}

impl ActionField {
    pub fn unit(self) -> Unit {
        match self {
            ActionField::Gamma | ActionField::GammaSat => Unit::UnitWeight,
            _ => Unit::None,
        }
    }

    pub fn label(self, lang: Lang) -> String {
        let k = match self {
            ActionField::Region => Key::ColRegion,
            ActionField::Soil => Key::ColSoil,
            ActionField::Model => Key::ColSoilModel,
            ActionField::Law(f) => return f.label(lang),
            ActionField::Gamma => Key::ColGamma,
            ActionField::GammaSat => Key::ColGammaSat,
            ActionField::WaterFrom => Key::FieldWaterFrom,
            ActionField::Phreatic => Key::ColPhreatic,
            ActionField::LoadsFrom => Key::FieldLoadsFrom,
            ActionField::Seismic => Key::FieldSeismic,
            ActionField::Kh => Key::ColKh,
            ActionField::Kv => Key::ColKv,
            ActionField::FactorSet => Key::ColFactorSet,
            ActionField::Required => Key::ColFsRequired,
        };
        let name = tr(lang, k);
        match self.unit().symbol() {
            "" => name.to_string(),
            u => format!("{name} [{u}]"),
        }
    }

    pub fn is_choice(self) -> bool {
        matches!(
            self,
            ActionField::Region
                | ActionField::Soil
                | ActionField::Model
                | ActionField::WaterFrom
                | ActionField::Phreatic
                | ActionField::LoadsFrom
                | ActionField::Seismic
                | ActionField::FactorSet
        ) || matches!(self, ActionField::Law(f) if f.is_choice())
    }
}

pub fn fields(a: &StageAction) -> Vec<ActionField> {
    use ActionField as F;
    match a {
        StageAction::SetRegionSoil { .. } => vec![F::Region, F::Soil],
        StageAction::SetStrength { strength, .. } => [F::Soil, F::Model]
            .into_iter()
            .chain(strength_form::fields(strength).into_iter().map(F::Law))
            .collect(),
        StageAction::SetUnitWeights { .. } => vec![F::Soil, F::Gamma, F::GammaSat],
        StageAction::SetWater { .. } => vec![F::WaterFrom, F::Phreatic],
        StageAction::SetPhreatic { .. } => vec![F::Phreatic],
        StageAction::AddLoads { .. } | StageAction::SetLoads { .. } => vec![F::LoadsFrom],
        StageAction::SetSeismic { seismic } => match seismic {
            Some(_) => vec![F::Seismic, F::Kh, F::Kv],
            None => vec![F::Seismic],
        },
        StageAction::SetFactors { .. } => vec![F::FactorSet, F::Required],
        _ => Vec::new(),
    }
}

pub fn field_choices(m: &Model, f: ActionField, lang: Lang) -> Vec<String> {
    match f {
        ActionField::Region => m
            .regions
            .iter()
            .map(|r| {
                let soil = m.soil(r.soil).map_or("", |s| s.name.as_str());
                id_name(r.id, soil)
            })
            .collect(),
        ActionField::Soil => m.soils.iter().map(|s| id_name(s.id, &s.name)).collect(),
        ActionField::Model => strength_form::law_choices(lang),
        ActionField::Law(f) if f.is_choice() => strength_form::undrained_choices(lang),
        ActionField::WaterFrom | ActionField::LoadsFrom => std::iter::once(NOT_APPLICABLE.into())
            .chain(situation_choices(m, lang))
            .collect(),
        ActionField::Phreatic => std::iter::once(NOT_APPLICABLE.to_string())
            .chain(m.water_lines.iter().map(|w| id_name(w.id, &w.name)))
            .collect(),
        ActionField::Seismic => vec![
            tr(lang, Key::SeismicNone).to_string(),
            tr(lang, Key::SeismicPseudoStatic).to_string(),
        ],
        ActionField::FactorSet => slope::factors::catalog()
            .into_iter()
            .map(|(_, f)| f.name)
            .collect(),
        _ => Vec::new(),
    }
}

fn soil_text(m: &Model, id: u32) -> String {
    match m.soil(id) {
        Some(s) => id_name(s.id, &s.name),
        None => id.to_string(),
    }
}

fn line_text(m: &Model, line: Option<u32>) -> String {
    match line {
        None => NOT_APPLICABLE.into(),
        Some(id) => match m.water_line(id) {
            Some(w) => id_name(w.id, &w.name),
            None => id.to_string(),
        },
    }
}

fn same_as<T: PartialEq>(
    m: &Model,
    lang: Lang,
    value: &T,
    of: impl Fn(&slope::Situation) -> &T,
) -> String {
    m.situations.iter().find(|s| of(s) == value).map_or_else(
        || NOT_APPLICABLE.into(),
        |s| id_name(s.id, &situation_label(s, lang)),
    )
}

pub fn field_text(m: &Model, a: &StageAction, f: ActionField, lang: Lang) -> String {
    use ActionField as F;
    let num = |si: f64| display(si, f.unit(), lang);
    match (f, a) {
        (F::Region, StageAction::SetRegionSoil { region, .. }) => {
            let opts = field_choices(m, F::Region, lang);
            let pre = format!("{region} — ");
            opts.into_iter()
                .find(|o| o.starts_with(&pre))
                .unwrap_or_else(|| region.to_string())
        }
        (F::Soil, StageAction::SetRegionSoil { soil, .. })
        | (F::Soil, StageAction::SetStrength { soil, .. })
        | (F::Soil, StageAction::SetUnitWeights { soil, .. }) => soil_text(m, *soil),
        (F::Model, StageAction::SetStrength { strength, .. }) => {
            Law::of(strength).label(lang).into()
        }
        (F::Law(f), StageAction::SetStrength { strength, .. }) => {
            strength_form::text(strength, f, lang)
        }
        (F::Gamma, StageAction::SetUnitWeights { gamma, .. }) => num(*gamma),
        (F::GammaSat, StageAction::SetUnitWeights { gamma_sat, .. }) => {
            gamma_sat.map_or_else(|| NOT_APPLICABLE.into(), num)
        }
        (F::WaterFrom, StageAction::SetWater { water }) => same_as(m, lang, water, |s| &s.water),
        (F::Phreatic, StageAction::SetWater { water }) => line_text(m, water.phreatic),
        (F::Phreatic, StageAction::SetPhreatic { line }) => line_text(m, *line),
        (F::LoadsFrom, StageAction::AddLoads { loads })
        | (F::LoadsFrom, StageAction::SetLoads { loads }) => {
            if loads.is_empty() {
                NOT_APPLICABLE.into()
            } else {
                same_as(m, lang, loads, |s| &s.loads)
            }
        }
        (F::Seismic, StageAction::SetSeismic { seismic }) => tr(
            lang,
            if seismic.is_some() {
                Key::SeismicPseudoStatic
            } else {
                Key::SeismicNone
            },
        )
        .into(),
        (F::Kh, StageAction::SetSeismic { seismic: Some(s) }) => num(s.kh),
        (F::Kv, StageAction::SetSeismic { seismic: Some(s) }) => num(s.kv),
        (F::FactorSet, StageAction::SetFactors { factors }) => factors.name.clone(),
        (F::Required, StageAction::SetFactors { factors }) => num(factors.required),
        _ => NOT_APPLICABLE.into(),
    }
}

pub fn field_editable(a: &StageAction, f: ActionField) -> bool {
    fields(a).contains(&f)
}

fn choice_index(text: &str, opts: &[String]) -> Result<usize, CellError> {
    parse_choice(text, opts).ok_or_else(|| CellError::UnknownChoice(text.trim().into()))
}

fn strength_of_law(m: &Model, soil: u32, current: &Strength, law: Law) -> Strength {
    match m.soil(soil).map(|s| &s.strength) {
        Some(own) if Law::of(own) == law => own.clone(),
        _ => strength_form::with_law(current, law),
    }
}

pub fn edited_action(
    m: &Model,
    a: &StageAction,
    f: ActionField,
    text: &str,
    lang: Lang,
) -> Result<StageAction, CellError> {
    use ActionField as F;
    let mut a = a.clone();
    let opts = field_choices(m, f, lang);
    let pick = || choice_index(text, &opts);
    let value = || parse_si(text, f.unit());
    match (f, &mut a) {
        (F::Region, StageAction::SetRegionSoil { region, .. }) => {
            *region = m.regions[pick()?].id;
        }
        (F::Soil, StageAction::SetRegionSoil { soil, .. }) => *soil = m.soils[pick()?].id,
        (F::Soil, StageAction::SetStrength { soil, strength }) => {
            let s = &m.soils[pick()?];
            *soil = s.id;
            *strength = s.strength.clone();
        }
        (
            F::Soil,
            StageAction::SetUnitWeights {
                soil,
                gamma,
                gamma_sat,
            },
        ) => {
            let s = &m.soils[pick()?];
            *soil = s.id;
            *gamma = s.gamma;
            *gamma_sat = s.gamma_sat;
        }
        (F::Model, StageAction::SetStrength { soil, strength }) => {
            let law = Law::ALL[pick()?];
            *strength = strength_of_law(m, *soil, strength, law);
        }
        (F::Law(lf), StageAction::SetStrength { strength, .. }) => {
            *strength = strength_form::edited(strength, lf, text, lang)?;
        }
        (F::Gamma, StageAction::SetUnitWeights { gamma, .. }) => *gamma = value()?,
        (F::GammaSat, StageAction::SetUnitWeights { gamma_sat, .. }) => {
            let t = text.trim();
            *gamma_sat = if t.is_empty() || t == NOT_APPLICABLE {
                None
            } else {
                Some(value()?)
            };
        }
        (F::WaterFrom, StageAction::SetWater { water }) => {
            let i = pick()?;
            if i > 0 {
                *water = m.situations[i - 1].water.clone();
            }
        }
        (F::Phreatic, StageAction::SetWater { water }) => {
            let i = pick()?;
            water.phreatic = (i > 0).then(|| m.water_lines[i - 1].id);
        }
        (F::Phreatic, StageAction::SetPhreatic { line }) => {
            let i = pick()?;
            *line = (i > 0).then(|| m.water_lines[i - 1].id);
        }
        (F::LoadsFrom, StageAction::AddLoads { loads })
        | (F::LoadsFrom, StageAction::SetLoads { loads }) => {
            let i = pick()?;
            *loads = if i > 0 {
                m.situations[i - 1].loads.clone()
            } else {
                Vec::new()
            };
        }
        (F::Seismic, StageAction::SetSeismic { seismic }) => {
            let on = pick()? == 1;
            if on != seismic.is_some() {
                *seismic = on.then_some(Seismic { kh: 0.1, kv: 0.0 });
            }
        }
        (F::Kh, StageAction::SetSeismic { seismic: Some(s) }) => s.kh = value()?,
        (F::Kv, StageAction::SetSeismic { seismic: Some(s) }) => s.kv = value()?,
        (F::FactorSet, StageAction::SetFactors { factors }) => {
            let i = pick()?;
            *factors = slope::factors::catalog()
                .into_iter()
                .nth(i)
                .map(|(_, f)| f)
                .unwrap_or_else(Factors::default);
        }
        (F::Required, StageAction::SetFactors { factors }) => factors.required = value()?,
        _ => return Err(CellError::NotApplicable),
    }
    Ok(a)
}

pub fn set_field(
    m: &Model,
    stage: usize,
    action: usize,
    f: ActionField,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    edit_action(m, stage, action, |a| {
        *a = edited_action(m, a, f, text, lang)?;
        Ok(())
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdFamily {
    Regions,
    Reinforcements,
}

pub fn id_list(a: &StageAction) -> Option<(IdFamily, &[u32])> {
    match a {
        StageAction::RemoveRegions { regions } | StageAction::AddRegions { regions } => {
            Some((IdFamily::Regions, regions))
        }
        StageAction::ActivateReinforcements { reinforcements }
        | StageAction::DeactivateReinforcements { reinforcements } => {
            Some((IdFamily::Reinforcements, reinforcements))
        }
        _ => None,
    }
}

pub fn id_options(m: &Model, fam: IdFamily) -> Vec<(u32, String)> {
    match fam {
        IdFamily::Regions => m
            .regions
            .iter()
            .map(|r| {
                let soil = m.soil(r.soil).map_or("", |s| s.name.as_str());
                (r.id, id_name(r.id, soil))
            })
            .collect(),
        IdFamily::Reinforcements => m
            .reinforcements
            .iter()
            .map(|r| (r.id(), id_name(r.id(), r.name())))
            .collect(),
    }
}

pub fn toggle_id(m: &Model, stage: usize, action: usize, id: u32) -> Option<Command> {
    edit_action(m, stage, action, |a| {
        let list = match a {
            StageAction::RemoveRegions { regions } | StageAction::AddRegions { regions } => regions,
            StageAction::ActivateReinforcements { reinforcements }
            | StageAction::DeactivateReinforcements { reinforcements } => reinforcements,
            _ => return Err(CellError::NotApplicable),
        };
        if let Some(i) = list.iter().position(|x| *x == id) {
            list.remove(i);
        } else {
            list.push(id);
            list.sort_unstable();
        }
        Ok(())
    })
    .ok()
    .flatten()
}

pub fn action_loads(a: &StageAction) -> Option<&[Load]> {
    match a {
        StageAction::AddLoads { loads } | StageAction::SetLoads { loads } => Some(loads),
        _ => None,
    }
}

fn loads_mut(a: &mut StageAction) -> Result<&mut Vec<Load>, CellError> {
    match a {
        StageAction::AddLoads { loads } | StageAction::SetLoads { loads } => Ok(loads),
        _ => Err(CellError::NotApplicable),
    }
}

pub fn add_load(m: &Model, stage: usize, action: usize) -> Option<Command> {
    let xs = m.points.iter().map(|p| p.x);
    let (x0, x1) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
        (a.min(x), b.max(x))
    });
    let (x0, x1) = if x0.is_finite() && x1 > x0 {
        (x0, x1)
    } else {
        (0.0, 10.0)
    };
    let mid = 0.5 * (x0 + x1);
    let half = 0.1 * (x1 - x0);
    let load = Load::Strip {
        x1: mid - half,
        x2: mid + half,
        q1: 10.0e3,
        q2: 10.0e3,
        nature: LoadNature::Variable,
    };
    edit_action(m, stage, action, |a| {
        loads_mut(a)?.push(load);
        Ok(())
    })
    .ok()
    .flatten()
}

pub fn delete_load(m: &Model, stage: usize, action: usize, load: usize) -> Option<Command> {
    edit_action(m, stage, action, |a| {
        let l = loads_mut(a)?;
        if load >= l.len() {
            return Err(CellError::NotApplicable);
        }
        l.remove(load);
        Ok(())
    })
    .ok()
    .flatten()
}

#[allow(clippy::too_many_arguments)]
pub fn edit_load(
    m: &Model,
    stage: usize,
    action: usize,
    load: usize,
    col: LoadCol,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    edit_action(m, stage, action, |a| {
        let l = loads_mut(a)?;
        let old = l.get(load).ok_or(CellError::NotApplicable)?;
        l[load] = edited_load(old, col, text, lang)?;
        Ok(())
    })
}

fn ids_text(ids: &[u32]) -> String {
    if ids.is_empty() {
        NOT_APPLICABLE.into()
    } else {
        ids.iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn action_text(m: &Model, a: &StageAction, lang: Lang) -> String {
    let kind = ActionKind::of(a).label(lang);
    let detail = match a {
        StageAction::RemoveRegions { regions } | StageAction::AddRegions { regions } => {
            ids_text(regions)
        }
        StageAction::ActivateReinforcements { reinforcements }
        | StageAction::DeactivateReinforcements { reinforcements } => ids_text(reinforcements),
        StageAction::SetRegionSoil { region, soil } => trf(
            lang,
            Key::ActionRegionSoil,
            &[&region.to_string(), &soil_text(m, *soil)],
        ),
        StageAction::SetStrength { soil, strength } => {
            let law = super::strength_form::summary(strength, lang);
            format!("{} : {law}", soil_text(m, *soil)).replace(" : ", sep(lang))
        }
        StageAction::SetUnitWeights {
            soil,
            gamma,
            gamma_sat,
        } => {
            let mut t = format!(
                "{}{}γ = {}",
                soil_text(m, *soil),
                sep(lang),
                super::format::format_quantity(*gamma, Unit::UnitWeight, lang)
            );
            if let Some(g) = gamma_sat {
                t.push_str(&format!(
                    ", γsat = {}",
                    super::format::format_quantity(*g, Unit::UnitWeight, lang)
                ));
            }
            t
        }
        StageAction::SetWater { water } => water_text(m, water, lang),
        StageAction::SetPhreatic { line } => line_text(m, *line),
        StageAction::AddLoads { loads } | StageAction::SetLoads { loads } => {
            trf(lang, Key::ActionLoadCount, &[&loads.len().to_string()])
        }
        StageAction::SetSeismic { seismic } => match seismic {
            Some(s) => format!(
                "kh = {}, kv = {}",
                format_number(s.kh, lang),
                format_number(s.kv, lang)
            ),
            None => tr(lang, Key::SeismicNone).to_string(),
        },
        StageAction::SetFactors { factors } => factors.name.clone(),
    };
    format!("{kind}{}{detail}", sep(lang))
}

fn sep(lang: Lang) -> &'static str {
    match lang {
        Lang::Fr => " : ",
        Lang::En => ": ",
    }
}

fn water_text(m: &Model, w: &Water, lang: Lang) -> String {
    let mut t = trf(lang, Key::ActionWaterPhreatic, &[&line_text(m, w.phreatic)]);
    if !w.soils.is_empty() {
        t.push_str(&trf(
            lang,
            Key::ActionWaterSoils,
            &[&w.soils.len().to_string()],
        ));
    }
    if w.drawdown.is_some() {
        t.push_str(tr(lang, Key::ActionWaterDrawdown));
    }
    t
}

#[derive(Clone, Debug, PartialEq)]
pub struct StageView {
    pub model: Model,
    pub ghosts: Vec<Vec<(f64, f64)>>,
}

pub fn stage_view(m: &Model, stage: u32, lang: Lang) -> Option<StageView> {
    let ph = phasing(m)?;
    let (models, _) = slope::phasing::stage_models(m, ph);
    let (st, mut model) = models.into_iter().find(|(s, _)| s.id == stage)?;
    let ghosts = m
        .regions
        .iter()
        .filter(|r| !model.regions.iter().any(|x| x.id == r.id))
        .filter_map(|r| m.region_polygon(r))
        .collect();
    if let Some(s) = model.situations.first_mut() {
        s.name = trf(lang, Key::StageTitle, &[&st.id.to_string(), &st.name]);
    }
    Some(StageView { model, ghosts })
}

pub fn stage_choices(m: &Model) -> Vec<String> {
    std::iter::once(NOT_APPLICABLE.to_string())
        .chain(
            phasing(m)
                .into_iter()
                .flat_map(|p| p.stages.iter().map(|s| id_name(s.id, &s.name))),
        )
        .collect()
}

pub fn stage_of_choice(m: &Model, text: &str) -> Option<u32> {
    let i = parse_choice(text, &stage_choices(m))?;
    phasing(m)?.stages.get(i.checked_sub(1)?).map(|s| s.id)
}

pub fn stage_choice(m: &Model, stage: Option<u32>) -> String {
    let opts = stage_choices(m);
    stage
        .and_then(|id| phasing(m)?.stages.iter().position(|s| s.id == id))
        .and_then(|i| opts.get(i + 1).cloned())
        .unwrap_or_else(|| NOT_APPLICABLE.into())
}

pub fn stage_result(r: &StagedReport, stage: u32, method: Option<Method>) -> Option<&MethodResult> {
    let s = r.stages.iter().find(|s| s.stage == stage)?;
    let ms = &s.result.methods;
    method
        .and_then(|m| ms.iter().find(|x| x.method == m))
        .or_else(|| ms.first())
}

#[derive(Clone, Debug, PartialEq)]
pub struct StageRow {
    pub stage: u32,

    pub name: String,
    pub method: Method,
    pub method_name: String,
    pub fs: String,
    pub required: String,
    pub ratio: String,
    pub step: Option<FsStep>,

    pub verified: Option<bool>,
}

pub fn stage_rows(r: &StagedReport, lang: Lang) -> Vec<StageRow> {
    let mut out = Vec::new();
    for s in &r.stages {
        for (k, mr) in s.result.methods.iter().enumerate() {
            out.push(StageRow {
                stage: s.stage,
                name: if k == 0 {
                    id_name(s.stage, &s.name)
                } else {
                    String::new()
                },
                method: mr.method,
                method_name: method_name(mr.method, lang).to_string(),
                fs: mr.fs.map_or_else(|| "—".into(), |v| format_number(v, lang)),
                required: format_number(mr.required, lang),
                ratio: mr
                    .ratio()
                    .map_or_else(|| "—".into(), |v| format_number(v, lang)),
                step: mr.fs.map(|fs| fs_step(fs, mr.required)),
                verified: mr.fs.map(|fs| fs >= mr.required),
            });
        }
    }
    out
}

pub fn governing(r: &StagedReport) -> Option<(u32, Method, f64)> {
    let mut best: Option<(u32, Method, f64)> = None;
    for s in &r.stages {
        for mr in &s.result.methods {
            if let Some(q) = mr.ratio() {
                if best.is_none_or(|b| q < b.2) {
                    best = Some((s.stage, mr.method, q));
                }
            }
        }
    }
    best
}

pub fn note_blocks(m: &Model, staged: Option<&StagedReport>, lang: Lang) -> Vec<Block> {
    let mut out = Vec::new();
    let Some(ph) = phasing(m) else {
        return out;
    };
    out.push(Block::Heading(tr(lang, Key::NotePhasing).into()));
    let inactive = if ph.inactive_regions.is_empty() {
        NOT_APPLICABLE.to_string()
    } else {
        ph.inactive_regions
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    out.push(Block::Para(trf(
        lang,
        Key::NotePhasingBase,
        &[&situation_text(m, lang), &inactive],
    )));
    out.push(Block::Table(NoteTable {
        headers: vec![
            tr(lang, Key::ColStage).into(),
            tr(lang, Key::ColName).into(),
            tr(lang, Key::ColActions).into(),
            tr(lang, Key::NoteStageCalc).into(),
        ],
        rows: ph
            .stages
            .iter()
            .map(|s| {
                let actions: Vec<String> =
                    s.actions.iter().map(|a| action_text(m, a, lang)).collect();
                vec![
                    NoteCell::num(s.id.to_string()),
                    NoteCell::text(s.name.clone()),
                    NoteCell::text(if actions.is_empty() {
                        NOT_APPLICABLE.to_string()
                    } else {
                        actions.join(" ; ")
                    }),
                    NoteCell::text(tr(
                        lang,
                        if s.calculation.is_some() {
                            Key::NoteStageCalcOwn
                        } else {
                            Key::NoteStageCalcModel
                        },
                    )),
                ]
            })
            .collect(),
    }));
    let Some(r) = staged else {
        out.push(Block::Para(tr(lang, Key::NoteNoStaged).into()));
        return out;
    };
    out.push(Block::SubHeading(tr(lang, Key::NoteStagedResults).into()));
    out.push(Block::Table(NoteTable {
        headers: vec![
            tr(lang, Key::ColStage).into(),
            tr(lang, Key::ColMethod).into(),
            tr(lang, Key::ColFs).into(),
            tr(lang, Key::ColFsRequired).into(),
            tr(lang, Key::ColRatio).into(),
            tr(lang, Key::ColVerdict).into(),
        ],
        rows: stage_rows(r, lang)
            .into_iter()
            .map(|row| {
                let (v, ok) = match row.verified {
                    Some(true) => (tr(lang, Key::NoteVerified), true),
                    Some(false) => (tr(lang, Key::NoteNotVerified), false),
                    None => (tr(lang, Key::NoteNoSurface), false),
                };
                vec![
                    NoteCell::text(row.name),
                    NoteCell::text(row.method_name),
                    NoteCell::num(row.fs),
                    NoteCell::num(row.required),
                    NoteCell::num(row.ratio),
                    NoteCell {
                        verdict: Some(ok),
                        ..NoteCell::text(v)
                    },
                ]
            })
            .collect(),
    }));
    if let Some((stage, method, q)) = governing(r) {
        let name = r
            .stages
            .iter()
            .find(|s| s.stage == stage)
            .map_or_else(String::new, |s| id_name(s.stage, &s.name));
        out.push(Block::Para(trf(
            lang,
            Key::ResGoverning,
            &[&name, method_name(method, lang), &format_number(q, lang)],
        )));
    }
    for s in &r.stages {
        let (Some(mr), Some(sv)) = (s.result.methods.first(), stage_view(m, s.stage, lang)) else {
            continue;
        };
        if mr.critical.is_none() {
            continue;
        }
        let opts = ViewOptions {
            lang,
            situation: Some(s.stage),
            show_trials: false,
            ghosts: sv.ghosts,
            ..ViewOptions::default()
        };
        let (fig, _) = section_list(FIGURE.0, FIGURE.1, &sv.model, Some(mr), &opts);
        out.push(Block::Figure {
            list: fig,
            caption: trf(
                lang,
                Key::NoteFigStage,
                &[&s.stage.to_string(), &s.name, method_name(mr.method, lang)],
            ),
        });
    }
    out
}
