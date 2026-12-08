use slope::{
    FsMap, Method, MethodResult, Model, SliceResult, SurfaceGeometry, SurfaceResult, Trial,
};

use super::view::{circle_ground_ends, ground_surface, polyline_z};

pub fn synthetic_result(model: &Model) -> MethodResult {
    let ground = ground_surface(model);
    let (xc, zc): (f64, f64) = (16.0, 18.0);
    let (entry, exit) = ((30.0, 15.0), (10.0, 5.0));
    let r = (entry.0 - xc).hypot(entry.1 - zc);
    let base = |x: f64| zc - (r * r - (x - xc) * (x - xc)).max(0.0).sqrt();
    let n = 14;
    let slices = (0..n)
        .map(|i| {
            let xl = exit.0 + (entry.0 - exit.0) * i as f64 / n as f64;
            let xr = exit.0 + (entry.0 - exit.0) * (i + 1) as f64 / n as f64;
            let (bl, br) = (base(xl), base(xr));
            let top = |x: f64| polyline_z(&ground, x).unwrap_or(0.0);
            SliceResult {
                x_left: xl,
                x_right: xr,
                z_top_left: top(xl),
                z_top_right: top(xr),
                z_base_left: bl,
                z_base_right: br,
                alpha: (br - bl).atan2(xr - xl),
                base_length: ((xr - xl).powi(2) + (br - bl).powi(2)).sqrt(),
                weight: 0.0,
                load: 0.0,
                u: 0.0,
                c: 0.0,
                phi: 0.0,
                soil: 1,
                normal: 0.0,
                shear: 0.0,
                interslice_e: 0.0,
                interslice_x: 0.0,
            }
        })
        .collect();
    let fs_min = 1.32;
    let xs: Vec<f64> = (0..9).map(|i| 10.0 + 2.0 * i as f64).collect();
    let zs: Vec<f64> = (0..6).map(|i| 18.0 + 2.0 * i as f64).collect();
    let bowl = |ix: usize, iz: usize| {
        let (dx, dz) = (ix as f64 - 3.0, iz as f64);
        fs_min + 0.035 * (dx * dx + dz * dz)
    };
    let mut fs = Vec::new();
    for iz in 0..zs.len() {
        for ix in 0..xs.len() {
            fs.push((!(ix == 8 && iz == 5)).then(|| bowl(ix, iz)));
        }
    }
    let mut trials = Vec::new();
    for (iz, z) in zs.iter().enumerate().take(3) {
        for (ix, x) in xs.iter().enumerate() {
            let rr = ((x - exit.0).powi(2) + (z - exit.1).powi(2)).sqrt();
            if circle_ground_ends(&ground, (*x, *z), rr).is_some() {
                trials.push(Trial {
                    surface: SurfaceGeometry::Circle {
                        xc: *x,
                        zc: *z,
                        r: rr,
                    },
                    fs: Some(bowl(ix, iz) + 0.05),
                });
            }
        }
    }
    let n_valid = trials.len() as u32;
    MethodResult {
        method: Method::Bishop,
        fs: Some(fs_min),
        required: 1.5,
        critical: Some(SurfaceResult {
            surface: SurfaceGeometry::Circle { xc, zc, r },
            entry,
            exit,
            fs: fs_min,
            fs_raw: fs_min,
            iterations: 0,
            lambda: None,
            slices,
            reinforcements: Vec::new(),
            weight: 0.0,
            area: 0.0,
            tension_crack: None,
            drawdown: None,
            perturbation: None,
        }),
        trials,
        fs_map: Some(FsMap { xs, zs, fs }),
        n_valid,
        n_failed: 0,
    }
}
