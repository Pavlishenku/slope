use super::project::{FileKind, Setting3d, State};
use slope::{
    default_max_inclination, default_max_kink, Calculation, Drawdown, DrawdownProcedure,
    DrawdownSoil, Factors, Load, LoadNature, Method, Model, Point, Radii, Region, Reinforcement,
    Search, Situation, SituationKind, Slicing, Soil, Strength, TensionCrack, Water, WaterLine,
};

pub const EXAMPLES: u32 = 6;

pub fn example(n: u32) -> Option<Model> {
    match n {
        1 => Some(two_layer_slope()),
        2 => Some(embankment()),
        3 => Some(dike()),
        4 => Some(staged_embankment()),
        5 => Some(seismic_cut()),
        6 => {
            let (s, _) = example_study(6)?;
            s.study.section_model(s.study.sections.first()?.id)
        }
        _ => None,
    }
}

pub fn example_study(n: u32) -> Option<(State, FileKind)> {
    match n {
        6 => Some((three_sections(), FileKind::Project)),
        _ => Some((
            State {
                study: slope::Project::from_models(vec![example(n)?]),
                three_d: Vec::new(),
            },
            FileKind::Model,
        )),
    }
}

pub fn example_title(n: u32) -> Option<String> {
    match n {
        6 => Some(three_sections().study.title),
        _ => example(n).map(|m| m.title),
    }
}

fn three_sections() -> State {
    let read = |text: &str| Model::from_json(text).expect("an example section");
    let mut p1 = read(include_str!("../../assets/exemples/coupe_1.json"));
    let mut p2 = read(include_str!("../../assets/exemples/coupe_2.json"));
    let mut p3 = read(include_str!("../../assets/exemples/coupe_3.json"));
    for m in [&mut p1, &mut p2, &mut p3] {
        m.calculation.methods = vec![Method::Fellenius, Method::Bishop, Method::Spencer];
    }
    for s in &mut p1.soils {
        s.id = 4;
    }
    for r in &mut p1.regions {
        r.soil = 4;
    }
    let shared = p2.soils.clone();
    p2.soils.clear();
    p3.soils.clear();
    let mut study = slope::Project::from_models(vec![p1, p2, p3]);
    study.title = "Trois coupes".into();
    study.soils = shared;
    for (i, s) in study.sections.iter_mut().enumerate() {
        s.name = format!("P{}", i + 1);
        s.station = Some(25.0 * i as f64);
    }
    let setting = Setting3d {
        extent: slope::Extent::default(),
        calculation: slope::Calculation3d {
            methods: vec![Method::Fellenius, Method::Bishop],
            search: slope::Search3d::EllipsoidGrid {
                x: (27.0, 33.0, 3),
                z: (50.0, 58.0, 3),
                r: (26.0, 34.0, 3),
                ratio: (1.5, 3.0, 2),
                yc: 0.0,
                refine: false,
            },
            columns: slope::Columns { nx: 30, ny: 30 },
        },
    };
    State {
        study,
        three_d: vec![(1, setting)],
    }
}

fn seismic_cut() -> Model {
    let mut m = two_layer_slope();
    m.title = "Déblai sous séisme".into();
    m.soils[0].strength = Strength::PowerLaw {
        a: 0.75,
        b: 0.85,
        t: 0.0,
        pa: slope::ATMOSPHERIC,
    };
    m.soils[1].name = "Marne altérée".into();
    m.soils[1].strength = Strength::HoekBrown {
        sigma_ci: 5.0e6,
        gsi: 30.0,
        mi: 7.0,
        d: 0.0,
    };
    m.pore_grids = vec![slope::PoreGrid {
        id: 1,
        name: "Piézométrie".into(),
        quantity: slope::GridQuantity::Head,
        points: vec![
            (0.0, 0.0, 5.0),
            (10.0, 0.0, 5.2),
            (24.0, 0.0, 9.0),
            (40.0, 0.0, 11.0),
            (0.0, 15.0, 5.6),
            (10.0, 15.0, 5.6),
            (24.0, 15.0, 10.5),
            (40.0, 15.0, 12.0),
        ],
    }];
    m.reinforcements = vec![Reinforcement::Pile {
        id: 1,
        name: "Pieux".into(),
        x: 21.0,
        z_top: 12.5,
        z_bottom: -2.0,
        spacing: 2.0,
        shear: 40.0e3,
        soil_pressure: Some(slope::PileSoilPressure {
            diameter: 0.4,
            shear_limit: true,
            moment: Some(50.0e3),
            mobilized: false,
        }),
    }];
    m.situations[0].water.grid = Some(1);
    let dt = 0.02;
    let acc: Vec<f64> = (0..500)
        .map(|i| {
            let t = i as f64 * dt;
            let env = if t < 1.0 {
                t
            } else if t < 5.0 {
                1.0
            } else {
                (10.0 - t) / 5.0
            };
            0.3 * slope::seismic::G * env * (2.0 * std::f64::consts::PI * 2.0 * t).sin()
        })
        .collect();
    let mut seismic = m.situations[0].clone();
    seismic.id = 2;
    seismic.name = "Séisme".into();
    seismic.kind = SituationKind::Seismic;
    seismic.loads.clear();
    seismic.factors = Factors::default();
    seismic.seismic_code = Some(Box::new(slope::SeismicCode {
        ag: 0.3 * slope::seismic::G,
        s: 1.2,
        st: 1.0,
        r: slope::seismic::R_SLOPE,
        vertical_ratio: 0.9,
    }));
    seismic.newmark = Some(Box::new(slope::Newmark {
        method: Method::Bishop,
        surface: None,
        motion: slope::GroundMotion::Accelerogram { dt, acc },
    }));
    m.situations.push(seismic);
    m
}

fn two_layer_slope() -> Model {
    let pts = [
        (1, 0.0, 0.0),
        (2, 40.0, 0.0),
        (3, 40.0, 9.0),
        (4, 0.0, 3.0),
        (5, 40.0, 15.0),
        (6, 24.0, 15.0),
        (7, 12.0, 5.0),
        (8, 0.0, 5.0),
    ];
    Model {
        title: "Déblai en deux couches".into(),
        points: pts.iter().map(|&(id, x, z)| Point { id, x, z }).collect(),
        soils: vec![
            Soil {
                id: 1,
                name: "Limon argileux".into(),
                color: [176, 124, 74],
                gamma: 19.0e3,
                gamma_sat: Some(20.0e3),
                strength: Strength::MohrCoulomb {
                    c: 5.0e3,
                    phi: 28f64.to_radians(),
                },
            },
            Soil {
                id: 2,
                name: "Marne".into(),
                color: [112, 128, 150],
                gamma: 20.0e3,
                gamma_sat: Some(21.0e3),
                strength: Strength::MohrCoulomb {
                    c: 15.0e3,
                    phi: 24f64.to_radians(),
                },
            },
        ],
        regions: vec![
            Region {
                id: 1,
                soil: 2,
                points: vec![1, 2, 3, 4],
            },
            Region {
                id: 2,
                soil: 1,
                points: vec![4, 3, 5, 6, 7, 8],
            },
        ],
        water_lines: vec![WaterLine {
            id: 1,
            name: "Nappe".into(),
            points: vec![(0.0, 5.6), (10.0, 5.6), (24.0, 10.5), (40.0, 12.0)],
        }],
        reinforcements: vec![Reinforcement::Nail {
            id: 1,
            name: "Clou 1".into(),
            head: (18.0, 10.0),
            angle: 15f64.to_radians(),
            length: 9.0,
            spacing: 1.5,
            tensile: 150.0e3,
            bond: 100.0e3,
            diameter: 0.1,
        }],
        situations: vec![Situation {
            id: 1,
            name: "Statique".into(),
            kind: SituationKind::Durable,
            water: Water {
                phreatic: Some(1),
                soils: Vec::new(),
                drawdown: None,
                grid: None,
            },
            loads: vec![Load::Strip {
                x1: 28.0,
                x2: 36.0,
                q1: 10.0e3,
                q2: 10.0e3,
                nature: LoadNature::Variable,
            }],
            seismic: None,
            factors: Factors::default(),
            inactive_reinforcements: Vec::new(),
            newmark: None,
            seismic_code: None,
        }],
        calculation: Calculation {
            methods: vec![Method::Bishop],
            search: Search::CircleGrid {
                x: (10.0, 26.0, 9),
                z: (18.0, 28.0, 6),
                radii: Radii::Auto { count: 10 },
                refine: true,
            },
            slices: Slicing::default(),
        },
        ..Model::default()
    }
}

fn embankment() -> Model {
    let pts = [
        (1, 0.0, 0.0),
        (2, 60.0, 0.0),
        (3, 60.0, 6.0),
        (4, 45.0, 6.0),
        (5, 36.0, 12.0),
        (6, 24.0, 12.0),
        (7, 15.0, 6.0),
        (8, 0.0, 6.0),
    ];
    let factors = |key: &str| slope::factors::by_key(key).unwrap_or_default();
    Model {
        title: "Remblai sur argile molle".into(),
        points: pts.iter().map(|&(id, x, z)| Point { id, x, z }).collect(),
        soils: vec![
            Soil {
                id: 1,
                name: "Remblai".into(),
                color: [190, 150, 110],
                gamma: 20.0e3,
                gamma_sat: Some(21.0e3),
                strength: Strength::MohrCoulomb {
                    c: 5.0e3,
                    phi: 32f64.to_radians(),
                },
            },
            Soil {
                id: 2,
                name: "Argile molle".into(),
                color: [100, 140, 130],
                gamma: 17.0e3,
                gamma_sat: Some(17.5e3),
                strength: Strength::Undrained {
                    cu: 30.0e3,
                    gradient: 2.0e3,
                    z_ref: 6.0,
                },
            },
        ],
        regions: vec![
            Region {
                id: 1,
                soil: 2,
                points: vec![1, 2, 3, 4, 7, 8],
            },
            Region {
                id: 2,
                soil: 1,
                points: vec![7, 4, 5, 6],
            },
        ],
        water_lines: vec![WaterLine {
            id: 1,
            name: "Nappe".into(),
            points: vec![(0.0, 5.0), (60.0, 5.0)],
        }],
        reinforcements: vec![Reinforcement::Geosynthetic {
            id: 1,
            name: "Géotextile".into(),
            z: 6.5,
            x1: 16.0,
            x2: 44.0,
            tensile: 50.0e3,
            interface: 0.8,
        }],
        situations: vec![
            Situation {
                id: 1,
                name: "Fin de construction".into(),
                kind: SituationKind::Transient,
                water: Water {
                    phreatic: Some(1),
                    soils: Vec::new(),
                    drawdown: None,
                    grid: None,
                },
                loads: vec![Load::Strip {
                    x1: 26.0,
                    x2: 34.0,
                    q1: 20.0e3,
                    q2: 20.0e3,
                    nature: LoadNature::Variable,
                }],
                seismic: None,
                factors: factors("traditional_1_3"),
                inactive_reinforcements: Vec::new(),
                newmark: None,
                seismic_code: None,
            },
            Situation {
                id: 2,
                name: "Séisme".into(),
                kind: SituationKind::Seismic,
                water: Water {
                    phreatic: Some(1),
                    soils: Vec::new(),
                    drawdown: None,
                    grid: None,
                },
                loads: Vec::new(),
                seismic: Some(slope::Seismic {
                    kh: 0.15,
                    kv: 0.075,
                }),
                factors: factors("seismic_m2"),
                inactive_reinforcements: Vec::new(),
                newmark: None,
                seismic_code: None,
            },
        ],
        calculation: Calculation {
            methods: vec![Method::Fellenius, Method::Bishop],
            search: Search::CircleGrid {
                x: (12.0, 30.0, 10),
                z: (14.0, 26.0, 7),
                radii: Radii::Auto { count: 10 },
                refine: true,
            },
            slices: Slicing::default(),
        },
        ..Model::default()
    }
}

fn dike() -> Model {
    let pts = [
        (1, 0.0, 0.0),
        (2, 60.0, 0.0),
        (3, 60.0, 4.0),
        (4, 40.0, 4.0),
        (5, 8.0, 4.0),
        (6, 0.0, 4.0),
        (7, 20.0, 12.0),
        (8, 26.0, 12.0),
    ];
    let situation = |id: u32, name: &str, kind, line: u32, drawdown| Situation {
        id,
        name: name.into(),
        kind,
        water: Water {
            phreatic: Some(line),
            soils: Vec::new(),
            drawdown,
            grid: None,
        },
        loads: Vec::new(),
        seismic: None,
        factors: Factors::default(),
        inactive_reinforcements: Vec::new(),
        newmark: None,
        seismic_code: None,
    };
    Model {
        title: "Digue en vidange rapide".into(),
        points: pts.iter().map(|&(id, x, z)| Point { id, x, z }).collect(),
        soils: vec![
            Soil {
                id: 1,
                name: "Remblai argileux".into(),
                color: [168, 120, 84],
                gamma: 19.5e3,
                gamma_sat: Some(20.5e3),
                strength: Strength::MohrCoulomb {
                    c: 8.0e3,
                    phi: 27f64.to_radians(),
                },
            },
            Soil {
                id: 2,
                name: "Limon de fondation".into(),
                color: [120, 132, 110],
                gamma: 19.0e3,
                gamma_sat: Some(20.0e3),
                strength: Strength::MohrCoulomb {
                    c: 5.0e3,
                    phi: 32f64.to_radians(),
                },
            },
        ],
        regions: vec![
            Region {
                id: 1,
                soil: 2,
                points: vec![1, 2, 3, 4, 5, 6],
            },
            Region {
                id: 2,
                soil: 1,
                points: vec![5, 4, 8, 7],
            },
        ],
        water_lines: vec![
            WaterLine {
                id: 1,
                name: "Retenue haute".into(),
                points: vec![
                    (0.0, 10.5),
                    (14.0, 10.5),
                    (30.0, 7.0),
                    (40.0, 3.9),
                    (60.0, 3.6),
                ],
            },
            WaterLine {
                id: 2,
                name: "Retenue basse".into(),
                points: vec![
                    (0.0, 5.0),
                    (9.0, 5.0),
                    (30.0, 7.0),
                    (40.0, 3.9),
                    (60.0, 3.6),
                ],
            },
        ],
        reinforcements: Vec::new(),
        situations: vec![
            situation(1, "Retenue pleine", SituationKind::Durable, 1, None),
            situation(
                2,
                "Vidange rapide",
                SituationKind::Transient,
                2,
                Some(Drawdown {
                    before: 1,
                    procedure: DrawdownProcedure::ThreeStage,
                    soils: vec![DrawdownSoil {
                        soil: 1,
                        c_r: 15.0e3,
                        phi_r: 15f64.to_radians(),
                    }],
                }),
            ),
        ],
        calculation: Calculation {
            methods: vec![Method::Spencer],
            search: Search::Random {
                entry: (16.0, 26.0),
                exit: (0.0, 12.0),
                count: 300,
                vertices: 5,
                optimise: 2,
                seed: 1,
                max_inclination: default_max_inclination(),
                max_kink: default_max_kink(),
            },
            slices: Slicing::default(),
        },
        tension_crack: Some(TensionCrack {
            depth: None,
            fill: 0.0,
        }),
        ..Model::default()
    }
}

fn staged_embankment() -> Model {
    use slope::{
        Correlation, Distribution, Phasing, Probabilistic, ProbabilisticMethod, RandomTarget,
        RandomVariable, Stage, StageAction,
    };
    let pts = [
        (1, 0.0, 0.0),
        (2, 60.0, 0.0),
        (3, 60.0, 6.0),
        (4, 45.0, 6.0),
        (5, 40.5, 9.0),
        (6, 19.5, 9.0),
        (7, 15.0, 6.0),
        (8, 0.0, 6.0),
        (9, 36.0, 12.0),
        (10, 24.0, 12.0),
    ];
    let var = |target, distribution, mean: f64, std_dev: f64| RandomVariable {
        target,
        distribution,
        mean,
        std_dev,
        min: None,
        max: None,
    };
    Model {
        title: "Remblai phasé sur argile molle".into(),
        points: pts.iter().map(|&(id, x, z)| Point { id, x, z }).collect(),
        soils: vec![
            Soil {
                id: 1,
                name: "Remblai".into(),
                color: [190, 150, 110],
                gamma: 20.0e3,
                gamma_sat: Some(21.0e3),
                strength: Strength::MohrCoulomb {
                    c: 2.0e3,
                    phi: 32f64.to_radians(),
                },
            },
            Soil {
                id: 2,
                name: "Argile molle".into(),
                color: [100, 140, 130],
                gamma: 17.0e3,
                gamma_sat: Some(17.5e3),
                strength: Strength::Undrained {
                    cu: 25.0e3,
                    gradient: 2.0e3,
                    z_ref: 6.0,
                },
            },
        ],
        regions: vec![
            Region {
                id: 1,
                soil: 2,
                points: vec![1, 2, 3, 4, 7, 8],
            },
            Region {
                id: 2,
                soil: 1,
                points: vec![7, 4, 5, 6],
            },
            Region {
                id: 3,
                soil: 1,
                points: vec![6, 5, 9, 10],
            },
        ],
        water_lines: vec![
            WaterLine {
                id: 1,
                name: "Nappe de chantier".into(),
                points: vec![(0.0, 4.5), (60.0, 4.5)],
            },
            WaterLine {
                id: 2,
                name: "Nappe à long terme".into(),
                points: vec![(0.0, 6.0), (60.0, 6.0)],
            },
        ],
        situations: vec![Situation {
            id: 1,
            name: "Fin de construction".into(),
            kind: SituationKind::Transient,
            water: Water {
                phreatic: Some(1),
                soils: Vec::new(),
                drawdown: None,
                grid: None,
            },
            loads: Vec::new(),
            seismic: None,
            factors: Factors::default(),
            inactive_reinforcements: Vec::new(),
            newmark: None,
            seismic_code: None,
        }],
        calculation: Calculation {
            methods: vec![Method::Bishop, Method::Spencer],
            search: Search::CircleGrid {
                x: (12.0, 30.0, 10),
                z: (14.0, 26.0, 7),
                radii: Radii::Auto { count: 10 },
                refine: true,
            },
            slices: Slicing::default(),
        },
        phasing: Some(Phasing {
            situation: 1,
            inactive_regions: vec![2, 3],
            stages: vec![
                Stage {
                    id: 1,
                    name: "Couche 1".into(),
                    actions: vec![StageAction::AddRegions { regions: vec![2] }],
                    calculation: None,
                },
                Stage {
                    id: 2,
                    name: "Couche 2 et trafic".into(),
                    actions: vec![
                        StageAction::AddRegions { regions: vec![3] },
                        StageAction::AddLoads {
                            loads: vec![Load::Strip {
                                x1: 26.0,
                                x2: 34.0,
                                q1: 20.0e3,
                                q2: 20.0e3,
                                nature: LoadNature::Variable,
                            }],
                        },
                    ],
                    calculation: None,
                },
                Stage {
                    id: 3,
                    name: "Long terme".into(),
                    actions: vec![
                        StageAction::SetStrength {
                            soil: 2,
                            strength: Strength::MohrCoulomb {
                                c: 3.0e3,
                                phi: 22f64.to_radians(),
                            },
                        },
                        StageAction::SetPhreatic { line: Some(2) },
                    ],
                    calculation: None,
                },
            ],
        }),
        probabilistic: Some(Probabilistic {
            situation: 1,
            variables: vec![
                var(
                    RandomTarget::UndrainedStrength { soil: 2 },
                    Distribution::Lognormal,
                    25.0e3,
                    6.25e3,
                ),
                var(
                    RandomTarget::FrictionAngle { soil: 1 },
                    Distribution::Normal,
                    32f64.to_radians(),
                    3f64.to_radians(),
                ),
                var(
                    RandomTarget::UnitWeight { soil: 1 },
                    Distribution::Normal,
                    20.0e3,
                    1.0e3,
                ),
            ],
            correlations: vec![Correlation {
                first: 2,
                second: 3,
                rho: 0.3,
            }],
            method: ProbabilisticMethod::MonteCarlo {
                samples: 1000,
                seed: 1,
                research: false,
            },
            bins: 20,
        }),
        ..Model::default()
    }
}
