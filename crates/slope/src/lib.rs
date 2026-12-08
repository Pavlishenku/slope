pub mod error;
pub mod examples;
pub mod factors;
pub mod geom;
pub mod grid;
pub mod methods;
pub mod model;
pub mod newmark;
pub mod phasing;
pub mod piles;
pub mod probabilistic;
pub mod project;
pub mod reinforcement;
pub mod results;
pub mod search;
pub mod section;
pub mod seismic;
pub mod slicing;
pub mod strength;
pub mod three_d;
pub mod validate;
pub mod yield_design;

use std::sync::atomic::AtomicBool;

pub use error::Error;
pub use model::*;
pub use phasing::{analyze_staged, Phasing, Stage, StageAction};
pub use probabilistic::{
    analyze_probabilistic, Correlation, Distribution, Probabilistic, ProbabilisticMethod,
    RandomTarget, RandomVariable,
};
pub use project::{
    analyze_sections, validate_project, GoverningResult, Project, ProjectReport, ProjectSection,
    SectionResult,
};
pub use results::*;
pub use three_d::{
    analyze_3d, validate_3d, Calculation3d, ColumnResult, Columns, CylinderEnds, Extent,
    Method3dResult, Report3d, Search3d, Situation3dResult, Slope3d, Surface3d, Surface3dResult,
    Trial3d,
};
pub use yield_design::{analyze_yield_design, Mechanism, YieldDesign};

#[derive(Clone, Debug, Default)]
pub struct Request {
    pub situations: Option<Vec<u32>>,

    pub calculation: Option<Calculation>,

    pub threads: Option<usize>,
}

#[derive(Default)]
pub struct Hooks<'a> {
    pub cancel: Option<&'a AtomicBool>,
    pub progress: Option<&'a (dyn Fn(f64) + Sync)>,
}

pub const REFERENCES: &[&str] = &[
    "Fellenius W. (1936), Calculation of the stability of earth dams, 2nd Congress on Large Dams",
    "Bishop A.W. (1955), The use of the slip circle in the stability analysis of slopes, Géotechnique 5(1)",
    "Whitman R.V., Bailey W.A. (1967), Use of computers for slope stability analysis, JSMFD ASCE 93(SM4)",
    "Janbu N. (1973), Slope stability computations, Embankment-Dam Engineering, Wiley",
    "Spencer E. (1967), A method of analysis of the stability of embankments assuming parallel inter-slice forces, Géotechnique 17(1)",
    "Morgenstern N.R., Price V.E. (1965), The analysis of the stability of general slip surfaces, Géotechnique 15(1)",
    "Fredlund D.G., Krahn J. (1977), Comparison of slope stability methods of analysis, Can. Geotech. J. 14(3)",
    "EN 1997-1:2004, Annex A (partial factors)",
    "EN 1998-5:2004, § 4.1.3.3 (pseudo-static analysis)",
    "Baker R. (2004), Nonlinear Mohr envelopes based on triaxial data, J. Geotech. Geoenviron. Eng. 130(5)",
    "Hoek E., Carranza-Torres C., Corkum B. (2002), Hoek-Brown failure criterion — 2002 edition, Proc. NARMS-TAC",
    "Balmer G. (1952), A general analytical solution for Mohr's envelope, Proc. ASTM 52",
    "Casagrande A., Carillo N. (1944), Shear failure of anisotropic materials, J. Boston Soc. Civil Eng. 31(4)",
    "Raulin P., Rouques G., Toubol A. (1974), Calcul de la stabilité des pentes en rupture non circulaire, Rapport de recherche LPC 36",
    "Faure R.M. (1985), Analyse des contraintes dans un talus par la méthode des perturbations, Revue française de géotechnique 33",
    "林野庁, 治山技術基準解説 地すべり防止編, eq. 2-10-6 (modified Fellenius method)",
    "Ito T., Matsui T. (1975), Methods to estimate lateral force acting on stabilizing piles, Soils and Foundations 15(4)",
    "Ito T., Matsui T., Hong W.P. (1981), Design method for stabilizing piles against landslide - one row of piles, Soils and Foundations 21(1)",
    "Newmark N.M. (1965), Effects of earthquakes on dams and embankments, Géotechnique 15(2)",
    "Jibson R.W. (2007), Regression models for estimating coseismic landslide displacement, Engineering Geology 91",
    "Cai F., Ugai K. (2000), Numerical analysis of the stability of a slope reinforced with piles, Soils and Foundations 40(1)",
];

pub fn validate(model: &Model) -> Vec<Diagnostic> {
    validate::model(model)
}

fn note(level: Level, code: &str, message: String, situation: Option<u32>) -> Diagnostic {
    Diagnostic {
        level,
        code: code.into(),
        message,
        entities: Vec::new(),
        situation,
    }
}

pub fn analyze(model: &Model, request: &Request, hooks: &Hooks) -> Result<Report, Error> {
    let calc = request
        .calculation
        .clone()
        .unwrap_or_else(|| model.calculation.clone());
    let mut diags = validate::entities(model);
    diags.extend(validate::calculation(&calc));
    let errors: Vec<Diagnostic> = diags
        .iter()
        .filter(|d| d.level == Level::Error)
        .cloned()
        .collect();
    if !errors.is_empty() {
        return Err(Error::Invalid(errors));
    }
    if request.threads == Some(0) {
        return Err(Error::Request("threads must be at least 1".into()));
    }
    let ids: Vec<u32> = match &request.situations {
        Some(v) => v.clone(),
        None => model.situations.iter().map(|s| s.id).collect(),
    };
    let mut sits = Vec::with_capacity(ids.len());
    for id in &ids {
        sits.push(
            model
                .situation(*id)
                .ok_or_else(|| Error::Request(format!("unknown situation {id}")))?,
        );
    }
    let section = section::Section::new(model);
    let n = sits.len().max(1) as f64;
    let mut situations = Vec::with_capacity(sits.len());
    for (i, sit) in sits.iter().enumerate() {
        let mut ev = search::Evaluator::new(model, &section, sit, calc.slices.count);
        ev.function = calc.slices.function;
        let progress = search::Progress {
            hooks,
            start: i as f64 / n,
            span: 1.0 / n,
        };
        let (mut solved, notes) =
            search::run(&ev, &calc.search, &calc.methods, request.threads, &progress)?;
        for (level, code, msg) in notes {
            diags.push(note(level, code, msg, Some(sit.id)));
        }
        let mut results = Vec::with_capacity(calc.methods.len());
        for (k, m) in calc.methods.iter().enumerate() {
            let r = solved[k].clone();
            if r.n_valid == 0 {
                diags.push(note(
                    Level::Warning,
                    "analysis.no_valid_surface",
                    format!("{m:?}: no surface tried cuts the ground into a valid sliding mass"),
                    Some(sit.id),
                ));
            } else if r.fs.is_none() {
                diags.push(note(
                    Level::Warning,
                    "analysis.no_admissible_surface",
                    format!("{m:?}: the method failed on every valid surface"),
                    Some(sit.id),
                ));
            }
            if r.n_failed > 0 {
                diags.push(note(
                    Level::Info,
                    "analysis.failed_surfaces",
                    format!(
                        "{m:?}: {} of {} valid surfaces not admissible or not converged",
                        r.n_failed, r.n_valid
                    ),
                    Some(sit.id),
                ));
            }
            results.push(r);
        }
        solved.clear();
        if let Some(code) = sit.seismic_code.as_deref() {
            let (kh, kv) = seismic::coefficients(code);
            diags.push(note(
                Level::Info,
                "analysis.seismic_coefficients",
                format!(
                    "EN 1998-5 seismic coefficients: k_h = a_g/g·S·S_T/r = {kh:.5}, k_v = ±{kv:.5} (a_g = {:.4} m/s², S = {}, S_T = {}, r = {}, a_vg/a_g = {})",
                    code.ag, code.s, code.st, code.r, code.vertical_ratio
                ),
                Some(sit.id),
            ));
        }
        let newmark = match &sit.newmark {
            Some(nm) => {
                let (r, notes) =
                    newmark::analyze(model, &section, sit, nm, &calc, request.threads, hooks)?;
                for (level, code, msg) in notes {
                    diags.push(note(level, code, msg, Some(sit.id)));
                }
                Some(r)
            }
            None => None,
        };
        situations.push(SituationResult {
            situation: sit.id,
            name: sit.name.clone(),
            methods: results,
            newmark,
        });
    }
    Ok(Report {
        situations,
        diagnostics: diags,
        provenance: provenance(),
    })
}

pub(crate) fn provenance() -> Provenance {
    Provenance {
        kernel: "slope".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        references: REFERENCES.iter().map(|s| (*s).to_string()).collect(),
    }
}
