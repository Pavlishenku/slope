use slope::{Model, PoreCondition, Reinforcement, Situation, Soil, Strength};

use super::entity::{Family, Target};
use super::format::{format_number, format_quantity, Unit};
use super::i18n::{tr, trf, Key, Lang};
use super::view::situation_label;

#[derive(Clone, Debug, PartialEq)]
pub struct TreeFamily {
    pub family: Family,

    pub label: String,
    pub children: Vec<TreeLine>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TreeLine {
    pub target: Target,
    pub text: String,
}

pub fn tree(m: &Model, lang: Lang) -> Vec<TreeFamily> {
    Family::ALL
        .iter()
        .map(|f| TreeFamily {
            family: *f,
            label: trf(
                lang,
                Key::TreeFamily,
                &[tr(lang, f.plural()), &f.count(m).to_string()],
            ),
            children: f
                .ids(m)
                .into_iter()
                .filter_map(|id| {
                    let t = Target::new(*f, id);
                    line(m, t, lang).map(|text| TreeLine { target: t, text })
                })
                .collect(),
        })
        .collect()
}

pub fn line(m: &Model, t: Target, lang: Lang) -> Option<String> {
    let n = |v: f64| format_number(v, lang);
    let id = t.id().to_string();
    Some(match t {
        Target::Point(i) => {
            let p = m.point(i)?;
            trf(lang, Key::TreePoint, &[&id, &n(p.x), &n(p.z)])
        }
        Target::Soil(i) => soil_line(m.soil(i)?, lang),
        Target::Region(i) => {
            let r = m.region(i)?;
            let soil = m
                .soil(r.soil)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| trf(lang, Key::NameSoil, &[&r.soil.to_string()]));
            trf(
                lang,
                Key::TreeRegion,
                &[&id, &soil, &r.points.len().to_string()],
            )
        }
        Target::WaterLine(i) => {
            let w = m.water_line(i)?;
            trf(
                lang,
                Key::TreeWaterLine,
                &[&id, &w.name, &w.points.len().to_string()],
            )
        }
        Target::Reinforcement(i) => {
            let r = m.reinforcement(i)?;
            let len = format_quantity(reinforcement_length(r), Unit::Length, lang);
            trf(
                lang,
                Key::TreeReinforcement,
                &[&id, r.name(), tr(lang, reinforcement_kind(r)), &len],
            )
        }
        Target::Situation(i) => situation_line(m.situation(i)?, lang),
    })
}

fn soil_line(s: &Soil, lang: Lang) -> String {
    let g = format_quantity(s.gamma, Unit::UnitWeight, lang);
    let props = match &s.strength {
        Strength::MohrCoulomb { c, phi } => trf(
            lang,
            Key::TreeSoilMc,
            &[
                &g,
                &format_quantity(*c, Unit::Pressure, lang),
                &format_quantity(*phi, Unit::Angle, lang),
            ],
        ),
        Strength::Undrained { cu, .. } => trf(
            lang,
            Key::TreeSoilCu,
            &[&g, &format_quantity(*cu, Unit::Pressure, lang)],
        ),
        st => trf(
            lang,
            Key::TreeSoilOther,
            &[&g, &super::strength_form::summary(st, lang)],
        ),
    };
    trf(lang, Key::TreeSoil, &[&s.id.to_string(), &s.name, &props])
}

fn situation_line(s: &Situation, lang: Lang) -> String {
    let mut parts = vec![tr(lang, kind_key(s.kind)).to_string()];
    match s.water.phreatic {
        Some(w) => parts.push(trf(lang, Key::TreeWaterOn, &[&w.to_string()])),
        None if s.water.soils.is_empty() => parts.push(tr(lang, Key::TreeDry).to_string()),
        None => {}
    }
    if s.water
        .soils
        .iter()
        .any(|o| matches!(o.condition, PoreCondition::Ru { .. }))
    {
        parts.push("ru".to_string());
    }
    if let Some(g) = s.water.grid {
        parts.push(trf(lang, Key::TreeGridOn, &[&g.to_string()]));
    }
    if !s.loads.is_empty() {
        parts.push(trf(lang, Key::TreeLoads, &[&s.loads.len().to_string()]));
    }
    if let Some((kh, _)) = slope::seismic::effective(s) {
        let code = if s.seismic_code.is_some() {
            " (EN 1998-5)"
        } else {
            ""
        };
        parts.push(format!("kh = {}{code}", format_number(kh, lang)));
    }
    if s.newmark.is_some() {
        parts.push("Newmark".to_string());
    }
    parts.push(s.factors.name.clone());
    trf(
        lang,
        Key::TreeSituation,
        &[
            &s.id.to_string(),
            &situation_label(s, lang),
            &parts.join(", "),
        ],
    )
}

pub fn kind_key(k: slope::SituationKind) -> Key {
    match k {
        slope::SituationKind::Durable => Key::KindDurable,
        slope::SituationKind::Transient => Key::KindTransient,
        slope::SituationKind::Accidental => Key::KindAccidental,
        slope::SituationKind::Seismic => Key::KindSeismic,
    }
}

pub fn reinforcement_kind(r: &Reinforcement) -> Key {
    match r {
        Reinforcement::Nail { .. } => Key::ReinfNail,
        Reinforcement::Anchor { .. } => Key::ReinfAnchor,
        Reinforcement::Geosynthetic { .. } => Key::ReinfGeosynthetic,
        Reinforcement::Pile { .. } => Key::ReinfPile,
    }
}

pub fn reinforcement_length(r: &Reinforcement) -> f64 {
    match r {
        Reinforcement::Nail { length, .. } => *length,
        Reinforcement::Anchor {
            free_length,
            bond_length,
            ..
        } => free_length + bond_length,
        Reinforcement::Geosynthetic { x1, x2, .. } => x2 - x1,
        Reinforcement::Pile {
            z_top, z_bottom, ..
        } => z_top - z_bottom,
    }
}
