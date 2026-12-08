use slope::{
    default_max_inclination, default_max_kink, Calculation, InterSliceFunction, Method, Model,
    Radii, Search,
};

use super::format::Unit;
use super::i18n::{tr, trf, Key, Lang};
use super::tables::{display, format_pairs, parse_pairs, parse_si, CellError};
use super::view::ground_surface;

pub const METHODS: [Method; 7] = [
    Method::Fellenius,
    Method::FelleniusModified,
    Method::Bishop,
    Method::Janbu,
    Method::Spencer,
    Method::MorgensternPrice,
    Method::Perturbations,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SearchKind {
    Circle,
    Polyline,
    CircleGrid,
    EntryExit,
    NonCircular,

    Random,

    Block,
}

impl SearchKind {
    pub const ALL: [SearchKind; 7] = [
        SearchKind::CircleGrid,
        SearchKind::EntryExit,
        SearchKind::NonCircular,
        SearchKind::Random,
        SearchKind::Block,
        SearchKind::Circle,
        SearchKind::Polyline,
    ];

    pub fn of(s: &Search) -> SearchKind {
        match s {
            Search::Circle { .. } => SearchKind::Circle,
            Search::Polyline { .. } => SearchKind::Polyline,
            Search::CircleGrid { .. } => SearchKind::CircleGrid,
            Search::EntryExit { .. } => SearchKind::EntryExit,
            Search::NonCircular { .. } => SearchKind::NonCircular,
            Search::Random { .. } => SearchKind::Random,
            Search::Block { .. } => SearchKind::Block,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                SearchKind::Circle => Key::SearchCircle,
                SearchKind::Polyline => Key::SearchPolyline,
                SearchKind::CircleGrid => Key::SearchGrid,
                SearchKind::EntryExit => Key::SearchEntryExit,
                SearchKind::NonCircular => Key::SearchNonCircular,
                SearchKind::Random => Key::SearchRandom,
                SearchKind::Block => Key::SearchBlock,
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RadiiKind {
    Auto,
    Tangent,
    Through,
    Range,
}

impl RadiiKind {
    pub const ALL: [RadiiKind; 4] = [
        RadiiKind::Auto,
        RadiiKind::Tangent,
        RadiiKind::Through,
        RadiiKind::Range,
    ];

    pub fn of(r: &Radii) -> RadiiKind {
        match r {
            Radii::Auto { .. } => RadiiKind::Auto,
            Radii::Tangent { .. } => RadiiKind::Tangent,
            Radii::Through { .. } => RadiiKind::Through,
            Radii::Range { .. } => RadiiKind::Range,
        }
    }

    pub fn label(self, lang: Lang) -> &'static str {
        tr(
            lang,
            match self {
                RadiiKind::Auto => Key::RadiiAuto,
                RadiiKind::Tangent => Key::RadiiTangent,
                RadiiKind::Through => Key::RadiiThrough,
                RadiiKind::Range => Key::RadiiRange,
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Field {
    Xc,
    Zc,
    R,
    PolyPoints,
    GridX0,
    GridX1,
    GridNx,
    GridZ0,
    GridZ1,
    GridNz,
    RadiiCount,
    TangentZ1,
    TangentZ2,
    ThroughX,
    ThroughZ,
    RangeR1,
    RangeR2,
    EntryX0,
    EntryX1,
    EntryN,
    ExitX0,
    ExitX1,
    ExitN,
    EntryRadii,
    Vertices,

    Count,

    Optimise,
    Seed,

    MaxInclination,

    MaxKink,

    BasePoints,
    BaseEntryX0,
    BaseEntryX1,
    BaseEntryN,
    BaseExitX0,
    BaseExitX1,
    BaseExitN,
    Slices,
}

impl Field {
    pub fn unit(self) -> Unit {
        use Field::*;
        match self {
            GridNx | GridNz | RadiiCount | EntryN | ExitN | EntryRadii | Vertices | Slices
            | PolyPoints | Count | Optimise | Seed | BasePoints | BaseEntryN | BaseExitN => {
                Unit::None
            }
            MaxInclination | MaxKink => Unit::Angle,
            _ => Unit::Length,
        }
    }

    fn is_count(self) -> bool {
        use Field::*;
        matches!(
            self,
            GridNx
                | GridNz
                | RadiiCount
                | EntryN
                | ExitN
                | EntryRadii
                | Vertices
                | Slices
                | Count
                | BaseEntryN
                | BaseExitN
        )
    }

    pub fn label(self, lang: Lang) -> String {
        use Field::*;
        let k = match self {
            Xc => Key::FieldXc,
            Zc => Key::FieldZc,
            R => Key::FieldR,
            PolyPoints => Key::ColVertices,
            GridX0 => Key::FieldGridX0,
            GridX1 => Key::FieldGridX1,
            GridNx => Key::FieldGridNx,
            GridZ0 => Key::FieldGridZ0,
            GridZ1 => Key::FieldGridZ1,
            GridNz => Key::FieldGridNz,
            RadiiCount => Key::FieldRadiiCount,
            TangentZ1 => Key::FieldTangentZ1,
            TangentZ2 => Key::FieldTangentZ2,
            ThroughX => Key::FieldThroughX,
            ThroughZ => Key::FieldThroughZ,
            RangeR1 => Key::FieldRangeR1,
            RangeR2 => Key::FieldRangeR2,
            EntryX0 => Key::FieldEntryX0,
            EntryX1 => Key::FieldEntryX1,
            EntryN => Key::FieldEntryN,
            ExitX0 => Key::FieldExitX0,
            ExitX1 => Key::FieldExitX1,
            ExitN => Key::FieldExitN,
            EntryRadii => Key::FieldEntryRadii,
            Vertices => Key::FieldVertices,
            Count => Key::FieldCount,
            Optimise => Key::FieldOptimise,
            Seed => Key::FieldSeed,
            MaxInclination => Key::FieldMaxInclination,
            MaxKink => Key::FieldMaxKink,
            BasePoints => Key::FieldBasePoints,
            BaseEntryX0 => Key::FieldBaseEntryX0,
            BaseEntryX1 => Key::FieldBaseEntryX1,
            BaseEntryN => Key::FieldBaseEntryN,
            BaseExitX0 => Key::FieldBaseExitX0,
            BaseExitX1 => Key::FieldBaseExitX1,
            BaseExitN => Key::FieldBaseExitN,
            Slices => Key::FieldSlices,
        };
        let name = tr(lang, k);
        match self.unit().symbol() {
            "" => name.to_string(),
            u => format!("{name} [{u}]"),
        }
    }
}

fn circle_search(s: &Search) -> &Search {
    match s {
        Search::NonCircular { start, .. } => circle_search(start),
        other => other,
    }
}

fn circle_search_mut(s: &mut Search) -> &mut Search {
    match s {
        Search::NonCircular { start, .. } => circle_search_mut(start),
        other => other,
    }
}

pub fn fields(c: &Calculation) -> Vec<Field> {
    use Field::*;
    let mut v = Vec::new();
    if matches!(c.search, Search::NonCircular { .. }) {
        v.push(Vertices);
    }
    match circle_search(&c.search) {
        Search::Circle { .. } => v.extend([Xc, Zc, R]),
        Search::Polyline { .. } => v.push(PolyPoints),
        Search::CircleGrid { radii, .. } => {
            v.extend([GridX0, GridX1, GridNx, GridZ0, GridZ1, GridNz]);
            match radii {
                Radii::Auto { .. } => v.push(RadiiCount),
                Radii::Tangent { .. } => v.extend([TangentZ1, TangentZ2, RadiiCount]),
                Radii::Through { .. } => v.extend([ThroughX, ThroughZ]),
                Radii::Range { .. } => v.extend([RangeR1, RangeR2, RadiiCount]),
            }
        }
        Search::EntryExit { .. } => {
            v.extend([EntryX0, EntryX1, EntryN, ExitX0, ExitX1, ExitN, EntryRadii])
        }
        Search::Random { .. } => v.extend([
            EntryX0,
            EntryX1,
            ExitX0,
            ExitX1,
            Count,
            Vertices,
            Optimise,
            Seed,
            MaxInclination,
            MaxKink,
        ]),
        Search::Block { .. } => v.extend([
            EntryX0,
            EntryX1,
            EntryN,
            ExitX0,
            ExitX1,
            ExitN,
            BasePoints,
            BaseEntryX0,
            BaseEntryX1,
            BaseEntryN,
            BaseExitX0,
            BaseExitX1,
            BaseExitN,
            Optimise,
        ]),
        Search::NonCircular { .. } => {}
    }
    v.push(Slices);
    v
}

pub fn get(c: &Calculation, f: Field, lang: Lang) -> String {
    use Field::*;
    let len = |v: f64| {
        if v.is_finite() {
            display(v, Unit::Length, lang)
        } else {
            String::new()
        }
    };
    let s = circle_search(&c.search);
    match (f, s) {
        (Slices, _) => c.slices.count.to_string(),
        (Vertices, _) => match &c.search {
            Search::NonCircular { vertices, .. } | Search::Random { vertices, .. } => {
                vertices.to_string()
            }
            _ => String::new(),
        },
        (EntryX0, Search::Random { entry, .. }) => len(entry.0),
        (EntryX1, Search::Random { entry, .. }) => len(entry.1),
        (ExitX0, Search::Random { exit, .. }) => len(exit.0),
        (ExitX1, Search::Random { exit, .. }) => len(exit.1),
        (Count, Search::Random { count, .. }) => count.to_string(),
        (Optimise, Search::Random { optimise, .. } | Search::Block { optimise, .. }) => {
            optimise.to_string()
        }
        (Seed, Search::Random { seed, .. }) => seed.to_string(),
        (
            MaxInclination,
            Search::Random {
                max_inclination, ..
            },
        ) => display(*max_inclination, Unit::Angle, lang),
        (MaxKink, Search::Random { max_kink, .. }) => display(*max_kink, Unit::Angle, lang),
        (EntryX0, Search::Block { entry, .. }) => len(entry.0),
        (EntryX1, Search::Block { entry, .. }) => len(entry.1),
        (EntryN, Search::Block { entry, .. }) => entry.2.to_string(),
        (ExitX0, Search::Block { exit, .. }) => len(exit.0),
        (ExitX1, Search::Block { exit, .. }) => len(exit.1),
        (ExitN, Search::Block { exit, .. }) => exit.2.to_string(),
        (BasePoints, Search::Block { base, .. }) => format_pairs(base, lang),
        (BaseEntryX0, Search::Block { base_entry, .. }) => len(base_entry.0),
        (BaseEntryX1, Search::Block { base_entry, .. }) => len(base_entry.1),
        (BaseEntryN, Search::Block { base_entry, .. }) => base_entry.2.to_string(),
        (BaseExitX0, Search::Block { base_exit, .. }) => len(base_exit.0),
        (BaseExitX1, Search::Block { base_exit, .. }) => len(base_exit.1),
        (BaseExitN, Search::Block { base_exit, .. }) => base_exit.2.to_string(),
        (Xc, Search::Circle { xc, .. }) => len(*xc),
        (Zc, Search::Circle { zc, .. }) => len(*zc),
        (R, Search::Circle { r, .. }) => len(*r),
        (PolyPoints, Search::Polyline { points }) => format_pairs(points, lang),
        (GridX0, Search::CircleGrid { x, .. }) => len(x.0),
        (GridX1, Search::CircleGrid { x, .. }) => len(x.1),
        (GridNx, Search::CircleGrid { x, .. }) => x.2.to_string(),
        (GridZ0, Search::CircleGrid { z, .. }) => len(z.0),
        (GridZ1, Search::CircleGrid { z, .. }) => len(z.1),
        (GridNz, Search::CircleGrid { z, .. }) => z.2.to_string(),
        (RadiiCount, Search::CircleGrid { radii, .. }) => match radii {
            Radii::Auto { count } | Radii::Tangent { count, .. } | Radii::Range { count, .. } => {
                count.to_string()
            }
            Radii::Through { .. } => String::new(),
        },
        (
            TangentZ1,
            Search::CircleGrid {
                radii: Radii::Tangent { z1, .. },
                ..
            },
        ) => len(*z1),
        (
            TangentZ2,
            Search::CircleGrid {
                radii: Radii::Tangent { z2, .. },
                ..
            },
        ) => len(*z2),
        (
            ThroughX,
            Search::CircleGrid {
                radii: Radii::Through { x, .. },
                ..
            },
        ) => len(*x),
        (
            ThroughZ,
            Search::CircleGrid {
                radii: Radii::Through { z, .. },
                ..
            },
        ) => len(*z),
        (
            RangeR1,
            Search::CircleGrid {
                radii: Radii::Range { r1, .. },
                ..
            },
        ) => len(*r1),
        (
            RangeR2,
            Search::CircleGrid {
                radii: Radii::Range { r2, .. },
                ..
            },
        ) => len(*r2),
        (EntryX0, Search::EntryExit { entry, .. }) => len(entry.0),
        (EntryX1, Search::EntryExit { entry, .. }) => len(entry.1),
        (EntryN, Search::EntryExit { entry, .. }) => entry.2.to_string(),
        (ExitX0, Search::EntryExit { exit, .. }) => len(exit.0),
        (ExitX1, Search::EntryExit { exit, .. }) => len(exit.1),
        (ExitN, Search::EntryExit { exit, .. }) => exit.2.to_string(),
        (EntryRadii, Search::EntryExit { radii, .. }) => radii.to_string(),
        _ => String::new(),
    }
}

pub fn set(c: &Calculation, f: Field, text: &str) -> Result<Calculation, CellError> {
    use Field::*;
    let mut out = c.clone();
    let count = || -> Result<u32, CellError> {
        text.trim()
            .parse::<u32>()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or_else(|| CellError::NotACount(text.trim().to_string()))
    };
    let len = || parse_si(text, Unit::Length);
    let opt_len = || {
        if text.trim().is_empty() {
            Ok(f64::NAN)
        } else {
            parse_si(text, Unit::Length)
        }
    };
    if f.is_count() && f == Slices {
        out.slices.count = count()?;
        return Ok(out);
    }
    if f == Vertices {
        match &mut out.search {
            Search::NonCircular { vertices, .. } | Search::Random { vertices, .. } => {
                *vertices = count()?
            }
            _ => return Err(CellError::NotApplicable),
        }
        return Ok(out);
    }

    let natural = || -> Result<u64, CellError> {
        text.trim()
            .parse::<u64>()
            .map_err(|_| CellError::NotACount(text.trim().to_string()))
    };
    let angle = || parse_si(text, Unit::Angle);
    match (f, &mut out.search) {
        (EntryX0, Search::Random { entry, .. }) => entry.0 = len()?,
        (EntryX1, Search::Random { entry, .. }) => entry.1 = len()?,
        (ExitX0, Search::Random { exit, .. }) => exit.0 = len()?,
        (ExitX1, Search::Random { exit, .. }) => exit.1 = len()?,
        (Count, Search::Random { count: n, .. }) => *n = count()?,
        (Optimise, Search::Random { optimise, .. } | Search::Block { optimise, .. }) => {
            *optimise = u32::try_from(natural()?)
                .map_err(|_| CellError::NotACount(text.trim().to_string()))?
        }
        (Seed, Search::Random { seed, .. }) => *seed = natural()?,
        (
            MaxInclination,
            Search::Random {
                max_inclination, ..
            },
        ) => *max_inclination = angle()?,
        (MaxKink, Search::Random { max_kink, .. }) => *max_kink = angle()?,
        (EntryX0, Search::Block { entry, .. }) => entry.0 = len()?,
        (EntryX1, Search::Block { entry, .. }) => entry.1 = len()?,
        (EntryN, Search::Block { entry, .. }) => entry.2 = count()?,
        (ExitX0, Search::Block { exit, .. }) => exit.0 = len()?,
        (ExitX1, Search::Block { exit, .. }) => exit.1 = len()?,
        (ExitN, Search::Block { exit, .. }) => exit.2 = count()?,
        (BasePoints, Search::Block { base, .. }) => *base = parse_pairs(text)?,
        (BaseEntryX0, Search::Block { base_entry, .. }) => base_entry.0 = len()?,
        (BaseEntryX1, Search::Block { base_entry, .. }) => base_entry.1 = len()?,
        (BaseEntryN, Search::Block { base_entry, .. }) => base_entry.2 = count()?,
        (BaseExitX0, Search::Block { base_exit, .. }) => base_exit.0 = len()?,
        (BaseExitX1, Search::Block { base_exit, .. }) => base_exit.1 = len()?,
        (BaseExitN, Search::Block { base_exit, .. }) => base_exit.2 = count()?,
        (_, Search::Random { .. } | Search::Block { .. }) => return Err(CellError::NotApplicable),
        _ => {}
    }
    if matches!(out.search, Search::Random { .. } | Search::Block { .. }) {
        return Ok(out);
    }
    let s = circle_search_mut(&mut out.search);
    match (f, s) {
        (Xc, Search::Circle { xc, .. }) => *xc = len()?,
        (Zc, Search::Circle { zc, .. }) => *zc = len()?,
        (R, Search::Circle { r, .. }) => *r = len()?,
        (PolyPoints, Search::Polyline { points }) => *points = parse_pairs(text)?,
        (GridX0, Search::CircleGrid { x, .. }) => x.0 = opt_len()?,
        (GridX1, Search::CircleGrid { x, .. }) => x.1 = opt_len()?,
        (GridNx, Search::CircleGrid { x, .. }) => x.2 = count()?,
        (GridZ0, Search::CircleGrid { z, .. }) => z.0 = opt_len()?,
        (GridZ1, Search::CircleGrid { z, .. }) => z.1 = opt_len()?,
        (GridNz, Search::CircleGrid { z, .. }) => z.2 = count()?,
        (RadiiCount, Search::CircleGrid { radii, .. }) => match radii {
            Radii::Auto { count: n }
            | Radii::Tangent { count: n, .. }
            | Radii::Range { count: n, .. } => *n = count()?,
            Radii::Through { .. } => return Err(CellError::NotApplicable),
        },
        (
            TangentZ1,
            Search::CircleGrid {
                radii: Radii::Tangent { z1, .. },
                ..
            },
        ) => *z1 = len()?,
        (
            TangentZ2,
            Search::CircleGrid {
                radii: Radii::Tangent { z2, .. },
                ..
            },
        ) => *z2 = len()?,
        (
            ThroughX,
            Search::CircleGrid {
                radii: Radii::Through { x, .. },
                ..
            },
        ) => *x = len()?,
        (
            ThroughZ,
            Search::CircleGrid {
                radii: Radii::Through { z, .. },
                ..
            },
        ) => *z = len()?,
        (
            RangeR1,
            Search::CircleGrid {
                radii: Radii::Range { r1, .. },
                ..
            },
        ) => *r1 = len()?,
        (
            RangeR2,
            Search::CircleGrid {
                radii: Radii::Range { r2, .. },
                ..
            },
        ) => *r2 = len()?,
        (EntryX0, Search::EntryExit { entry, .. }) => entry.0 = len()?,
        (EntryX1, Search::EntryExit { entry, .. }) => entry.1 = len()?,
        (EntryN, Search::EntryExit { entry, .. }) => entry.2 = count()?,
        (ExitX0, Search::EntryExit { exit, .. }) => exit.0 = len()?,
        (ExitX1, Search::EntryExit { exit, .. }) => exit.1 = len()?,
        (ExitN, Search::EntryExit { exit, .. }) => exit.2 = count()?,
        (EntryRadii, Search::EntryExit { radii, .. }) => *radii = count()?,
        _ => return Err(CellError::NotApplicable),
    }
    Ok(out)
}

pub fn toggle_method(c: &Calculation, m: Method) -> Calculation {
    let mut out = c.clone();
    if out.methods.contains(&m) {
        out.methods.retain(|x| *x != m);
    } else {
        out.methods.push(m);
        out.methods
            .sort_by_key(|x| METHODS.iter().position(|y| y == x).unwrap_or(9));
    }
    out
}

pub fn refine(c: &Calculation) -> Option<bool> {
    match circle_search(&c.search) {
        Search::CircleGrid { refine, .. } | Search::EntryExit { refine, .. } => Some(*refine),
        _ => None,
    }
}

pub fn set_refine(c: &Calculation, on: bool) -> Calculation {
    let mut out = c.clone();
    if let Search::CircleGrid { refine, .. } | Search::EntryExit { refine, .. } =
        circle_search_mut(&mut out.search)
    {
        *refine = on;
    }
    out
}

pub fn set_function(c: &Calculation, f: InterSliceFunction) -> Calculation {
    let mut out = c.clone();
    out.slices.function = f;
    out
}

pub fn radii_kind(c: &Calculation) -> Option<RadiiKind> {
    match circle_search(&c.search) {
        Search::CircleGrid { radii, .. } => Some(RadiiKind::of(radii)),
        _ => None,
    }
}

pub fn set_radii_kind(c: &Calculation, k: RadiiKind, m: &Model) -> Calculation {
    let mut out = c.clone();
    let (x0, x1, z0, z1) = extent(m);
    if let Search::CircleGrid { radii, .. } = circle_search_mut(&mut out.search) {
        if RadiiKind::of(radii) != k {
            *radii = match k {
                RadiiKind::Auto => Radii::Auto { count: 10 },
                RadiiKind::Tangent => Radii::Tangent {
                    z1: z0,
                    z2: 0.5 * (z0 + z1),
                    count: 5,
                },
                RadiiKind::Through => Radii::Through {
                    x: x0 + 0.25 * (x1 - x0),
                    z: z0 + 0.5 * (z1 - z0),
                },
                RadiiKind::Range => Radii::Range {
                    r1: 0.25 * (x1 - x0),
                    r2: 0.75 * (x1 - x0),
                    count: 10,
                },
            };
        }
    }
    out
}

fn extent(m: &Model) -> (f64, f64, f64, f64) {
    let g = ground_surface(m);
    if g.is_empty() {
        return (0.0, 10.0, 0.0, 10.0);
    }
    let x0 = g.first().map_or(0.0, |p| p.0);
    let x1 = g.last().map_or(10.0, |p| p.0);
    let mut zmin = f64::INFINITY;
    for r in &m.regions {
        for p in m.region_polygon(r).unwrap_or_default() {
            zmin = zmin.min(p.1);
        }
    }
    let zmax = g.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    (x0, x1, zmin.min(zmax), zmax)
}

pub fn set_search_kind(c: &Calculation, k: SearchKind, m: &Model) -> Calculation {
    let mut out = c.clone();
    if SearchKind::of(&c.search) == k {
        return out;
    }
    let (x0, x1, z0, z1) = extent(m);
    let (w, h) = (x1 - x0, (z1 - z0).max(1.0));
    out.search = match k {
        SearchKind::Circle => Search::Circle {
            xc: x0 + 0.5 * w,
            zc: z1 + 0.5 * h,
            r: h,
        },
        SearchKind::Polyline => Search::Polyline {
            points: vec![
                (x0 + 0.2 * w, z1),
                (x0 + 0.5 * w, z0 + 0.4 * h),
                (x0 + 0.8 * w, z1),
            ],
        },
        SearchKind::CircleGrid => match circle_search(&c.search) {
            g @ Search::CircleGrid { .. } => g.clone(),
            _ => Search::default(),
        },
        SearchKind::EntryExit => Search::EntryExit {
            entry: (x0 + 0.6 * w, x0 + 0.9 * w, 5),
            exit: (x0 + 0.1 * w, x0 + 0.4 * w, 5),
            radii: 5,
            refine: true,
        },
        SearchKind::NonCircular => {
            let start = match &c.search {
                s @ (Search::CircleGrid { .. } | Search::EntryExit { .. }) => s.clone(),
                _ => Search::default(),
            };
            Search::NonCircular {
                start: Box::new(start),
                vertices: 8,
            }
        }
        SearchKind::Random => Search::Random {
            entry: (x0 + 0.6 * w, x0 + 0.9 * w),
            exit: (x0 + 0.1 * w, x0 + 0.4 * w),
            count: 1000,
            vertices: 5,
            optimise: 5,
            seed: 1,
            max_inclination: default_max_inclination(),
            max_kink: default_max_kink(),
        },
        SearchKind::Block => {
            let zb = z0 + 0.35 * (z1 - z0);
            Search::Block {
                entry: (x0 + 0.6 * w, x0 + 0.9 * w, 4),
                exit: (x0 + 0.1 * w, x0 + 0.4 * w, 4),
                base: vec![(x0, zb), (x1, zb)],
                base_entry: (x0 + 0.5 * w, x0 + 0.6 * w, 3),
                base_exit: (x0 + 0.4 * w, x0 + 0.5 * w, 3),
                optimise: 3,
            }
        }
    };
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseSource {
    WaterLine(u32),
    RegionTop(u32),
}

pub fn base_sources(m: &Model, lang: Lang) -> Vec<(BaseSource, String)> {
    let mut v: Vec<(BaseSource, String)> = m
        .water_lines
        .iter()
        .map(|w| {
            (
                BaseSource::WaterLine(w.id),
                trf(lang, Key::BaseFromWater, &[&w.id.to_string(), &w.name]),
            )
        })
        .collect();
    for r in &m.regions {
        let soil = m.soil(r.soil).map_or(String::new(), |s| s.name.clone());
        v.push((
            BaseSource::RegionTop(r.id),
            trf(lang, Key::BaseFromRegion, &[&r.id.to_string(), &soil]),
        ));
    }
    v
}

pub fn polygon_top(poly: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    let pick = |better: &dyn Fn((f64, f64), (f64, f64)) -> bool| {
        (0..n).fold(0, |b, i| if better(poly[i], poly[b]) { i } else { b })
    };
    let l = pick(&|p, q| p.0 < q.0 || (p.0 == q.0 && p.1 > q.1));
    let r = pick(&|p, q| p.0 > q.0 || (p.0 == q.0 && p.1 > q.1));
    let chain = |step: usize| -> Vec<(f64, f64)> {
        let mut v = vec![poly[l]];
        let mut i = l;
        while i != r {
            i = (i + step) % n;
            v.push(poly[i]);
        }
        v
    };
    let (a, b) = (chain(1), chain(n - 1));
    let mean = |c: &[(f64, f64)]| c.iter().map(|p| p.1).sum::<f64>() / c.len() as f64;
    let top = if mean(&a) >= mean(&b) { a } else { b };
    let mut out: Vec<(f64, f64)> = Vec::new();
    for p in top {
        if out.last().is_none_or(|q| p.0 > q.0) {
            out.push(p);
        }
    }
    out
}

pub fn set_base_from(c: &Calculation, m: &Model, src: BaseSource) -> Calculation {
    let mut out = c.clone();
    let pts = match src {
        BaseSource::WaterLine(id) => m.water_line(id).map(|w| w.points.clone()),
        BaseSource::RegionTop(id) => m
            .region(id)
            .and_then(|r| m.region_polygon(r))
            .map(|p| polygon_top(&p)),
    };
    if let (Search::Block { base, .. }, Some(p)) = (&mut out.search, pts) {
        if p.len() >= 2 {
            *base = p;
        }
    }
    out
}
