use crate::model::Factors;

pub fn catalog() -> Vec<(&'static str, Factors)> {
    let set =
        |name: &str, (gc, gphi, gcu): (f64, f64, f64), (gg, gq): (f64, f64), gr, req| Factors {
            name: name.into(),
            gamma_c: gc,
            gamma_phi: gphi,
            gamma_cu: gcu,
            gamma_gamma: 1.0,
            gamma_g: gg,
            gamma_q: gq,
            gamma_r: gr,
            required: req,
            gamma_reinforcement: 1.0,
        };

    let m1 = (1.0, 1.0, 1.0);
    let m2 = (1.25, 1.25, 1.4);

    let a1 = (1.35, 1.5);
    let a2 = (1.0, 1.3);
    vec![
        (
            "traditional_1_3",
            set("Traditionnel FS ≥ 1,3", m1, (1.0, 1.0), 1.0, 1.3),
        ),
        ("traditional_1_5", Factors::default()),
        ("ec7_da1_c1", set("EC7 AC1-C1 (A1+M1+R1)", m1, a1, 1.0, 1.0)),
        ("ec7_da1_c2", set("EC7 AC1-C2 (A2+M2+R1)", m2, a2, 1.0, 1.0)),
        ("ec7_da2", set("EC7 AC2 (A1+M1+R2)", m1, a1, 1.1, 1.0)),
        ("ec7_da3", set("EC7 AC3 (A2+M2+R3)", m2, a2, 1.0, 1.0)),
        (
            "da3_model_1_1",
            set("AC3 + γR;d 1,1 (ouvrage courant)", m2, a2, 1.1, 1.0),
        ),
        (
            "da3_model_1_2",
            set("AC3 + γR;d 1,2 (ouvrage sensible)", m2, a2, 1.2, 1.0),
        ),
        ("seismic_m2", set("Sismique (M2)", m2, (1.0, 1.0), 1.0, 1.0)),
    ]
}

pub fn by_key(key: &str) -> Option<Factors> {
    catalog()
        .into_iter()
        .find(|(k, _)| *k == key)
        .map(|(_, f)| f)
}
