use crate::geom::{self, P2};
use crate::model::*;
use crate::results::{Diagnostic, EntityKind, Level};
use crate::section::Section;

fn diag(level: Level, code: &str, message: String, entities: Vec<(EntityKind, u32)>) -> Diagnostic {
    Diagnostic {
        level,
        code: code.into(),
        message,
        entities,
        situation: None,
    }
}

fn duplicates(ids: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut v: Vec<u32> = ids.collect();
    v.sort_unstable();
    let mut d: Vec<u32> = v
        .windows(2)
        .filter(|w| w[0] == w[1])
        .map(|w| w[0])
        .collect();
    d.dedup();
    d
}

pub fn model(m: &Model) -> Vec<Diagnostic> {
    let mut out = entities(m);
    out.extend(calculation(&m.calculation));
    if let Some(ph) = &m.phasing {
        let base: Vec<(String, Vec<(EntityKind, u32)>)> = out
            .iter()
            .map(|d| (d.code.clone(), d.entities.clone()))
            .collect();
        out.extend(phasing(m, ph).into_iter().filter(|d| {
            let inner = d.message.split(": ").nth(1).unwrap_or("");
            !(d.code.starts_with("stage.") && d.code.ends_with("invalid"))
                || !base.iter().any(|(c, e)| c == inner && *e == d.entities)
        }));
    }
    if let Some(p) = &m.probabilistic {
        out.extend(probabilistic(m, p));
    }
    out
}

pub fn phasing(m: &Model, p: &crate::phasing::Phasing) -> Vec<Diagnostic> {
    crate::phasing::check(m, p)
}

pub fn probabilistic(m: &Model, p: &crate::probabilistic::Probabilistic) -> Vec<Diagnostic> {
    use crate::probabilistic::{self as pr, Distribution, ProbabilisticMethod, RandomTarget};
    use EntityKind as K;
    use Level::*;
    let mut out = Vec::new();
    let mut push = |level, code: &str, msg: String, ent: Vec<(K, u32)>| {
        let mut d = diag(level, code, msg, ent);
        d.situation = Some(p.situation);
        out.push(d);
    };
    let sit = m.situation(p.situation);
    if sit.is_none() {
        push(
            Error,
            "probabilistic.unknown_situation",
            format!("probabilistic analysis: unknown situation {}", p.situation),
            vec![(K::Situation, p.situation)],
        );
    }
    if p.variables.is_empty() {
        push(
            Error,
            "probabilistic.no_variable",
            "probabilistic analysis without random variable".into(),
            vec![],
        );
    }

    let mut keys: Vec<(u8, u32)> = Vec::new();
    let mut dist_ok = true;
    for (k, v) in p.variables.iter().enumerate() {
        let who = format!("random variable {}", k + 1);
        let soil_ent = |id: u32| vec![(K::Soil, id)];
        let (ok, ent, key) = match v.target {
            RandomTarget::Cohesion { soil } => (
                matches!(
                    m.soil(soil).map(|s| &s.strength),
                    Some(Strength::MohrCoulomb { .. })
                ),
                soil_ent(soil),
                (0, soil),
            ),
            RandomTarget::FrictionAngle { soil } | RandomTarget::TanFriction { soil } => (
                matches!(
                    m.soil(soil).map(|s| &s.strength),
                    Some(Strength::MohrCoulomb { .. })
                ),
                soil_ent(soil),
                (1, soil),
            ),
            RandomTarget::UnitWeight { soil } => {
                (m.soil(soil).is_some(), soil_ent(soil), (2, soil))
            }
            RandomTarget::SaturatedUnitWeight { soil } => {
                (m.soil(soil).is_some(), soil_ent(soil), (3, soil))
            }
            RandomTarget::UndrainedStrength { soil } => (
                matches!(
                    m.soil(soil).map(|s| &s.strength),
                    Some(Strength::Undrained { .. })
                ),
                soil_ent(soil),
                (4, soil),
            ),
            RandomTarget::PoreRatio { soil } => (
                sit.is_some_and(|s| {
                    s.water
                        .soils
                        .iter()
                        .any(|o| o.soil == soil && matches!(o.condition, PoreCondition::Ru { .. }))
                }),
                soil_ent(soil),
                (5, soil),
            ),
            RandomTarget::WaterLevel { line } => (
                m.water_line(line).is_some(),
                vec![(K::WaterLine, line)],
                (6, line),
            ),
            RandomTarget::LoadFactor { load } => (
                load >= 1 && sit.is_some_and(|s| load as usize <= s.loads.len()),
                vec![(K::Situation, p.situation)],
                (7, load),
            ),
        };
        if !ok {
            push(
                Error,
                "probabilistic.unknown_target",
                format!("{who}: target {:?} unknown or not applicable", v.target),
                ent.clone(),
            );
        }
        if keys.contains(&key) {
            push(
                Error,
                "probabilistic.duplicate_target",
                format!(
                    "{who}: target {:?} already set by another variable",
                    v.target
                ),
                ent.clone(),
            );
        }
        keys.push(key);

        let bounds_ok = match (v.min, v.max) {
            (Some(a), Some(b)) => a.is_finite() && b.is_finite() && a < b,
            (Some(a), None) => a.is_finite(),
            (None, Some(b)) => b.is_finite(),
            (None, None) => true,
        };
        let valid = v.mean.is_finite()
            && v.std_dev.is_finite()
            && v.std_dev >= 0.0
            && (v.distribution == Distribution::Normal || v.mean > 0.0)
            && bounds_ok
            && v.in_bounds(v.mean)
            && v.target.in_domain(v.mean);
        if !valid {
            dist_ok = false;
            push(
                Error,
                "probabilistic.distribution_invalid",
                format!(
                    "{who}: the mean and σ must be finite, σ ≥ 0, a lognormal mean > 0, min < max, and the mean inside the bounds and the physical domain of the target"
                ),
                ent.clone(),
            );
        }
        if matches!(
            p.method,
            ProbabilisticMethod::Fosm | ProbabilisticMethod::PointEstimate
        ) {
            if !(v.target.in_domain(v.mean - v.std_dev) && v.target.in_domain(v.mean + v.std_dev)) {
                push(
                    Error,
                    "probabilistic.point_out_of_domain",
                    format!("{who}: μ ± σ outside the physical domain of the target"),
                    ent.clone(),
                );
            }
            if v.min.is_some() || v.max.is_some() {
                push(
                    Info,
                    "probabilistic.bounds_ignored",
                    format!("{who}: FOSM and point estimates ignore the truncation bounds"),
                    ent,
                );
            }
        }
    }

    let n = p.variables.len();
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    let mut corr_ok = true;
    for c in &p.correlations {
        let (a, b) = (c.first.min(c.second), c.first.max(c.second));
        let bad = a == 0
            || b as usize > n
            || a == b
            || pairs.contains(&(a, b))
            || !(c.rho.is_finite() && c.rho.abs() < 1.0);
        if bad {
            corr_ok = false;
            push(
                Error,
                "probabilistic.correlation_invalid",
                format!(
                    "correlation ({}, {}, ρ = {}): variables 1 to {n}, two distinct, each pair once, |ρ| < 1",
                    c.first, c.second, c.rho
                ),
                vec![],
            );
        }
        pairs.push((a, b));
    }
    if corr_ok && dist_ok && n > 0 && pr::cholesky(&pr::normal_correlation_matrix(p), n).is_none() {
        push(
            Error,
            "probabilistic.correlation_not_positive_definite",
            "the correlation matrix (of the equivalent standard normals) is not positive definite"
                .into(),
            vec![],
        );
    }
    match p.method {
        ProbabilisticMethod::MonteCarlo {
            samples, research, ..
        } => {
            if samples < 2 || p.bins == 0 {
                push(
                    Error,
                    "probabilistic.samples_too_few",
                    "Monte-Carlo needs at least 2 samples and 1 histogram bin".into(),
                    vec![],
                );
            }
            if research {
                push(
                    Warning,
                    "probabilistic.research_cost",
                    format!(
                        "Monte-Carlo with a search per sample: {samples} complete searches (slow); the probability is that of the minimum per sample"
                    ),
                    vec![],
                );
            }
        }
        ProbabilisticMethod::PointEstimate if n > pr::MAX_PEM_VARIABLES => push(
            Error,
            "probabilistic.too_many_variables",
            format!(
                "point estimates with {n} variables (2^{n} points): at most {}",
                pr::MAX_PEM_VARIABLES
            ),
            vec![],
        ),
        _ => {}
    }
    if let Some(s) = sit {
        let f = &s.factors;
        let all_one = [
            f.gamma_c,
            f.gamma_phi,
            f.gamma_cu,
            f.gamma_gamma,
            f.gamma_g,
            f.gamma_q,
            f.gamma_r,
            f.gamma_reinforcement,
        ]
        .iter()
        .all(|g| *g == 1.0);
        if !all_one {
            push(
                Warning,
                "probabilistic.partial_factors",
                format!(
                    "situation {}: partial factors other than 1: the probability is that of F < 1 computed with design values",
                    s.id
                ),
                vec![(K::Situation, s.id)],
            );
        }
    }
    out
}

pub fn entities(m: &Model) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    use EntityKind as K;
    use Level::*;

    for (kind, code, ids) in [
        (
            K::Point,
            "point.duplicate_id",
            duplicates(m.points.iter().map(|p| p.id)),
        ),
        (
            K::Soil,
            "soil.duplicate_id",
            duplicates(m.soils.iter().map(|p| p.id)),
        ),
        (
            K::Region,
            "region.duplicate_id",
            duplicates(m.regions.iter().map(|p| p.id)),
        ),
        (
            K::WaterLine,
            "water.duplicate_id",
            duplicates(m.water_lines.iter().map(|p| p.id)),
        ),
        (
            K::Situation,
            "situation.duplicate_id",
            duplicates(m.situations.iter().map(|p| p.id)),
        ),
        (
            K::Reinforcement,
            "reinforcement.duplicate_id",
            duplicates(m.reinforcements.iter().map(|p| p.id())),
        ),
    ] {
        for id in ids {
            out.push(diag(
                Error,
                code,
                format!("duplicate id {id}"),
                vec![(kind, id)],
            ));
        }
    }

    for p in &m.points {
        if !p.x.is_finite() || !p.z.is_finite() {
            out.push(diag(
                Error,
                "point.non_finite",
                format!("point {} has a non-finite coordinate", p.id),
                vec![(K::Point, p.id)],
            ));
        }
    }

    for s in &m.soils {
        let e = vec![(K::Soil, s.id)];
        let gs = s.gamma_sat_or_gamma();
        if !(s.gamma.is_finite() && s.gamma > 0.0 && gs.is_finite() && gs > 0.0) {
            out.push(diag(
                Error,
                "soil.gamma_non_positive",
                format!("soil {}: unit weights must be positive", s.id),
                e.clone(),
            ));
        } else if gs < s.gamma {
            out.push(diag(
                Warning,
                "soil.gamma_sat_below_gamma",
                format!("soil {}: saturated unit weight below the unit weight", s.id),
                e.clone(),
            ));
        }
        match s.strength {
            Strength::MohrCoulomb { c, phi } => {
                if !(0.0..std::f64::consts::FRAC_PI_2).contains(&phi) {
                    out.push(diag(
                        Error,
                        "soil.phi_out_of_range",
                        format!("soil {}: friction angle out of [0°, 90°)", s.id),
                        e.clone(),
                    ));
                } else if phi > 50f64.to_radians() {
                    out.push(diag(
                        Warning,
                        "soil.phi_high",
                        format!("soil {}: friction angle above 50°", s.id),
                        e.clone(),
                    ));
                }
                if !(c.is_finite() && c >= 0.0) {
                    out.push(diag(
                        Error,
                        "soil.c_negative",
                        format!("soil {}: cohesion must be ≥ 0", s.id),
                        e.clone(),
                    ));
                }
            }
            Strength::Undrained {
                cu,
                gradient,
                z_ref,
            } => {
                if !(cu.is_finite() && cu >= 0.0 && gradient.is_finite() && z_ref.is_finite()) {
                    out.push(diag(
                        Error,
                        "soil.c_negative",
                        format!("soil {}: undrained strength must be ≥ 0", s.id),
                        e.clone(),
                    ));
                }
                if gradient < 0.0 {
                    out.push(diag(
                        Warning,
                        "soil.cu_gradient_negative",
                        format!("soil {}: undrained strength decreasing with depth", s.id),
                        e.clone(),
                    ));
                }
            }
            Strength::PowerLaw { a, b, t, pa } => {
                let ok = a.is_finite()
                    && a > 0.0
                    && b.is_finite()
                    && b > 0.0
                    && b <= 1.0
                    && t.is_finite()
                    && t >= 0.0
                    && pa.is_finite()
                    && pa > 0.0;
                if !ok {
                    out.push(diag(
                        Error,
                        "soil.power_law_invalid",
                        format!(
                            "soil {}: power law needs a > 0, 0 < b ≤ 1, t ≥ 0 and p_a > 0 (finite)",
                            s.id
                        ),
                        e.clone(),
                    ));
                }
            }
            Strength::HoekBrown {
                sigma_ci,
                gsi,
                mi,
                d,
            } => {
                let ok = sigma_ci.is_finite()
                    && sigma_ci > 0.0
                    && (0.0..=100.0).contains(&gsi)
                    && mi.is_finite()
                    && mi > 0.0
                    && (0.0..=1.0).contains(&d);
                if !ok {
                    out.push(diag(
                        Error,
                        "soil.hoek_brown_invalid",
                        format!(
                            "soil {}: Hoek-Brown needs σ_ci > 0, GSI in [0, 100], m_i > 0 and D in [0, 1]",
                            s.id
                        ),
                        e.clone(),
                    ));
                }
            }
            Strength::Anisotropic { .. } | Strength::AnisotropicTable { .. } => {
                let half = std::f64::consts::FRAC_PI_2;
                let undrained = crate::strength::anisotropic_undrained(&s.strength);
                let pairs: Vec<(f64, f64)> = match &s.strength {
                    Strength::Anisotropic {
                        c_h,
                        c_v,
                        phi_h,
                        phi_v,
                        ..
                    } => vec![(*c_h, *phi_h), (*c_v, *phi_v)],
                    Strength::AnisotropicTable { points, .. } => {
                        points.iter().map(|p| (p.1, p.2)).collect()
                    }
                    _ => Vec::new(),
                };
                let mut ok = !pairs.is_empty()
                    && pairs.iter().all(|(c, phi)| {
                        c.is_finite()
                            && *c >= 0.0
                            && (0.0..half).contains(phi)
                            && (!undrained || *phi == 0.0)
                    });
                if let Strength::AnisotropicTable { points, .. } = &s.strength {
                    ok = ok
                        && points
                            .iter()
                            .all(|p| p.0.is_finite() && (-half..=half).contains(&p.0))
                        && points.windows(2).all(|w| w[1].0 > w[0].0);
                }
                if !ok {
                    out.push(diag(
                        Error,
                        "soil.anisotropic_invalid",
                        format!(
                            "soil {}: anisotropic strength needs c ≥ 0, φ in [0°, 90°) (0 when undrained) and, for a table, at least one point with α strictly increasing in [−90°, 90°]",
                            s.id
                        ),
                        e.clone(),
                    ));
                }
            }
        }
        if !m.regions.iter().any(|r| r.soil == s.id) {
            out.push(diag(
                Info,
                "soil.unused",
                format!("soil {} is used by no region", s.id),
                e,
            ));
        }
    }

    if m.regions.is_empty() {
        out.push(diag(
            Error,
            "model.no_region",
            "the model has no region".into(),
            vec![],
        ));
    }
    let mut good: Vec<(u32, Vec<P2>)> = Vec::new();
    for r in &m.regions {
        let e = vec![(K::Region, r.id)];
        let mut ok = true;
        for pid in &r.points {
            if m.point(*pid).is_none() {
                let mut ee = e.clone();
                ee.push((K::Point, *pid));
                out.push(diag(
                    Error,
                    "region.unknown_point",
                    format!("region {}: unknown point {pid}", r.id),
                    ee,
                ));
                ok = false;
            }
        }
        if m.soil(r.soil).is_none() {
            out.push(diag(
                Error,
                "soil.unknown",
                format!("region {}: unknown soil {}", r.id, r.soil),
                vec![(K::Region, r.id), (K::Soil, r.soil)],
            ));
        }
        if !ok {
            continue;
        }
        let ring = m.region_polygon(r).unwrap_or_default();
        if ring.iter().any(|p| !p.0.is_finite() || !p.1.is_finite()) {
            continue;
        }
        let mut sorted = r.points.clone();
        sorted.sort_unstable();
        let repeated = sorted.windows(2).any(|w| w[0] == w[1]);
        let scale = ring
            .iter()
            .fold(0.0f64, |a, p| a.max(p.0.abs()).max(p.1.abs()))
            .max(1.0);
        if ring.len() < 3 || repeated || geom::signed_area(&ring).abs() <= 1e-12 * scale * scale {
            out.push(diag(
                Error,
                "region.degenerate",
                format!(
                    "region {}: fewer than 3 vertices, a repeated vertex or no area",
                    r.id
                ),
                e,
            ));
            continue;
        }
        if self_intersecting(&ring) {
            out.push(diag(
                Error,
                "region.self_intersecting",
                format!("region {}: its boundary crosses itself", r.id),
                e,
            ));
            continue;
        }
        good.push((r.id, ring));
    }
    for i in 0..good.len() {
        for j in i + 1..good.len() {
            if overlap(&good[i].1, &good[j].1) {
                out.push(diag(
                    Error,
                    "region.overlap",
                    format!("regions {} and {} overlap", good[i].0, good[j].0),
                    vec![(K::Region, good[i].0), (K::Region, good[j].0)],
                ));
            }
        }
    }
    if !good.is_empty() && !out.iter().any(|d| d.level == Error) {
        let s = Section::new(m);
        if !s.gaps.is_empty() {
            out.push(diag(
                Error,
                "model.ground_gap",
                format!(
                    "no soil between x = {:.3} and x = {:.3} m: the regions must cover one continuous range",
                    s.gaps[0].0, s.gaps[0].1
                ),
                vec![],
            ));
        } else {
            for (ids, xa, xb) in openings(&s) {
                let list: Vec<String> = ids.iter().map(u32::to_string).collect();
                out.push(diag(
                    Error,
                    "region.overhang",
                    format!(
                        "region {} overhangs a void open to the outside between x = {xa:.3} and x = {xb:.3} m: the ground must be the upper boundary z(x) of the section (overhangs are not supported)",
                        list.join(", ")
                    ),
                    ids.iter().map(|id| (K::Region, *id)).collect(),
                ));
            }
        }
    }

    for w in &m.water_lines {
        let e = vec![(K::WaterLine, w.id)];
        if w.points.is_empty() {
            out.push(diag(
                Error,
                "water.empty",
                format!("water line {} has no vertex", w.id),
                e,
            ));
            continue;
        }
        let finite = w.points.iter().all(|p| p.0.is_finite() && p.1.is_finite());
        if !finite || w.points.windows(2).any(|p| p[1].0 <= p[0].0) {
            out.push(diag(
                Error,
                "water.not_increasing",
                format!(
                    "water line {}: x must be finite and strictly increasing",
                    w.id
                ),
                e,
            ));
        }
    }

    for id in duplicates(m.pore_grids.iter().map(|g| g.id)) {
        out.push(diag(
            Error,
            "pore_grid.duplicate_id",
            format!("duplicate pore-pressure grid id {id}"),
            vec![],
        ));
    }
    for g in &m.pore_grids {
        if let Some(why) = pore_grid_problem(g) {
            out.push(diag(
                Error,
                "pore_grid.invalid",
                format!("pore-pressure grid {}: {why}", g.id),
                vec![],
            ));
        }
    }

    for r in &m.reinforcements {
        out.extend(reinforcement(r));
    }

    if let Some(tc) = &m.tension_crack {
        let depth_ok = tc.depth.is_none_or(|d| d.is_finite() && d >= 0.0);
        if !depth_ok || !(tc.fill.is_finite() && (0.0..=1.0).contains(&tc.fill)) {
            out.push(diag(
                Error,
                "model.tension_crack_invalid",
                "tension crack: the depth must be finite and ≥ 0, the fill in [0, 1]".into(),
                vec![],
            ));
        }
    }

    if let Some(tc) = &m.tension_crack {
        if tc.depth.is_none() {
            for s in m.soils.iter().filter(|s| {
                !matches!(
                    s.strength,
                    Strength::MohrCoulomb { .. } | Strength::Undrained { .. }
                )
            }) {
                out.push(diag(
                    Warning,
                    "model.tension_crack_rankine_undefined",
                    format!(
                        "soil {}: no Rankine crack depth is defined for a nonlinear or anisotropic strength: the automatic crack depth is 0 where it governs (give the depth)",
                        s.id
                    ),
                    vec![(K::Soil, s.id)],
                ));
            }
        }
    }

    if m.situations.is_empty() {
        out.push(diag(
            Error,
            "situation.none",
            "the model has no situation".into(),
            vec![],
        ));
    }
    for s in &m.situations {
        let mut d = situation(m, s);
        out.append(&mut d);
    }
    out
}

fn situation(m: &Model, s: &Situation) -> Vec<Diagnostic> {
    use EntityKind as K;
    use Level::*;
    let mut out = Vec::new();
    let e = vec![(K::Situation, s.id)];
    let mut push = |level, code: &str, msg: String, ent: Vec<(K, u32)>| {
        let mut d = diag(level, code, msg, ent);
        d.situation = Some(s.id);
        out.push(d);
    };
    if let Some(l) = s.water.phreatic {
        if m.water_line(l).is_none() {
            push(
                Error,
                "situation.unknown_water_line",
                format!("situation {}: unknown phreatic line {l}", s.id),
                vec![(K::Situation, s.id), (K::WaterLine, l)],
            );
        }
    }
    for o in &s.water.soils {
        if m.soil(o.soil).is_none() {
            push(
                Error,
                "situation.unknown_soil",
                format!(
                    "situation {}: pore condition on unknown soil {}",
                    s.id, o.soil
                ),
                vec![(K::Situation, s.id), (K::Soil, o.soil)],
            );
        }
        match o.condition {
            PoreCondition::Grid { grid } if m.pore_grid(grid).is_none() => push(
                Error,
                "situation.unknown_pore_grid",
                format!("situation {}: unknown pore-pressure grid {grid}", s.id),
                vec![(K::Situation, s.id), (K::Soil, o.soil)],
            ),
            PoreCondition::Line { line } if m.water_line(line).is_none() => push(
                Error,
                "situation.unknown_water_line",
                format!("situation {}: unknown water line {line}", s.id),
                vec![(K::Situation, s.id), (K::WaterLine, line)],
            ),
            PoreCondition::Ru { ru } if !(ru.is_finite() && (0.0..1.0).contains(&ru)) => push(
                Error,
                "situation.ru_out_of_range",
                format!("situation {}: r_u must be in [0, 1)", s.id),
                vec![(K::Situation, s.id), (K::Soil, o.soil)],
            ),
            _ => {}
        }
    }
    for (k, l) in s.loads.iter().enumerate() {
        let bad = match *l {
            Load::Strip { x1, x2, q1, q2, .. } => {
                !(x1.is_finite() && x2.is_finite() && q1.is_finite() && q2.is_finite()) || x2 <= x1
            }
            Load::Line { x, fx, fz, .. } => !(x.is_finite() && fx.is_finite() && fz.is_finite()),
        };
        if bad {
            push(
                Error,
                "situation.load_invalid",
                format!(
                    "situation {}: load {} is invalid (x2 ≤ x1 or a non-finite value)",
                    s.id,
                    k + 1
                ),
                e.clone(),
            );
        }
    }
    if let Some(g) = s.water.grid {
        if m.pore_grid(g).is_none() {
            push(
                Error,
                "situation.unknown_pore_grid",
                format!("situation {}: unknown pore-pressure grid {g}", s.id),
                e.clone(),
            );
        }
    }
    if let Some(c) = s.seismic_code.as_deref() {
        let fin = [c.ag, c.s, c.st, c.r, c.vertical_ratio]
            .iter()
            .all(|v| v.is_finite());
        if !fin || c.ag < 0.0 || c.s <= 0.0 || c.st <= 0.0 || c.r <= 0.0 || c.vertical_ratio < 0.0 {
            push(
                Error,
                "situation.seismic_code_invalid",
                format!(
                    "situation {}: EN 1998-5 data: a_g ≥ 0, S, S_T, r > 0 and a_vg/a_g ≥ 0 required",
                    s.id
                ),
                e.clone(),
            );
        }
        if s.seismic.is_some() {
            push(
                Warning,
                "situation.seismic_code_overrides",
                format!(
                    "situation {}: seismic coefficients given with EN 1998-5 data: the coefficients computed from the data are used",
                    s.id
                ),
                e.clone(),
            );
        }
    }
    if let Some(nm) = &s.newmark {
        if let Some(why) = newmark_problem(nm) {
            push(
                Error,
                "situation.newmark_invalid",
                format!("situation {}: Newmark analysis: {why}", s.id),
                e.clone(),
            );
        }
    }
    if let Some(q) = crate::seismic::effective(s) {
        let ok = |v: f64| v.is_finite() && (0.0..1.0).contains(&v);
        if !ok(q.0) || !ok(q.1) {
            push(
                Error,
                "situation.seismic_out_of_range",
                format!("situation {}: k_h and k_v must be in [0, 1)", s.id),
                e.clone(),
            );
        }
    }
    let f = &s.factors;
    let all = [
        f.gamma_c,
        f.gamma_phi,
        f.gamma_cu,
        f.gamma_gamma,
        f.gamma_g,
        f.gamma_q,
        f.gamma_r,
        f.required,
        f.gamma_reinforcement,
    ];
    if all.iter().any(|v| !(v.is_finite() && *v > 0.0)) {
        push(
            Error,
            "situation.factor_non_positive",
            format!("situation {}: every partial factor must be positive", s.id),
            e.clone(),
        );
    }
    let envelopes = m.soils.iter().any(|x| {
        matches!(
            x.strength,
            Strength::PowerLaw { .. } | Strength::HoekBrown { .. }
        )
    });
    if envelopes && f.gamma_c != f.gamma_phi {
        push(
            Warning,
            "situation.nonlinear_gamma_c",
            format!(
                "situation {}: γ_c′ ≠ γ_φ′; the nonlinear envelopes divide the shear strength by γ_φ′ only (γ_c′ is not used for them)",
                s.id
            ),
            e.clone(),
        );
    }
    if let Some(d) = &s.water.drawdown {
        if m.water_line(d.before).is_none() {
            push(
                Error,
                "situation.unknown_water_line",
                format!(
                    "situation {}: unknown water line {} before the drawdown",
                    s.id, d.before
                ),
                vec![(K::Situation, s.id), (K::WaterLine, d.before)],
            );
        }
        for ds in &d.soils {
            match m.soil(ds.soil) {
                None => push(
                    Error,
                    "situation.unknown_soil",
                    format!(
                        "situation {}: drawdown strength of unknown soil {}",
                        s.id, ds.soil
                    ),
                    vec![(K::Situation, s.id), (K::Soil, ds.soil)],
                ),
                Some(soil) if !matches!(soil.strength, Strength::MohrCoulomb { .. }) => push(
                    Error,
                    "situation.drawdown_invalid",
                    format!(
                        "situation {}: soil {} is undrained (c_u): its drawdown strength needs an effective (c′, φ′) envelope",
                        s.id, ds.soil
                    ),
                    vec![(K::Situation, s.id), (K::Soil, ds.soil)],
                ),
                Some(_) => {}
            }
            if !(ds.c_r.is_finite()
                && ds.c_r >= 0.0
                && ds.phi_r.is_finite()
                && ds.phi_r >= 0.0
                && ds.phi_r < std::f64::consts::FRAC_PI_2)
            {
                push(
                    Error,
                    "situation.drawdown_invalid",
                    format!(
                        "situation {}: R envelope of soil {}: c_R ≥ 0 and φ_R in [0, 90°) required",
                        s.id, ds.soil
                    ),
                    vec![(K::Situation, s.id), (K::Soil, ds.soil)],
                );
            }
        }
        let mut ids: Vec<u32> = d.soils.iter().map(|x| x.soil).collect();
        ids.sort_unstable();
        if ids.windows(2).any(|w| w[0] == w[1]) {
            push(
                Error,
                "situation.drawdown_invalid",
                format!("situation {}: a soil is listed twice in the drawdown", s.id),
                e.clone(),
            );
        }
        if d.soils.is_empty() {
            push(
                Warning,
                "situation.drawdown_no_soil",
                format!(
                    "situation {}: drawdown without undrained soil: every soil drains (the situation's own water applies)",
                    s.id
                ),
                e.clone(),
            );
        }
    }
    for r in &s.inactive_reinforcements {
        if m.reinforcement(*r).is_none() {
            push(
                Warning,
                "situation.unknown_reinforcement",
                format!("situation {}: unknown reinforcement {r}", s.id),
                vec![(K::Situation, s.id), (K::Reinforcement, *r)],
            );
        }
    }
    out
}

fn reinforcement(r: &Reinforcement) -> Vec<Diagnostic> {
    let e = vec![(EntityKind::Reinforcement, r.id())];
    let pos = |v: f64| v.is_finite() && v > 0.0;
    let nonneg = |v: f64| v.is_finite() && v >= 0.0;
    let angle_ok = |a: f64| a.is_finite() && a.abs() < std::f64::consts::FRAC_PI_2;
    let (ok, prestress_high) = match *r {
        Reinforcement::Nail {
            head,
            angle,
            length,
            spacing,
            tensile,
            bond,
            diameter,
            ..
        } => (
            head.0.is_finite()
                && head.1.is_finite()
                && angle_ok(angle)
                && pos(length)
                && pos(spacing)
                && nonneg(tensile)
                && nonneg(bond)
                && pos(diameter),
            false,
        ),
        Reinforcement::Anchor {
            head,
            angle,
            free_length,
            bond_length,
            spacing,
            tensile,
            bond,
            diameter,
            prestress,
            ..
        } => (
            head.0.is_finite()
                && head.1.is_finite()
                && angle_ok(angle)
                && nonneg(free_length)
                && pos(bond_length)
                && pos(spacing)
                && nonneg(tensile)
                && nonneg(bond)
                && pos(diameter)
                && nonneg(prestress),
            prestress > tensile,
        ),
        Reinforcement::Geosynthetic {
            z,
            x1,
            x2,
            tensile,
            interface,
            ..
        } => (
            z.is_finite()
                && x1.is_finite()
                && x2.is_finite()
                && x2 > x1
                && nonneg(tensile)
                && nonneg(interface),
            false,
        ),
        Reinforcement::Pile {
            x,
            z_top,
            z_bottom,
            spacing,
            shear,
            soil_pressure,
            ..
        } => (
            x.is_finite()
                && z_top.is_finite()
                && z_bottom.is_finite()
                && z_bottom < z_top
                && pos(spacing)
                && nonneg(shear)
                && soil_pressure.is_none_or(|p| {
                    pos(p.diameter) && p.diameter < spacing && p.moment.is_none_or(pos)
                }),
            false,
        ),
    };
    let mut out = Vec::new();
    if let Reinforcement::Pile {
        spacing,
        soil_pressure: Some(p),
        ..
    } = r
    {
        let ratio = spacing / p.diameter;
        if ok && !(2.0..=6.0).contains(&ratio) {
            out.push(diag(
                Level::Warning,
                "reinforcement.pile_spacing_ratio",
                format!(
                    "reinforcement {}: D1/D = {ratio:.3} outside [2, 6], the range of the published comparison of the Ito-Matsui force (Cai & Ugai 2000)",
                    r.id()
                ),
                e.clone(),
            ));
        }
    }
    if !ok {
        out.push(diag(
            Level::Error,
            "reinforcement.invalid",
            format!("reinforcement {}: invalid geometry or resistance", r.id()),
            e.clone(),
        ));
    } else if prestress_high {
        out.push(diag(
            Level::Warning,
            "reinforcement.prestress_above_tensile",
            format!(
                "reinforcement {}: prestress above the tensile resistance, the force is capped at the resistance",
                r.id()
            ),
            e,
        ));
    }
    out
}

fn pore_grid_problem(g: &PoreGrid) -> Option<&'static str> {
    let p = &g.points;
    if p.len() < 3 {
        return Some("fewer than 3 points");
    }
    if p.iter()
        .any(|q| !(q.0.is_finite() && q.1.is_finite() && q.2.is_finite()))
    {
        return Some("a non-finite value");
    }
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            if p[i].0 == p[j].0 && p[i].1 == p[j].1 {
                return Some("two points at the same place");
            }
        }
    }
    let (x0, x1, z0, z1) = p.iter().fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(a, b, c, d), q| (a.min(q.0), b.max(q.0), c.min(q.1), d.max(q.1)),
    );
    let ext = (x1 - x0).max(z1 - z0);
    let a = (p[0].0, p[0].1);

    let far = p.iter().map(|q| (q.0, q.1)).fold(a, |b, q| {
        if (q.0 - a.0).hypot(q.1 - a.1) > (b.0 - a.0).hypot(b.1 - a.1) {
            q
        } else {
            b
        }
    });
    let len = (far.0 - a.0).hypot(far.1 - a.1);
    let off = p.iter().fold(0.0f64, |o, q| {
        o.max(((far.0 - a.0) * (q.1 - a.1) - (far.1 - a.1) * (q.0 - a.0)).abs() / len.max(1e-300))
    });
    if off <= 1e-9 * ext {
        return Some("all the points on one line");
    }
    None
}

fn newmark_problem(nm: &Newmark) -> Option<&'static str> {
    if let Some(s) = &nm.surface {
        if !matches!(s, Search::Circle { .. } | Search::Polyline { .. }) {
            return Some("the surface must be a circle or a polyline");
        }
        if search_problem(s).is_some() {
            return Some("the surface is not usable");
        }
    }
    let pos = |v: f64| v.is_finite() && v > 0.0;
    let ok = match &nm.motion {
        GroundMotion::Accelerogram { dt, acc } => {
            pos(*dt) && !acc.is_empty() && acc.iter().all(|a| a.is_finite())
        }
        GroundMotion::AmbraseysMenu1988 { a_max } | GroundMotion::Jibson2007 { a_max } => {
            pos(*a_max)
        }
        GroundMotion::Jibson2007Magnitude { a_max, magnitude } => {
            pos(*a_max) && magnitude.is_finite()
        }
        GroundMotion::Jibson2007Arias { arias } => pos(*arias),
        GroundMotion::Jibson2007AriasRatio { a_max, arias } => pos(*a_max) && pos(*arias),
    };
    if !ok {
        return Some(
            "the ground motion needs samples, dt > 0, a_max > 0, I_a > 0 and finite values",
        );
    }
    None
}

pub fn calculation(c: &Calculation) -> Vec<Diagnostic> {
    use Level::*;
    let mut out = Vec::new();
    if c.methods.is_empty() {
        out.push(diag(
            Error,
            "calculation.no_method",
            "no method requested".into(),
            vec![],
        ));
    }
    if c.slices.count < 3 {
        out.push(diag(
            Error,
            "calculation.slices_too_few",
            "at least 3 slices are required".into(),
            vec![],
        ));
    }
    if let Some(msg) = search_problem(&c.search) {
        out.push(diag(Error, "search.invalid", msg, vec![]));
    }
    let global = matches!(c.search, Search::Random { .. } | Search::Block { .. });
    let moment: Vec<&Method> = c
        .methods
        .iter()
        .filter(|m| matches!(m, Method::Fellenius | Method::Bishop))
        .collect();
    if global && !moment.is_empty() {
        out.push(diag(
            Warning,
            "search.moment_method_non_circular",
            format!(
                "{moment:?}: moment equilibrium about an axis point chosen for each polyline does not satisfy the equilibrium of a non-circular mass; a global non-circular search minimises it over shapes that exploit the axis (use Spencer, Morgenstern-Price or Janbu)"
            ),
            vec![],
        ));
    }
    out
}

fn search_problem(s: &Search) -> Option<String> {
    let fin = |v: f64| v.is_finite();
    match s {
        Search::Circle { xc, zc, r } => (!(fin(*xc) && fin(*zc) && fin(*r) && *r > 0.0))
            .then(|| "circle: radius must be positive and values finite".into()),
        Search::Polyline { points } => {
            let ok = points.len() >= 2
                && points.iter().all(|p| fin(p.0) && fin(p.1))
                && points.windows(2).all(|w| w[1].0 > w[0].0);
            (!ok).then(|| "polyline: at least 2 vertices with x strictly increasing".into())
        }
        Search::CircleGrid { x, z, radii, .. } => {
            let axis_ok = |a: &(f64, f64, u32)| {
                a.2 >= 1 && ((a.0.is_nan() && a.1.is_nan()) || (fin(a.0) && fin(a.1) && a.1 >= a.0))
            };
            if !axis_ok(x) || !axis_ok(z) {
                return Some(
                    "grid: counts ≥ 1 and bounds finite with to ≥ from (or both NaN)".into(),
                );
            }
            let ok = match radii {
                Radii::Auto { count } => *count >= 1,
                Radii::Tangent { z1, z2, count } => *count >= 1 && fin(*z1) && fin(*z2),
                Radii::Through { x, z } => fin(*x) && fin(*z),
                Radii::Range { r1, r2, count } => {
                    *count >= 1 && fin(*r1) && fin(*r2) && *r1 > 0.0 && *r2 >= *r1
                }
            };
            (!ok).then(|| "grid: invalid radii".into())
        }
        Search::EntryExit {
            entry, exit, radii, ..
        } => {
            let axis_ok = |a: &(f64, f64, u32)| a.2 >= 1 && fin(a.0) && fin(a.1) && a.1 >= a.0;
            (!(axis_ok(entry) && axis_ok(exit) && *radii >= 1))
                .then(|| "entry-exit: counts ≥ 1, bounds finite with to ≥ from".into())
        }
        Search::NonCircular { start, vertices } => {
            if *vertices < 3 {
                return Some("non-circular: at least 3 vertices".into());
            }
            if matches!(**start, Search::NonCircular { .. }) {
                return Some("non-circular: the start search cannot be non-circular".into());
            }
            search_problem(start)
        }
        Search::Random {
            entry,
            exit,
            count,
            vertices,
            max_inclination,
            max_kink,
            ..
        } => {
            let range_ok = |a: &(f64, f64)| fin(a.0) && fin(a.1) && a.1 >= a.0;
            let angle_ok = |a: f64| a.is_finite() && a > 0.0 && a < std::f64::consts::FRAC_PI_2;
            let ok = range_ok(entry)
                && range_ok(exit)
                && *count >= 1
                && *vertices >= 3
                && angle_ok(*max_inclination)
                && angle_ok(*max_kink);
            (!ok).then(|| {
                "random: ranges finite with to ≥ from, count ≥ 1, at least 3 vertices, angles in (0, 90°)"
                    .into()
            })
        }
        Search::Block {
            entry,
            exit,
            base,
            base_entry,
            base_exit,
            ..
        } => {
            let axis_ok = |a: &(f64, f64, u32)| a.2 >= 1 && fin(a.0) && fin(a.1) && a.1 >= a.0;
            let ok = axis_ok(entry)
                && axis_ok(exit)
                && axis_ok(base_entry)
                && axis_ok(base_exit)
                && base.len() >= 2
                && base.iter().all(|p| fin(p.0) && fin(p.1))
                && base.windows(2).all(|w| w[1].0 > w[0].0);
            (!ok).then(|| {
                "block: counts ≥ 1, bounds finite with to ≥ from, a base line of at least 2 vertices with x strictly increasing"
                    .into()
            })
        }
    }
}

fn openings(s: &Section) -> Vec<(Vec<u32>, f64, f64)> {
    struct Cell {
        lo: (f64, f64),
        hi: (f64, f64),
        above: Option<usize>,
        strip: usize,
    }
    let xs = &s.vertex_xs;
    let tol = 1e-9 * s.scale();
    let mut cells: Vec<Cell> = Vec::new();
    let mut first = vec![0usize];
    for k in 0..xs.len().saturating_sub(1) {
        let (a, b) = (xs[k], xs[k + 1]);
        let (x1, x3) = (a + 0.25 * (b - a), a + 0.75 * (b - a));
        let (g1, g3) = (voids(s, x1, tol), voids(s, x3, tol));
        if g1.len() == g3.len() {
            let ext = |v1: f64, v3: f64| {
                if v1.is_finite() && v3.is_finite() {
                    let m = (v3 - v1) / (x3 - x1);
                    (v1 + m * (a - x1), v1 + m * (b - x1))
                } else {
                    (v1, v1)
                }
            };
            for (p, q) in g1.iter().zip(&g3) {
                cells.push(Cell {
                    lo: ext(p.0, q.0),
                    hi: ext(p.1, q.1),
                    above: p.2,
                    strip: k,
                });
            }
        }
        first.push(cells.len());
    }
    let n = cells.len();

    let mut parent: Vec<usize> = (0..=n).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let join = |p: &mut Vec<usize>, i: usize, j: usize| {
        let (a, b) = (root(p, i), root(p, j));
        if a != b {
            p[a.max(b)] = a.min(b);
        }
    };
    let strips = first.len() - 1;
    for (i, c) in cells.iter().enumerate() {
        let open_left = c.strip == 0 && c.hi.0 - c.lo.0 > tol;
        let open_right = c.strip + 1 == strips && c.hi.1 - c.lo.1 > tol;
        if c.lo.0 == f64::NEG_INFINITY || c.hi.0 == f64::INFINITY || open_left || open_right {
            join(&mut parent, i, n);
        }
    }
    for k in 0..strips.saturating_sub(1) {
        for i in first[k]..first[k + 1] {
            for j in first[k + 1]..first[k + 2] {
                let (ci, cj) = (&cells[i], &cells[j]);
                if ci.hi.1.min(cj.hi.0) - ci.lo.1.max(cj.lo.0) > tol {
                    join(&mut parent, i, j);
                }
            }
        }
    }

    let outside = root(&mut parent, n);
    let mut groups: Vec<(usize, Vec<u32>, f64, f64)> = Vec::new();
    let mut comp: Vec<usize> = (0..n).collect();
    let is_void = |c: &Cell| c.lo.0.is_finite() && c.hi.0.is_finite();
    for k in 0..strips.saturating_sub(1) {
        for i in first[k]..first[k + 1] {
            for j in first[k + 1]..first[k + 2] {
                let (ci, cj) = (&cells[i], &cells[j]);
                if is_void(ci) && is_void(cj) && ci.hi.1.min(cj.hi.0) - ci.lo.1.max(cj.lo.0) > tol {
                    let (a, b) = (root(&mut comp, i), root(&mut comp, j));
                    if a != b {
                        comp[a.max(b)] = a.min(b);
                    }
                }
            }
        }
    }
    for (i, c) in cells.iter().enumerate() {
        if !is_void(c) || root(&mut parent, i) != outside {
            continue;
        }
        let g = root(&mut comp, i);
        let (a, b) = (xs[c.strip], xs[c.strip + 1]);
        let id = c.above.map(|r| s.regions[r].id);
        match groups.iter_mut().find(|e| e.0 == g) {
            Some(e) => {
                e.1.extend(id);
                e.2 = e.2.min(a);
                e.3 = e.3.max(b);
            }
            None => groups.push((g, id.into_iter().collect(), a, b)),
        }
    }
    groups
        .into_iter()
        .map(|(_, mut ids, a, b)| {
            ids.sort_unstable();
            ids.dedup();
            (ids, a, b)
        })
        .collect()
}

fn voids(s: &Section, x: f64, tol: f64) -> Vec<(f64, f64, Option<usize>)> {
    let pieces = s.column(x);
    let Some(top) = pieces.first() else {
        return vec![(f64::NEG_INFINITY, f64::INFINITY, None)];
    };
    let mut out = vec![(top.z_hi, f64::INFINITY, None)];
    let (mut lo, mut lowest) = (top.z_lo, top.region);
    for p in &pieces[1..] {
        if p.z_hi < lo - tol {
            out.push((p.z_hi, lo, Some(lowest)));
            lo = p.z_lo;
            lowest = p.region;
        } else if p.z_lo < lo {
            lo = p.z_lo;
            lowest = p.region;
        }
    }
    out.push((f64::NEG_INFINITY, lo, Some(lowest)));
    out
}

fn self_intersecting(ring: &[P2]) -> bool {
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        for j in i + 1..n {
            let (c, d) = (ring[j], ring[(j + 1) % n]);
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            if adjacent {
                let shared = if j == i + 1 { b } else { a };
                let (p, q) = if j == i + 1 { (a, d) } else { (b, c) };
                if geom::orient(p, shared, q).abs() <= 1e-12 * scale(&[p, shared, q])
                    && dot(p, shared, q) > 0.0
                {
                    return true;
                }
                continue;
            }
            if geom::segments_cross_properly(a, b, c, d)
                || geom::collinear_overlap(a, b, c, d) > 0.0
            {
                return true;
            }

            if touches(a, b, c) || touches(a, b, d) || touches(c, d, a) || touches(c, d, b) {
                return true;
            }
        }
    }
    false
}

fn scale(p: &[P2]) -> f64 {
    p.iter()
        .fold(0.0f64, |a, q| a.max(q.0.abs()).max(q.1.abs()))
        .max(1.0)
        .powi(2)
}

fn dot(p: P2, s: P2, q: P2) -> f64 {
    (p.0 - s.0) * (q.0 - s.0) + (p.1 - s.1) * (q.1 - s.1)
}

fn touches(a: P2, b: P2, p: P2) -> bool {
    let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    if len == 0.0 {
        return false;
    }
    if geom::orient(a, b, p).abs() / len > 1e-9 * len {
        return false;
    }
    let t = ((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / (len * len);
    t > 1e-9 && t < 1.0 - 1e-9
}

fn overlap(a: &[P2], b: &[P2]) -> bool {
    let mut xs: Vec<f64> = a.iter().chain(b.iter()).map(|p| p.0).collect();
    let (na, nb) = (a.len(), b.len());
    for i in 0..na {
        for j in 0..nb {
            if let Some((_, _, p)) =
                geom::segment_intersection(a[i], a[(i + 1) % na], b[j], b[(j + 1) % nb])
            {
                xs.push(p.0);
            }
        }
    }
    let sc = xs.iter().fold(0.0f64, |m, x| m.max(x.abs())).max(1.0);
    geom::sort_dedup(&mut xs, 1e-12 * sc);
    for w in xs.windows(2) {
        if w[1] - w[0] <= 1e-9 * sc {
            continue;
        }
        let xm = 0.5 * (w[0] + w[1]);
        let ia = geom::vertical_intervals(a, xm);
        let ib = geom::vertical_intervals(b, xm);
        for p in &ia {
            for q in &ib {
                let common = p.1.min(q.1) - p.0.max(q.0);
                if common > 1e-9 * sc {
                    return true;
                }
            }
        }
    }
    false
}
