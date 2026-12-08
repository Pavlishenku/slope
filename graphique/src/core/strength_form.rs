use slope::strength::{anisotropic, Envelope};
use slope::{Model, Soil, Strength};

use super::commands::{Command, Item};
use super::display::DisplayList;
use super::format::Unit;
use super::i18n::{tr, trf, Key, Lang};
use super::palette::{BLUE, ORANGE, YELLOW};
use super::plot::{line_plot, Curve, PlotSpec};
use super::tables::{format_plain, parse_choice, parse_si, CellError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Law {
    MohrCoulomb,
    Undrained,
    PowerLaw,
    HoekBrown,
    Anisotropic,
    AnisotropicTable,
}

impl Law {
    pub const ALL: [Law; 6] = [
        Law::MohrCoulomb,
        Law::Undrained,
        Law::PowerLaw,
        Law::HoekBrown,
        Law::Anisotropic,
        Law::AnisotropicTable,
    ];

    pub fn of(s: &Strength) -> Law {
        match s {
            Strength::MohrCoulomb { .. } => Law::MohrCoulomb,
            Strength::Undrained { .. } => Law::Undrained,
            Strength::PowerLaw { .. } => Law::PowerLaw,
            Strength::HoekBrown { .. } => Law::HoekBrown,
            Strength::Anisotropic { .. } => Law::Anisotropic,
            Strength::AnisotropicTable { .. } => Law::AnisotropicTable,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                Law::MohrCoulomb => Key::SoilMohrCoulomb,
                Law::Undrained => Key::SoilUndrained,
                Law::PowerLaw => Key::SoilPowerLaw,
                Law::HoekBrown => Key::SoilHoekBrown,
                Law::Anisotropic => Key::SoilAnisotropic,
                Law::AnisotropicTable => Key::SoilAnisotropicTable,
            },
        )
    }
}

pub fn law_choices(lang: Lang) -> Vec<String> {
    Law::ALL.iter().map(|l| l.label(lang).to_string()).collect()
}

pub fn summary(s: &Strength, lang: Lang) -> String {
    let q = |v: f64, u: Unit| super::format::format_quantity(v, u, lang);
    let n = |v: f64| format_plain(v, lang);
    let undrained = |text: String, u: bool| {
        if u {
            trf(lang, Key::LawSummaryUndrained, &[&text])
        } else {
            text
        }
    };
    match s {
        Strength::MohrCoulomb { c, phi } => format!(
            "c′ = {}, φ′ = {}",
            q(*c, Unit::Pressure),
            q(*phi, Unit::Angle)
        ),
        Strength::Undrained { cu, .. } => format!("cu = {}", q(*cu, Unit::Pressure)),
        Strength::PowerLaw { a, b, t, .. } => {
            trf(lang, Key::LawSummaryPower, &[&n(*a), &n(*b), &n(*t)])
        }
        Strength::HoekBrown {
            sigma_ci,
            gsi,
            mi,
            d,
        } => trf(
            lang,
            Key::LawSummaryHb,
            &[&n(sigma_ci * MPA), &n(*gsi), &n(*mi), &n(*d)],
        ),
        Strength::Anisotropic {
            c_h,
            c_v,
            phi_h,
            phi_v,
            undrained: u,
        } => undrained(
            trf(
                lang,
                Key::LawSummaryAniso,
                &[
                    &q(*c_h, Unit::Pressure),
                    &q(*c_v, Unit::Pressure),
                    &q(*phi_h, Unit::Angle),
                    &q(*phi_v, Unit::Angle),
                ],
            ),
            *u,
        ),
        Strength::AnisotropicTable {
            points,
            undrained: u,
        } => undrained(
            trf(lang, Key::LawSummaryTable, &[&points.len().to_string()]),
            *u,
        ),
    }
}

fn carried(s: &Strength) -> (f64, f64, bool) {
    match s {
        Strength::MohrCoulomb { c, phi } => (*c, *phi, false),
        Strength::Undrained { cu, .. } => (*cu, 0.0, true),
        Strength::Anisotropic {
            c_h,
            phi_h,
            undrained,
            ..
        } => (*c_h, *phi_h, *undrained),
        Strength::AnisotropicTable { points, undrained } => points
            .iter()
            .find(|p| p.0 == 0.0)
            .or(points.first())
            .map_or((10.0e3, 30f64.to_radians(), *undrained), |p| {
                (p.1, p.2, *undrained)
            }),
        _ => (5.0e3, 30f64.to_radians(), false),
    }
}

pub fn with_law(s: &Strength, law: Law) -> Strength {
    if Law::of(s) == law {
        return s.clone();
    }
    let (c, phi, undrained) = carried(s);
    match law {
        Law::MohrCoulomb => Strength::MohrCoulomb {
            c,
            phi: if undrained { 0.0 } else { phi },
        },
        Law::Undrained => Strength::Undrained {
            cu: if c > 0.0 { c } else { 20.0e3 },
            gradient: 0.0,
            z_ref: 0.0,
        },
        Law::PowerLaw => Strength::PowerLaw {
            a: 0.8,
            b: 0.85,
            t: 0.0,
            pa: slope::ATMOSPHERIC,
        },
        Law::HoekBrown => Strength::HoekBrown {
            sigma_ci: 10.0e6,
            gsi: 50.0,
            mi: 10.0,
            d: 0.0,
        },
        Law::Anisotropic => Strength::Anisotropic {
            c_h: c,
            c_v: c,
            phi_h: if undrained { 0.0 } else { phi },
            phi_v: if undrained { 0.0 } else { phi },
            undrained,
        },
        Law::AnisotropicTable => {
            let p = if undrained { 0.0 } else { phi };
            let r = 90f64.to_radians();
            Strength::AnisotropicTable {
                points: vec![(-r, c, p), (0.0, c, p), (r, c, p)],
                undrained,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    C,
    Phi,
    Cu,
    CuGradient,
    ZRef,
    A,
    B,
    T,
    Pa,
    SigmaCi,
    Gsi,
    Mi,
    D,
    CH,
    CV,
    PhiH,
    PhiV,

    Undrained,

    Points,
}

const MPA: f64 = 1e-6;
const KPA_M: f64 = 1e-3;

impl Field {
    fn unit(self) -> Unit {
        match self {
            Field::C | Field::Cu | Field::Pa | Field::CH | Field::CV => Unit::Pressure,
            Field::Phi | Field::PhiH | Field::PhiV => Unit::Angle,
            Field::ZRef => Unit::Length,
            _ => Unit::None,
        }
    }

    pub fn label(self, lang: Lang) -> String {
        let (k, unit) = match self {
            Field::C => (Key::ColC, "kPa"),
            Field::Phi => (Key::ColPhi, "°"),
            Field::Cu => (Key::ColCu, "kPa"),
            Field::CuGradient => (Key::FieldCuGradient, ""),
            Field::ZRef => (Key::FieldZRef, "m"),
            Field::A => (Key::LawA, ""),
            Field::B => (Key::LawB, ""),
            Field::T => (Key::LawT, ""),
            Field::Pa => (Key::LawPa, "kPa"),
            Field::SigmaCi => (Key::LawSigmaCi, "MPa"),
            Field::Gsi => (Key::LawGsi, ""),
            Field::Mi => (Key::LawMi, ""),
            Field::D => (Key::LawD, ""),
            Field::CH => (Key::LawCh, "kPa"),
            Field::CV => (Key::LawCv, "kPa"),
            Field::PhiH => (Key::LawPhiH, "°"),
            Field::PhiV => (Key::LawPhiV, "°"),
            Field::Undrained => (Key::LawUndrained, ""),
            Field::Points => (Key::LawPoints, ""),
        };
        let name = tr(lang, k);
        if unit.is_empty() {
            name.to_string()
        } else {
            format!("{name} [{unit}]")
        }
    }

    pub fn is_choice(self) -> bool {
        self == Field::Undrained
    }
}

pub fn fields(s: &Strength) -> Vec<Field> {
    use Field::*;
    match s {
        Strength::MohrCoulomb { .. } => vec![C, Phi],
        Strength::Undrained { .. } => vec![Cu, CuGradient, ZRef],
        Strength::PowerLaw { .. } => vec![A, B, T, Pa],
        Strength::HoekBrown { .. } => vec![SigmaCi, Gsi, Mi, D],
        Strength::Anisotropic { .. } => vec![Undrained, CH, CV, PhiH, PhiV],
        Strength::AnisotropicTable { .. } => vec![Undrained, Points],
    }
}

pub fn undrained_choices(lang: Lang) -> Vec<String> {
    vec![
        tr(lang, Key::NoteNo).to_string(),
        tr(lang, Key::NoteYes).to_string(),
    ]
}

fn plain(v: f64, lang: Lang) -> String {
    format_plain(v, lang)
}

pub fn text(s: &Strength, f: Field, lang: Lang) -> String {
    let d = |v: f64| plain(f.unit().to_display(v), lang);
    match (f, s) {
        (Field::C, Strength::MohrCoulomb { c, .. }) => d(*c),
        (Field::Phi, Strength::MohrCoulomb { phi, .. }) => d(*phi),
        (Field::Cu, Strength::Undrained { cu, .. }) => d(*cu),
        (Field::CuGradient, Strength::Undrained { gradient, .. }) => plain(gradient * KPA_M, lang),
        (Field::ZRef, Strength::Undrained { z_ref, .. }) => d(*z_ref),
        (Field::A, Strength::PowerLaw { a, .. }) => d(*a),
        (Field::B, Strength::PowerLaw { b, .. }) => d(*b),
        (Field::T, Strength::PowerLaw { t, .. }) => d(*t),
        (Field::Pa, Strength::PowerLaw { pa, .. }) => d(*pa),
        (Field::SigmaCi, Strength::HoekBrown { sigma_ci, .. }) => plain(sigma_ci * MPA, lang),
        (Field::Gsi, Strength::HoekBrown { gsi, .. }) => d(*gsi),
        (Field::Mi, Strength::HoekBrown { mi, .. }) => d(*mi),
        (Field::D, Strength::HoekBrown { d: dd, .. }) => d(*dd),
        (Field::CH, Strength::Anisotropic { c_h, .. }) => d(*c_h),
        (Field::CV, Strength::Anisotropic { c_v, .. }) => d(*c_v),
        (Field::PhiH, Strength::Anisotropic { phi_h, .. }) => d(*phi_h),
        (Field::PhiV, Strength::Anisotropic { phi_v, .. }) => d(*phi_v),
        (
            Field::Undrained,
            Strength::Anisotropic { undrained, .. } | Strength::AnisotropicTable { undrained, .. },
        ) => undrained_choices(lang)[usize::from(*undrained)].clone(),
        (Field::Points, Strength::AnisotropicTable { points, .. }) => points
            .iter()
            .map(|(a, c, p)| {
                format!(
                    "{}:{}:{}",
                    plain(a.to_degrees(), lang),
                    plain(c * 1e-3, lang),
                    plain(p.to_degrees(), lang)
                )
            })
            .collect::<Vec<_>>()
            .join(" ; "),
        _ => super::tables::NOT_APPLICABLE.to_string(),
    }
}

pub fn parse_points(text: &str) -> Result<Vec<(f64, f64, f64)>, CellError> {
    let bad = || CellError::NotANumber(text.trim().to_string());
    text.split(';')
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let v: Vec<&str> = p.split(':').collect();
            if v.len() != 3 {
                return Err(bad());
            }
            Ok((
                parse_si(v[0], Unit::Angle)?,
                parse_si(v[1], Unit::Pressure)?,
                parse_si(v[2], Unit::Angle)?,
            ))
        })
        .collect()
}

pub fn edited(s: &Strength, f: Field, text: &str, lang: Lang) -> Result<Strength, CellError> {
    let mut out = s.clone();
    let num = || parse_si(text, f.unit());
    let raw = || parse_si(text, Unit::None);
    match (f, &mut out) {
        (Field::C, Strength::MohrCoulomb { c, .. }) => *c = num()?,
        (Field::Phi, Strength::MohrCoulomb { phi, .. }) => *phi = num()?,
        (Field::Cu, Strength::Undrained { cu, .. }) => *cu = num()?,
        (Field::CuGradient, Strength::Undrained { gradient, .. }) => *gradient = raw()? / KPA_M,
        (Field::ZRef, Strength::Undrained { z_ref, .. }) => *z_ref = num()?,
        (Field::A, Strength::PowerLaw { a, .. }) => *a = num()?,
        (Field::B, Strength::PowerLaw { b, .. }) => *b = num()?,
        (Field::T, Strength::PowerLaw { t, .. }) => *t = num()?,
        (Field::Pa, Strength::PowerLaw { pa, .. }) => *pa = num()?,
        (Field::SigmaCi, Strength::HoekBrown { sigma_ci, .. }) => *sigma_ci = raw()? / MPA,
        (Field::Gsi, Strength::HoekBrown { gsi, .. }) => *gsi = num()?,
        (Field::Mi, Strength::HoekBrown { mi, .. }) => *mi = num()?,
        (Field::D, Strength::HoekBrown { d, .. }) => *d = num()?,
        (Field::CH, Strength::Anisotropic { c_h, .. }) => *c_h = num()?,
        (Field::CV, Strength::Anisotropic { c_v, .. }) => *c_v = num()?,
        (Field::PhiH, Strength::Anisotropic { phi_h, .. }) => *phi_h = num()?,
        (Field::PhiV, Strength::Anisotropic { phi_v, .. }) => *phi_v = num()?,
        (
            Field::Undrained,
            Strength::Anisotropic { undrained, .. } | Strength::AnisotropicTable { undrained, .. },
        ) => {
            *undrained = parse_choice(text, &undrained_choices(lang))
                .ok_or_else(|| CellError::UnknownChoice(text.trim().into()))?
                == 1
        }
        (Field::Points, Strength::AnisotropicTable { points, .. }) => *points = parse_points(text)?,
        _ => return Err(CellError::NotApplicable),
    }
    Ok(out)
}

fn soil_command(m: &Model, soil: u32, strength: Strength) -> Option<Command> {
    let mut s = m.soil(soil)?.clone();
    s.strength = strength;
    Command::set(m, Item::Soil(s))
}

pub fn set_law(m: &Model, soil: u32, law: Law) -> Option<Command> {
    let s = &m.soil(soil)?.strength;
    soil_command(m, soil, with_law(s, law))
}

pub fn set_field(
    m: &Model,
    soil: u32,
    f: Field,
    text: &str,
    lang: Lang,
) -> Result<Option<Command>, CellError> {
    let s = &m.soil(soil).ok_or(CellError::NotApplicable)?.strength;
    Ok(soil_command(m, soil, edited(s, f, text, lang)?))
}

fn samples(a: f64, b: f64, n: usize) -> impl Iterator<Item = f64> {
    (0..=n).map(move |i| a + (b - a) * i as f64 / n as f64)
}

pub fn strength_plot(soil: &Soil, size: (i32, i32), lang: Lang) -> DisplayList {
    line_plot(&strength_spec(soil, lang), size, lang).0
}

pub fn strength_spec(soil: &Soil, lang: Lang) -> PlotSpec {
    let s = &soil.strength;
    let title = trf(lang, Key::LawPlotTitle, &[&soil.id.to_string(), &soil.name]);
    let mut spec = PlotSpec {
        title,
        y_from_zero: true,
        ..PlotSpec::default()
    };

    let sigma_max = match s {
        Strength::HoekBrown { sigma_ci, .. } => 0.25 * sigma_ci,
        _ => 400.0e3,
    };
    let mpa = matches!(s, Strength::HoekBrown { sigma_ci, .. } if 0.25 * sigma_ci >= 2.0e6);
    let (unit, k) = if mpa { ("MPa", 1e-6) } else { ("kPa", 1e-3) };
    match s {
        Strength::MohrCoulomb { c, phi } => {
            spec.x_label = format!("σ′ [{unit}]");
            spec.y_label = format!("τ [{unit}]");
            spec.curves.push(Curve {
                pts: samples(0.0, sigma_max, 1)
                    .map(|sg| (sg * k, (c + sg * phi.tan()) * k))
                    .collect(),
                colour: BLUE,
                label: String::new(),
                dash: None,
            });
        }
        Strength::Undrained { cu, .. } => {
            spec.x_label = format!("σ [{unit}]");
            spec.y_label = format!("τ [{unit}]");
            spec.curves.push(Curve {
                pts: vec![(0.0, cu * k), (sigma_max * k, cu * k)],
                colour: BLUE,
                label: String::new(),
                dash: None,
            });
        }
        Strength::PowerLaw { .. } | Strength::HoekBrown { .. } => {
            let Some(e) = Envelope::of(s) else {
                return spec;
            };
            spec.x_label = format!("σ′ [{unit}]");
            spec.y_label = format!("τ [{unit}]");
            let st = e.cutoff().min(0.0);
            spec.curves.push(Curve {
                pts: samples(st, sigma_max, 96)
                    .map(|sg| (sg * k, e.tau_eff(sg) * k))
                    .collect(),
                colour: BLUE,
                label: tr(lang, Key::LawEnvelope).to_string(),
                dash: None,
            });
            if st < 0.0 {
                spec.curves.push(Curve {
                    pts: vec![(st * k, 0.0), (st * k, e.tau_eff(e.floor()) * k)],
                    colour: ORANGE,
                    label: trf(
                        lang,
                        Key::LawCutoff,
                        &[&format!(
                            "{} {unit}",
                            super::format::format_number(st * k, lang)
                        )],
                    ),
                    dash: Some((2, 2)),
                });
            }
        }
        Strength::Anisotropic { .. } | Strength::AnisotropicTable { .. } => {
            spec.x_label = "α [°]".into();
            spec.y_label = tr(lang, Key::LawAnisoAxis).to_string();
            let pts: Vec<(f64, f64, f64)> = samples(-90.0, 90.0, 72)
                .filter_map(|a| {
                    anisotropic(s, a.to_radians()).map(|(c, p)| (a, c * 1e-3, p.to_degrees()))
                })
                .collect();
            spec.curves.push(Curve {
                pts: pts.iter().map(|(a, c, _)| (*a, *c)).collect(),
                colour: BLUE,
                label: tr(lang, Key::LawCAlpha).to_string(),
                dash: None,
            });
            spec.curves.push(Curve {
                pts: pts.iter().map(|(a, _, p)| (*a, *p)).collect(),
                colour: YELLOW,
                label: tr(lang, Key::LawPhiAlpha).to_string(),
                dash: Some((3, 2)),
            });
        }
    }
    spec
}
