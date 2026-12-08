use crate::factors;
use crate::model::*;

fn pts(list: &[(f64, f64)]) -> Vec<Point> {
    list.iter()
        .enumerate()
        .map(|(i, &(x, z))| Point {
            id: i as u32 + 1,
            x,
            z,
        })
        .collect()
}

fn kpa(v: f64) -> f64 {
    v * 1e3
}

fn situation(id: u32, name: &str, kind: SituationKind, factors_key: &str) -> Situation {
    Situation {
        id,
        name: name.into(),
        kind,
        water: Water::default(),
        loads: Vec::new(),
        seismic: None,
        factors: factors::by_key(factors_key).expect("catalogue key"),
        inactive_reinforcements: Vec::new(),
        newmark: None,
        seismic_code: None,
    }
}

pub fn homogeneous_slope() -> Model {
    Model {
        title: "Talus homogène 2H/1V".into(),
        points: pts(&[
            (0.0, 0.0),
            (60.0, 0.0),
            (60.0, 10.0),
            (40.0, 10.0),
            (20.0, 20.0),
            (0.0, 20.0),
        ]),
        soils: vec![Soil {
            id: 1,
            name: "Limon sableux".into(),
            color: [196, 164, 112],
            gamma: kpa(19.0),
            gamma_sat: Some(kpa(20.0)),
            strength: Strength::MohrCoulomb {
                c: kpa(10.0),
                phi: 30f64.to_radians(),
            },
        }],
        regions: vec![Region {
            id: 1,
            soil: 1,
            points: vec![1, 2, 3, 4, 5, 6],
        }],
        situations: vec![situation(
            1,
            "Long terme",
            SituationKind::Durable,
            "traditional_1_5",
        )],
        ..Model::default()
    }
}

pub fn two_layer_slope() -> Model {
    let mut m = Model {
        title: "Talus bicouche avec nappe et surcharge".into(),
        points: pts(&[
            (0.0, 5.0),
            (10.0, 5.0),
            (30.0, -3.0),
            (45.0, -3.0),
            (45.0, 0.0),
            (30.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (0.0, -10.0),
            (45.0, -10.0),
        ]),
        soils: vec![
            Soil {
                id: 1,
                name: "Remblai argileux".into(),
                color: [176, 132, 92],
                gamma: kpa(19.0),
                gamma_sat: Some(kpa(20.0)),
                strength: Strength::MohrCoulomb {
                    c: kpa(8.0),
                    phi: 28f64.to_radians(),
                },
            },
            Soil {
                id: 2,
                name: "Marne altérée".into(),
                color: [120, 128, 140],
                gamma: kpa(20.0),
                gamma_sat: Some(kpa(21.0)),
                strength: Strength::MohrCoulomb {
                    c: kpa(15.0),
                    phi: 24f64.to_radians(),
                },
            },
        ],
        regions: vec![
            Region {
                id: 1,
                soil: 1,
                points: vec![1, 2, 3, 4, 5, 6, 7, 8],
            },
            Region {
                id: 2,
                soil: 2,
                points: vec![9, 10, 4, 3, 2, 1],
            },
        ],
        water_lines: vec![WaterLine {
            id: 1,
            name: "Nappe".into(),
            points: vec![(0.0, 7.0), (10.0, 7.0), (30.0, 0.5), (45.0, 0.5)],
        }],
        ..Model::default()
    };
    let water = Water {
        phreatic: Some(1),
        soils: Vec::new(),
        drawdown: None,
        grid: None,
    };
    let load = Load::Strip {
        x1: 2.0,
        x2: 7.0,
        q1: kpa(20.0),
        q2: kpa(20.0),
        nature: LoadNature::Variable,
    };
    let mut s1 = situation(1, "Durable (AC3)", SituationKind::Durable, "ec7_da3");
    s1.water = water.clone();
    s1.loads = vec![load.clone()];
    let mut s2 = situation(2, "Sismique", SituationKind::Seismic, "seismic_m2");
    s2.water = water;
    s2.loads = vec![load];
    s2.seismic = Some(Seismic { kh: 0.1, kv: 0.05 });
    m.situations = vec![s1, s2];
    m
}

pub fn undrained_cut() -> Model {
    let mut m = Model {
        title: "Déblai dans une argile molle (court terme)".into(),
        points: pts(&[
            (0.0, -10.0),
            (40.0, -10.0),
            (40.0, 0.0),
            (22.0, 0.0),
            (16.0, 6.0),
            (0.0, 6.0),
        ]),
        soils: vec![Soil {
            id: 1,
            name: "Argile molle".into(),
            color: [110, 120, 150],
            gamma: kpa(18.0),
            gamma_sat: None,
            strength: Strength::Undrained {
                cu: kpa(30.0),
                gradient: kpa(1.5),
                z_ref: 6.0,
            },
        }],
        regions: vec![Region {
            id: 1,
            soil: 1,
            points: vec![1, 2, 3, 4, 5, 6],
        }],
        situations: vec![situation(
            1,
            "Court terme (provisoire)",
            SituationKind::Transient,
            "traditional_1_3",
        )],
        ..Model::default()
    };
    m.calculation.methods = vec![Method::Fellenius, Method::Bishop];
    m
}

pub fn nailed_cut() -> Model {
    let face = |z: f64| 20.0 + 3.0 * (8.0 - z) / 8.0;
    let nail = |id: u32, z: f64| Reinforcement::Nail {
        id,
        name: format!("Clou {id}"),
        head: (face(z), z),
        angle: 15f64.to_radians(),
        length: 8.0,
        spacing: 1.5,
        tensile: 150.0e3,
        bond: 80.0e3,
        diameter: 0.1,
    };
    let mut m = Model {
        title: "Déblai cloué".into(),
        points: pts(&[
            (0.0, -10.0),
            (50.0, -10.0),
            (50.0, 0.0),
            (23.0, 0.0),
            (20.0, 8.0),
            (0.0, 8.0),
        ]),
        soils: vec![Soil {
            id: 1,
            name: "Sable limoneux".into(),
            color: [200, 170, 120],
            gamma: kpa(19.0),
            gamma_sat: Some(kpa(20.0)),
            strength: Strength::MohrCoulomb {
                c: kpa(8.0),
                phi: 32f64.to_radians(),
            },
        }],
        regions: vec![Region {
            id: 1,
            soil: 1,
            points: vec![1, 2, 3, 4, 5, 6],
        }],
        reinforcements: vec![nail(1, 7.0), nail(2, 5.0), nail(3, 3.0), nail(4, 1.0)],
        situations: vec![situation(
            1,
            "Long terme",
            SituationKind::Durable,
            "traditional_1_5",
        )],
        ..Model::default()
    };
    m.calculation.methods = vec![Method::Bishop, Method::Spencer, Method::MorgensternPrice];
    m
}

pub fn all() -> Vec<(&'static str, Model)> {
    vec![
        ("Talus homogène 2H/1V (c′, φ′)", homogeneous_slope()),
        (
            "Talus bicouche avec nappe, surcharge et séisme",
            two_layer_slope(),
        ),
        ("Déblai dans une argile molle, court terme", undrained_cut()),
        ("Déblai cloué (Spencer, Morgenstern-Price)", nailed_cut()),
    ]
}
