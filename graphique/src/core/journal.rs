use slope::{Diagnostic, Level};

use super::crack::{self, number_after, parse_crack_note};
use super::drawdown::{parse_stages, procedure_label};
use super::entity::Target;
use super::i18n::{tr, trf, Key, Lang};
use super::view::method_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    Info,
    Warning,
    Error,
}

impl From<Level> for Severity {
    fn from(l: Level) -> Self {
        match l {
            Level::Info => Severity::Info,
            Level::Warning => Severity::Warning,
            Level::Error => Severity::Error,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub time: u32,
    pub severity: Severity,
    pub text: String,

    pub entities: Vec<Target>,
}

impl Entry {
    pub fn line(&self) -> String {
        format!("{}  {}", clock(self.time), self.text)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Journal {
    pub entries: Vec<Entry>,
}

pub const JOURNAL_LIMIT: usize = 2000;

impl Journal {
    pub fn push(&mut self, time: u32, severity: Severity, text: impl Into<String>) {
        self.push_on(time, severity, text, Vec::new());
    }

    pub fn push_on(
        &mut self,
        time: u32,
        severity: Severity,
        text: impl Into<String>,
        entities: Vec<Target>,
    ) {
        self.entries.push(Entry {
            time,
            severity,
            text: text.into(),
            entities,
        });
        if self.entries.len() > JOURNAL_LIMIT {
            let extra = self.entries.len() - JOURNAL_LIMIT;
            self.entries.drain(..extra);
        }
    }

    pub fn push_diagnostics(&mut self, time: u32, diags: &[Diagnostic], lang: Lang) {
        for d in diags {
            self.push_on(
                time,
                d.level.into(),
                diagnostic_text(d, lang),
                diagnostic_targets(d),
            );
        }
    }

    pub fn push_stage_diagnostics(
        &mut self,
        time: u32,
        stage: u32,
        diags: &[Diagnostic],
        lang: Lang,
    ) {
        for d in diags {
            let mut d = d.clone();
            d.situation = None;
            d.entities
                .retain(|(k, _)| *k != slope::EntityKind::Situation);
            let text = trf(
                lang,
                Key::JournalStagePrefix,
                &[&stage.to_string(), &diagnostic_text(&d, lang)],
            );
            self.push_on(time, d.level.into(), text, diagnostic_targets(&d));
        }
    }

    pub fn push_section_diagnostics(
        &mut self,
        time: u32,
        section: &str,
        diags: &[Diagnostic],
        lang: Lang,
    ) {
        for d in diags {
            let text = trf(
                lang,
                Key::JournalSectionPrefix,
                &[section, &diagnostic_text(d, lang)],
            );
            self.push_on(time, d.level.into(), text, Vec::new());
        }
    }

    pub fn counts(&self) -> (usize, usize) {
        let w = self
            .entries
            .iter()
            .filter(|e| e.severity == Severity::Warning)
            .count();
        let e = self
            .entries
            .iter()
            .filter(|e| e.severity == Severity::Error)
            .count();
        (w, e)
    }
}

pub fn clock(seconds: u32) -> String {
    let s = seconds % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn diagnostic_targets(d: &Diagnostic) -> Vec<Target> {
    let mut t: Vec<Target> = d
        .entities
        .iter()
        .map(|(k, id)| Target::from_kernel(*k, *id))
        .collect();
    if let Some(s) = d.situation {
        if !t.contains(&Target::Situation(s)) {
            t.push(Target::Situation(s));
        }
    }
    t
}

pub fn entity_name(t: Target, lang: Lang) -> String {
    let key = match t {
        Target::Point(_) => Key::NamePoint,
        Target::Soil(_) => Key::NameSoil,
        Target::Region(_) => Key::NameRegion,
        Target::WaterLine(_) => Key::NameWaterLine,
        Target::Reinforcement(_) => Key::NameReinforcement,
        Target::Situation(_) => Key::NameSituation,
    };
    trf(lang, key, &[&t.id().to_string()])
}

pub fn diagnostic_key(code: &str) -> Option<Key> {
    Some(match code {
        "model.no_region" => Key::DiagNoRegion,
        "model.ground_gap" => Key::DiagGroundGap,
        "point.duplicate_id"
        | "soil.duplicate_id"
        | "region.duplicate_id"
        | "water.duplicate_id"
        | "situation.duplicate_id"
        | "reinforcement.duplicate_id" => Key::DiagDuplicateId,
        "point.non_finite" => Key::DiagNonFinite,
        "soil.gamma_non_positive" => Key::DiagGammaNonPositive,
        "soil.gamma_sat_below_gamma" => Key::DiagGammaSatBelow,
        "soil.phi_out_of_range" => Key::DiagPhiRange,
        "soil.phi_high" => Key::DiagPhiHigh,
        "soil.c_negative" => Key::DiagCNegative,
        "soil.cu_gradient_negative" => Key::DiagCuGradient,
        "soil.unused" => Key::DiagSoilUnused,
        "region.unknown_point" => Key::DiagUnknownPoint,
        "soil.unknown" => Key::DiagUnknownSoil,
        "region.degenerate" => Key::DiagDegenerate,
        "region.self_intersecting" => Key::DiagSelfIntersecting,
        "region.overlap" => Key::DiagOverlap,
        "water.empty" => Key::DiagWaterEmpty,
        "water.not_increasing" => Key::DiagWaterNotIncreasing,
        "situation.none" => Key::DiagNoSituation,
        "situation.unknown_water_line" => Key::DiagUnknownWaterLine,
        "situation.unknown_soil" => Key::DiagUnknownSoilOverride,
        "situation.ru_out_of_range" => Key::DiagRuRange,
        "situation.load_invalid" => Key::DiagLoadInvalid,
        "situation.seismic_out_of_range" => Key::DiagSeismicRange,
        "situation.factor_non_positive" => Key::DiagFactorNonPositive,
        "situation.unknown_reinforcement" => Key::DiagUnknownReinforcement,
        "calculation.no_method" => Key::DiagNoMethod,
        "calculation.slices_too_few" => Key::DiagSlicesTooFew,
        "reinforcement.invalid" => Key::DiagReinforcementInvalid,
        "reinforcement.prestress_above_tensile" => Key::DiagPrestressAboveTensile,
        "model.tension_crack_invalid" => Key::DiagTensionCrackInvalid,
        "situation.drawdown_no_soil" => Key::DiagDrawdownNoSoil,
        "phasing.no_stage" => Key::DiagPhasingNoStage,
        "probabilistic.no_variable" => Key::DiagProbaNoVariable,
        "probabilistic.correlation_not_positive_definite" => Key::DiagProbaNotPositiveDefinite,
        "probabilistic.samples_too_few" => Key::DiagProbaSamplesTooFew,
        "probabilistic.partial_factors" => Key::DiagProbaPartialFactors,
        "soil.power_law_invalid" => Key::DiagPowerLawInvalid,
        "soil.hoek_brown_invalid" => Key::DiagHoekBrownInvalid,
        "soil.anisotropic_invalid" => Key::DiagAnisotropicInvalid,
        "situation.nonlinear_gamma_c" => Key::DiagNonlinearGammaC,
        "model.tension_crack_rankine_undefined" => Key::DiagCrackRankineUndefined,
        "situation.seismic_code_invalid" => Key::DiagSeismicCodeInvalid,
        "situation.seismic_code_overrides" => Key::DiagSeismicCodeOverrides,
        "project.no_section" => Key::DiagProjectNoSection,
        "three_d.no_method" => Key::Diag3dNoMethod,
        "three_d.extent_invalid" => Key::Diag3dExtentInvalid,
        "three_d.surface_invalid" => Key::Diag3dSurfaceInvalid,
        "three_d.strength_unsupported" => Key::Diag3dStrengthUnsupported,
        "three_d.tension_crack_unsupported" => Key::Diag3dCrackUnsupported,
        "three_d.loads_unsupported" => Key::Diag3dLoadsUnsupported,
        "three_d.reinforcements_unsupported" => Key::Diag3dReinforcementsUnsupported,
        "three_d.drawdown_unsupported" => Key::Diag3dDrawdownUnsupported,
        "three_d.ponded_water_unsupported" => Key::Diag3dPondedWater,
        "three_d.newmark_ignored" => Key::Diag3dNewmarkIgnored,
        "three_d.end_friction_neglected" => Key::Diag3dEndFriction,
        "yield_design.soil_unsupported" => Key::DiagYieldSoil,
        "yield_design.tension_crack_unsupported" => Key::DiagYieldCrack,
        "yield_design.drawdown_unsupported" => Key::DiagYieldDrawdown,
        "yield_design.reinforcement_unsupported" => Key::DiagYieldReinforcement,
        "yield_design.associated_flow" => Key::DiagYieldAssociated,
        _ => return None,
    })
}

fn local_number(v: &str, lang: Lang) -> String {
    match lang {
        Lang::Fr => v.replace('.', ","),
        Lang::En => v.to_string(),
    }
}

fn message_method(message: &str, lang: Lang) -> Option<&'static str> {
    crack::message_method(message).map(|m| method_name(m, lang))
}

fn message_methods(message: &str, lang: Lang) -> Option<String> {
    let inner = message.strip_prefix('[')?.split(']').next()?;
    let names: Option<Vec<&str>> = inner
        .split(',')
        .map(|n| crack::message_method(n.trim()).map(|m| method_name(m, lang)))
        .collect();
    Some(names?.join(", "))
}

pub fn diagnostic_with_values(d: &Diagnostic, lang: Lang) -> Option<String> {
    let msg = d.message.as_str();
    let n = |marker: &str| number_after(msg, marker).map(|v| local_number(v, lang));
    match d.code.as_str() {
        "region.overhang" => {
            let x = msg.find("between")?;
            let rest = &msg[x..];
            let a = number_after(rest, "x = ")?;
            let after = &rest[rest.find(" and ")?..];
            let b = number_after(after, "x = ")?;
            Some(trf(
                lang,
                Key::DiagRegionOverhang,
                &[&local_number(a, lang), &local_number(b, lang)],
            ))
        }
        "analysis.janbu_correction" => {
            let kind = if msg.contains("CohesionOnly") {
                Key::JanbuCohesionOnly
            } else if msg.contains("FrictionOnly") {
                Key::JanbuFrictionOnly
            } else if msg.contains("CohesionFriction") {
                Key::JanbuCohesionFriction
            } else {
                return None;
            };
            Some(trf(
                lang,
                Key::DiagJanbuCorrection,
                &[
                    &n("f0 = ")?,
                    &n("d/L = ")?,
                    tr(lang, kind),
                    &n("f0·F = ")?,
                    &n("F0 = ")?,
                ],
            ))
        }
        "analysis.interslice_tension" => Some(trf(
            lang,
            Key::DiagInterSliceTension,
            &[message_method(msg, lang)?, &n(" on ")?, &n(" of ")?],
        )),
        "analysis.base_tension" => Some(trf(
            lang,
            Key::DiagBaseTension,
            &[message_method(msg, lang)?, &n(" on ")?, &n(" of ")?],
        )),
        "analysis.thrust_contested" => {
            let after_on = &msg[msg.find(" on ")?..];
            let total = number_after(after_on, " of ").map(|v| local_number(v, lang))?;
            Some(trf(
                lang,
                Key::DiagThrustContested,
                &[message_method(msg, lang)?, &n(" on ")?, &total],
            ))
        }
        "analysis.thrust_outside" => Some(trf(
            lang,
            Key::DiagThrustOutside,
            &[message_method(msg, lang)?, &n(" on ")?],
        )),
        "situation.drawdown_invalid" => {
            let k = if msg.contains("is undrained") {
                Key::DiagDrawdownUndrained
            } else if msg.contains("R envelope") {
                Key::DiagDrawdownEnvelope
            } else if msg.contains("listed twice") {
                Key::DiagDrawdownTwice
            } else {
                return None;
            };
            Some(tr(lang, k).to_string())
        }
        "search.moment_method_non_circular" => Some(trf(
            lang,
            Key::DiagMomentNonCircular,
            &[&message_methods(msg, lang)?],
        )),
        "analysis.tension_crack" => {
            let c = parse_crack_note(msg)?;
            let l = |v: &str| local_number(v, lang);
            Some(trf(
                lang,
                Key::DiagTensionCrack,
                &[
                    message_method(msg, lang)?,
                    &l(&c.x),
                    &l(&c.z_bottom),
                    &l(&c.z_top),
                    &l(&c.depth),
                    &l(&c.water),
                    &l(&c.thrust),
                ],
            ))
        }
        "analysis.drawdown_stages" => {
            let s = parse_stages(msg)?;
            let l = |v: &str| local_number(v, lang);
            let f3 = match &s.f3 {
                Some(f) => trf(lang, Key::DiagF3, &[&l(f)]),
                None => tr(lang, Key::DiagNoBaseReverted).to_string(),
            };
            Some(trf(
                lang,
                Key::DiagDrawdownStages,
                &[
                    message_method(msg, lang)?,
                    procedure_label(s.procedure?, lang),
                    &l(&s.f1),
                    &l(&s.f2),
                    &s.n_undrained,
                    &f3,
                    &s.n_drained,
                ],
            ))
        }
        "analysis.failed_surfaces" => Some(trf(
            lang,
            Key::DiagFailedSurfaces,
            &[message_method(msg, lang)?, &n(": ")?, &n(" of ")?],
        )),
        "analysis.no_admissible_surface" | "analysis.no_valid_surface" => Some(trf(
            lang,
            if d.code == "analysis.no_valid_surface" {
                Key::DiagNoValidSurface
            } else {
                Key::DiagNoAdmissibleSurface
            },
            &[message_method(msg, lang)?],
        )),
        "analysis.pore_grid_outside" => Some(trf(
            lang,
            Key::DiagPoreGridOutside,
            &[
                message_method(msg, lang)?,
                &n("the middle of ")?,
                &number_after(&msg[msg.find("middle of ")? + 10..], " of ")
                    .map(|v| local_number(v, lang))?,
            ],
        )),
        "analysis.pile_soil_pressure" => {
            let limit = if msg.contains("(SoilPressure)") {
                Key::PileLimitSoil
            } else if msg.contains("(Shear)") {
                Key::PileLimitShear
            } else if msg.contains("(Bending)") {
                Key::PileLimitBending
            } else {
                return None;
            };
            Some(trf(
                lang,
                Key::DiagPileSoilPressure,
                &[
                    message_method(msg, lang)?,
                    &n("pile ")?,
                    &n("at x = ")?,
                    &n("pressure over ")?,
                    &n("Q = ")?,
                    &n("(moment ")?,
                    &n("resistance ")?,
                    tr(lang, limit),
                    &n("mobilised ")?,
                ],
            ))
        }
        "analysis.seismic_coefficients" => Some(trf(
            lang,
            Key::DiagSeismicCoefficients,
            &[
                &n("S_T/r = ")?,
                &n("k_v = ±")?,
                &n("(a_g = ")?,
                &n(", S = ")?,
                &n(", S_T = ")?,
                &n(", r = ")?,
                &n("a_vg/a_g = ")?,
            ],
        )),
        "newmark.result" => Some(trf(
            lang,
            Key::DiagNewmarkResult,
            &[
                message_method(msg, lang)?,
                &n("k_y = ")?,
                &n("(a_y = ")?,
                &n("displacement ")?,
            ],
        )),
        "newmark.statically_unstable" => Some(trf(
            lang,
            Key::DiagNewmarkUnstable,
            &[message_method(msg, lang)?, &n("safety ")?],
        )),
        "newmark.no_yield" => Some(trf(
            lang,
            Key::DiagNewmarkNoYield,
            &[message_method(msg, lang)?],
        )),
        "newmark.method_failed" => Some(trf(
            lang,
            Key::DiagNewmarkFailed,
            &[message_method(msg, lang)?, &n("k_h = ")?],
        )),
        "newmark.empirical_outside_range" => {
            if msg.starts_with("k_y") {
                Some(trf(lang, Key::DiagNewmarkKyRange, &[&n("k_y = ")?]))
            } else {
                Some(trf(lang, Key::DiagNewmarkMRange, &[&n("M = ")?]))
            }
        }
        "pore_grid.duplicate_id" => Some(trf(lang, Key::DiagPoreGridDuplicate, &[&n("grid id ")?])),
        "pore_grid.invalid" => {
            let why = match msg.split_once(": ")?.1 {
                "fewer than 3 points" => Key::GridFewPoints,
                "a non-finite value" => Key::GridNonFinite,
                "two points at the same place" => Key::GridSamePlace,
                "all the points on one line" => Key::GridCollinear,
                _ => return None,
            };
            Some(trf(
                lang,
                Key::DiagPoreGridInvalid,
                &[&n("pressure grid ")?, tr(lang, why)],
            ))
        }
        "situation.unknown_pore_grid" => Some(trf(
            lang,
            Key::DiagUnknownPoreGrid,
            &[&n("unknown pore-pressure grid ")?],
        )),
        "reinforcement.pile_spacing_ratio" => {
            Some(trf(lang, Key::DiagPileSpacingRatio, &[&n("D1/D = ")?]))
        }
        "situation.newmark_invalid" => {
            let why = match msg.split_once("Newmark analysis: ")?.1 {
                "the surface must be a circle or a polyline" => Key::NewmarkSurfaceKind,
                "the surface is not usable" => Key::NewmarkSurfaceUnusable,
                w if w.starts_with("the ground motion") => Key::NewmarkMotionInvalid,
                _ => return None,
            };
            Some(trf(lang, Key::DiagNewmarkInvalid, &[tr(lang, why)]))
        }
        "phasing.unknown_situation" => Some(trf(
            lang,
            Key::DiagPhasingUnknownSituation,
            &[&n("unknown situation ")?],
        )),
        "stage.duplicate_id" => Some(trf(
            lang,
            Key::DiagStageDuplicateId,
            &[&n("duplicate stage id ")?],
        )),
        "stage.unknown_region" if msg.starts_with("phasing:") => Some(trf(
            lang,
            Key::DiagPhasingUnknownInactive,
            &[&n("unknown inactive region ")?],
        )),
        c if c.starts_with("stage.") => {
            let (id, name, rest) = stage_prefix(msg)?;
            let text = match c {
                "stage.unknown_region" => trf(
                    lang,
                    Key::DiagStageUnknownRegion,
                    &[number_after(rest, "unknown region ")?],
                ),
                "stage.region_present" | "stage.region_absent" => trf(
                    lang,
                    if c == "stage.region_present" {
                        Key::DiagStageRegionPresent
                    } else {
                        Key::DiagStageRegionAbsent
                    },
                    &[number_after(rest, "region ")?],
                ),
                "stage.unknown_soil" => trf(
                    lang,
                    Key::DiagStageUnknownSoil,
                    &[number_after(rest, "unknown soil ")?],
                ),
                "stage.unknown_reinforcement" => trf(
                    lang,
                    Key::DiagStageUnknownReinforcement,
                    &[number_after(rest, "unknown reinforcement ")?],
                ),
                "stage.geometry_invalid" | "stage.invalid" => {
                    let (code, message) = rest.split_once(": ")?;
                    let inner = Diagnostic {
                        level: d.level,
                        code: code.to_string(),
                        message: message.to_string(),
                        entities: d.entities.clone(),
                        situation: None,
                    };
                    plain_text(&inner, lang)
                }
                _ => return None,
            };
            Some(trf(lang, Key::DiagStagePrefix, &[id, name, &text]))
        }
        "probabilistic.unknown_situation" => Some(trf(
            lang,
            Key::DiagProbaUnknownSituation,
            &[&n("unknown situation ")?],
        )),
        "probabilistic.unknown_target"
        | "probabilistic.duplicate_target"
        | "probabilistic.distribution_invalid"
        | "probabilistic.point_out_of_domain"
        | "probabilistic.bounds_ignored" => {
            let k = match d.code.as_str() {
                "probabilistic.unknown_target" => Key::DiagProbaUnknownTarget,
                "probabilistic.duplicate_target" => Key::DiagProbaDuplicateTarget,
                "probabilistic.distribution_invalid" => Key::DiagProbaDistributionInvalid,
                "probabilistic.point_out_of_domain" => Key::DiagProbaPointOutOfDomain,
                _ => Key::DiagProbaBoundsIgnored,
            };
            Some(trf(lang, k, &[&n("random variable ")?]))
        }
        "probabilistic.correlation_invalid" => {
            let inner = msg.strip_prefix("correlation (")?;
            let (a, rest) = inner.split_once(", ")?;
            let (b, rest) = rest.split_once(", ")?;
            let r = number_after(rest, "ρ = ")?;
            let count = number_after(msg, "variables 1 to ")?;
            a.parse::<u32>().ok()?;
            b.parse::<u32>().ok()?;
            Some(trf(
                lang,
                Key::DiagProbaCorrelationInvalid,
                &[a, b, &local_number(r, lang), count],
            ))
        }
        "probabilistic.research_cost" => Some(trf(
            lang,
            Key::DiagProbaResearchCost,
            &[&n("search per sample: ")?],
        )),
        "probabilistic.too_many_variables" => Some(trf(
            lang,
            Key::DiagProbaTooManyVariables,
            &[
                &n("point estimates with ")?,
                &format!("2^{}", n("(2^")?),
                &n("at most ")?,
            ],
        )),
        "probabilistic.no_critical_surface" => Some(trf(
            lang,
            Key::DiagProbaNoCriticalSurface,
            &[message_method(msg, lang)?],
        )),
        "probabilistic.failed_samples" | "probabilistic.point_failed" => {
            let (a, b) = if d.code == "probabilistic.failed_samples" {
                (n(": ")?, n(" of ")?)
            } else {
                (n(" fails at ")?, n(" of ")?)
            };
            let k = if d.code == "probabilistic.failed_samples" {
                Key::DiagProbaFailedSamples
            } else {
                Key::DiagProbaPointFailed
            };
            Some(trf(lang, k, &[message_method(msg, lang)?, &a, &b]))
        }
        "probabilistic.domain_rejections" | "probabilistic.bounds_rejections" => {
            let count = msg.split(' ').next()?;
            count.parse::<u64>().ok()?;
            let k = if d.code == "probabilistic.domain_rejections" {
                Key::DiagProbaDomainRejections
            } else {
                Key::DiagProbaBoundsRejections
            };
            Some(trf(lang, k, &[count]))
        }
        "analysis.nonlinear_strength" => Some(trf(
            lang,
            Key::DiagNonlinearStrength,
            &[
                message_method(msg, lang)?,
                &n("envelope on ")?,
                &n(" of ")?,
                &n("converged in ")?,
            ],
        )),
        "analysis.strength_cutoff" => {
            let after = &msg[msg.find(" and ")?..];
            Some(trf(
                lang,
                Key::DiagStrengthCutoff,
                &[
                    message_method(msg, lang)?,
                    &n(": ")?,
                    &number_after(after, " and ").map(|v| local_number(v, lang))?,
                ],
            ))
        }
        "analysis.perturbation" => Some(trf(
            lang,
            Key::DiagPerturbation,
            &[&n("lambda = ")?, &n("mu = ")?],
        )),
        "project.duplicate_section_id" => Some(trf(
            lang,
            Key::DiagProjectDuplicateSection,
            &[&n("the id ")?],
        )),
        "project.duplicate_soil_id" => {
            Some(trf(lang, Key::DiagProjectDuplicateSoil, &[&n("the id ")?]))
        }
        "project.soil_unused" => Some(trf(
            lang,
            Key::DiagProjectSoilUnused,
            &[&n("shared soil ")?],
        )),
        "project.soil_inconsistent" => {
            let (label, rest) = msg.split_once(" defines soil ")?;
            let soil = rest.split(' ').next()?;
            soil.parse::<u32>().ok()?;
            Some(trf(
                lang,
                Key::DiagProjectSoilInconsistent,
                &[&section_label(label, lang)?, soil],
            ))
        }
        "project.section_invalid" => {
            let (label, rest) = msg.split_once(": ")?;
            let (code, message) = rest.split_once(": ")?;
            let inner = Diagnostic {
                level: d.level,
                code: code.to_string(),
                message: message.to_string(),
                entities: d.entities.clone(),
                situation: None,
            };
            Some(trf(
                lang,
                Key::DiagProjectSectionInvalid,
                &[&section_label(label, lang)?, &plain_text(&inner, lang)],
            ))
        }
        "project.situation_name_mismatch" => {
            let rest = msg.strip_prefix("situation ")?;
            let (id, rest) = rest.split_once(" is « ")?;
            id.parse::<u32>().ok()?;
            let (a, rest) = rest.split_once(" » in ")?;
            let (l1, rest) = rest.split_once(" and « ")?;
            let (b, l2) = rest.split_once(" » in ")?;
            Some(trf(
                lang,
                Key::DiagProjectSituationNames,
                &[
                    id,
                    a,
                    &section_label(l1, lang)?,
                    b,
                    &section_label(l2, lang)?,
                ],
            ))
        }
        "three_d.method_unsupported" => Some(trf(
            lang,
            Key::Diag3dMethodUnsupported,
            &[message_method(msg.split(' ').next()?, lang)?],
        )),
        "three_d.columns_too_few" => {
            let (nx, rest) = msg.split_once(" × ")?;
            nx.parse::<u32>().ok()?;
            let ny = rest.split(' ').next()?;
            ny.parse::<u32>().ok()?;
            Some(trf(lang, Key::Diag3dColumnsTooFew, &[nx, ny]))
        }
        "yield_design.invalid" => {
            let Some(rest) = msg.strip_prefix("mechanism ") else {
                return Some(tr(lang, Key::DiagYieldNoMechanism).to_string());
            };
            let (k, detail) = rest.split_once(": ")?;
            k.parse::<u32>().ok()?;
            match detail.split_once(" interface angles for ") {
                Some((a, b)) => Some(trf(
                    lang,
                    Key::DiagYieldAngles,
                    &[k, a, b.split(' ').next()?],
                )),
                None => Some(trf(lang, Key::DiagYieldMechInvalid, &[k])),
            }
        }
        "yield_design.start_failed"
        | "yield_design.no_valid_mechanism"
        | "yield_design.no_factor" => {
            let k = number_after(msg, "mechanism ")?;
            let key = match d.code.as_str() {
                "yield_design.start_failed" => Key::DiagYieldStartFailed,
                "yield_design.no_valid_mechanism" => Key::DiagYieldNoValid,
                _ => Key::DiagYieldNoFactor,
            };
            Some(trf(lang, key, &[k]))
        }
        "yield_design.failed_mechanisms" => Some(trf(
            lang,
            Key::DiagYieldFailed,
            &[number_after(msg, "mechanism ")?, &n(": ")?, &n(" of ")?],
        )),
        "three_d.low_m_alpha" => Some(trf(
            lang,
            Key::Diag3dLowMAlpha,
            &[message_method(msg, lang)?, &n(": ")?, &n(" of ")?],
        )),
        _ => None,
    }
}

fn section_label(label: &str, lang: Lang) -> Option<String> {
    let rest = label.strip_prefix("section ")?;
    let id: String = rest.chars().take_while(char::is_ascii_digit).collect();
    id.parse::<u32>().ok()?;
    Some(format!(
        "{}{}",
        trf(lang, Key::SectionWord, &[&id]),
        &rest[id.len()..]
    ))
}

fn stage_prefix(msg: &str) -> Option<(&str, &str, &str)> {
    let inner = msg.strip_prefix("stage ")?;
    let (id, rest) = inner.split_once(" (")?;
    id.parse::<u32>().ok()?;
    let (name, rest) = rest.split_once("): ")?;
    Some((id, name, rest))
}

fn plain_text(d: &Diagnostic, lang: Lang) -> String {
    match diagnostic_key(&d.code) {
        Some(k) => tr(lang, k).to_string(),
        None => diagnostic_with_values(d, lang).unwrap_or_else(|| d.message.clone()),
    }
}

pub fn diagnostic_text(d: &Diagnostic, lang: Lang) -> String {
    let text = plain_text(d, lang);
    let names: Vec<String> = d
        .entities
        .iter()
        .map(|(k, id)| entity_name(Target::from_kernel(*k, *id), lang))
        .collect();
    let mut out = String::new();
    if let Some(s) = d.situation {
        out.push_str(&entity_name(Target::Situation(s), lang));
        out.push_str(" — ");
    }
    if !names.is_empty() {
        out.push_str(&trf(lang, Key::DiagOn, &[&names.join(", "), &text]));
    } else {
        out.push_str(&text);
    }
    out
}
