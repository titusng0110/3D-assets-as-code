//! Saphira Brightscales, a young sapphire dragon poised to take flight.
use blender::mathutils::geometry::interpolate_bezier;
use pipeline::prelude::*;
use std::f32::consts::{PI, TAU};
// Stations along Y, facing -Y. Heights and widths are measured in metres.
const BODY: &[[f32; 5]] = &[
    [-5.32, 0.0, 0.3, 3.96, 4.68],
    [-5.0, 0.0, 0.44, 3.78, 4.77],
    [-4.55, 0.0, 0.48, 3.33, 4.69],
    [-4.12, 0.0, 0.51, 2.94, 4.51],
    [-3.55, 0.0, 0.56, 2.55, 4.1],
    [-2.95, 0.0, 0.63, 2.18, 3.76],
    [-2.32, 0.0, 0.81, 1.71, 3.57],
    [-1.64, 0.0, 1.01, 1.39, 3.64],
    [-0.9, 0.0, 1.07, 1.35, 3.7],
    [0.0, 0.0, 1.0, 1.44, 3.45],
    [0.88, 0.0, 0.97, 1.52, 3.2],
    [1.64, 0.0, 1.01, 1.5, 3.07],
    [2.29, 0.0, 0.83, 1.56, 2.83],
    [2.87, 0.025, 0.65, 1.61, 2.63],
    [3.58, 0.12, 0.51, 1.43, 2.27],
    [4.45, 0.31, 0.39, 1.11, 1.79],
    [5.44, 0.62, 0.3, 0.78, 1.32],
    [6.45, 1.02, 0.23, 0.54, 0.97],
    [7.48, 1.46, 0.18, 0.44, 0.76],
    [8.43, 1.68, 0.12, 0.46, 0.68],
    [9.2, 1.66, 0.078, 0.57, 0.71],
    [9.83, 1.38, 0.042, 0.71, 0.79],
    [10.42, 0.9, 0.009, 0.88, 0.9],
];

const SKULL: &[[f32; 5]] = &[
    [-6.72, 0.0, 0.026, 4.25, 4.3],
    [-6.61, 0.0, 0.25, 4.18, 4.48],
    [-6.31, 0.0, 0.31, 4.17, 4.51],
    [-5.98, 0.0, 0.34, 4.18, 4.59],
    [-5.68, 0.0, 0.45, 4.14, 4.76],
    [-5.35, 0.0, 0.57, 4.13, 4.92],
    [-5.04, 0.0, 0.54, 4.13, 4.91],
    [-4.82, 0.0, 0.41, 4.17, 4.78],
    [-4.72, 0.0, 0.23, 4.26, 4.67],
];

const JAW: &[[f32; 5]] = &[
    [-6.68, 0.0, 0.1, 4.11, 4.22],
    [-6.52, 0.0, 0.235, 4.0, 4.19],
    [-6.12, 0.0, 0.29, 3.93, 4.16],
    [-5.75, 0.0, 0.34, 3.89, 4.15],
    [-5.38, 0.0, 0.47, 3.91, 4.21],
    [-5.06, 0.0, 0.46, 4.01, 4.26],
    [-4.85, 0.0, 0.24, 4.17, 4.3],
];

// Z, centre X/Y and half width/depth. Feet rest on Z = 0.
const FORELEG: &[[f32; 5]] = &[
    [0.0, 0.86, -2.0, 0.23, 0.34],
    [0.14, 0.87, -1.98, 0.33, 0.49],
    [0.31, 0.88, -1.88, 0.31, 0.44],
    [0.53, 0.91, -1.69, 0.21, 0.28],
    [1.02, 0.97, -1.5, 0.22, 0.25],
    [1.47, 1.02, -1.36, 0.3, 0.31],
    [1.9, 0.98, -1.53, 0.39, 0.45],
    [2.33, 0.81, -1.65, 0.47, 0.53],
    [2.74, 0.61, -1.63, 0.4, 0.51],
    [3.02, 0.47, -1.57, 0.26, 0.38],
];

const HINDLEG: &[[f32; 5]] = &[
    [0.0, 1.02, 1.74, 0.26, 0.36],
    [0.15, 1.02, 1.78, 0.36, 0.5],
    [0.33, 1.05, 1.92, 0.33, 0.43],
    [0.66, 1.11, 2.36, 0.23, 0.29],
    [0.96, 1.17, 2.38, 0.27, 0.31],
    [1.32, 1.24, 2.04, 0.35, 0.41],
    [1.71, 1.25, 1.61, 0.49, 0.59],
    [2.08, 1.09, 1.53, 0.56, 0.7],
    [2.52, 0.88, 1.7, 0.51, 0.68],
    [2.84, 0.65, 1.75, 0.36, 0.51],
    [3.0, 0.51, 1.73, 0.23, 0.34],
];

const SAPPHIRE: usize = 0;
const DORSAL: usize = 1;
const AZURE: usize = 2;
const THROAT: usize = 3;
const SCALE_LIGHT: usize = 4;
const SCALE_DARK: usize = 5;
const MEMBRANE: usize = 6;
const WEB_EDGE: usize = 7;
const BONE: usize = 8;
const CREASE: usize = 9;
const IRIS: usize = 10;
const GLINT: usize = 11;
const SCALE_RIM: &[[f32; 3]] = &[
    [-0.5, -0.24, -0.2],
    [-0.18, -0.53, 0.04],
    [0.24, -0.43, 0.16],
    [0.68, 0.0, 0.24],
    [0.24, 0.43, 0.16],
    [-0.18, 0.53, 0.04],
];

const WING_SHOULDER: Vec3 = Vec3::new(0.62, -1.58, 2.89);
const WING_ELBOW: Vec3 = Vec3::new(2.32, -0.96, 4.41);
const WING_WRIST: Vec3 = Vec3::new(4.55, -2.11, 5.72);
// Tip, two cubic handles, and the radius at the wrist.
const WING_DIGITS: [(Vec3, Vec3, Vec3, f32); 6] = [
    (
        Vec3::new(9.47, -0.51, 5.91),
        Vec3::new(5.95, -2.31, 6.1),
        Vec3::new(8.27, -1.7, 6.09),
        0.16,
    ),
    (
        Vec3::new(9.02, 1.8, 5.06),
        Vec3::new(5.84, -1.72, 5.82),
        Vec3::new(7.96, 0.72, 5.61),
        0.136,
    ),
    (
        Vec3::new(7.19, 3.01, 4.1),
        Vec3::new(5.24, -0.93, 5.49),
        Vec3::new(6.76, 1.89, 4.74),
        0.12,
    ),
    (
        Vec3::new(4.99, 3.69, 3.34),
        Vec3::new(4.63, -0.35, 5.42),
        Vec3::new(5.2, 2.4, 3.92),
        0.103,
    ),
    (
        Vec3::new(2.75, 3.46, 2.69),
        Vec3::new(4.33, -0.29, 5.44),
        Vec3::new(3.5, 2.02, 3.13),
        0.092,
    ),
    (
        Vec3::new(0.76, 1.77, 2.4),
        Vec3::new(3.75, -0.8, 5.24),
        Vec3::new(2.04, 0.39, 3.0),
        0.08,
    ),
];

fn detail_sides(lod: usize) -> usize {
    [9, 0, 6, 5, 3][lod]
}

fn section_point(
    [y, cx, width, low, high]: [f32; 5],
    heading: f32,
    sides: usize,
    lift: f32,
) -> Result<Vec3> {
    let (up, across) = polygon_direction(heading, sides)?;
    Ok(Vec3::new(
        cx + across * (width + lift),
        y,
        (low + high) * 0.5 + up * ((high - low) * 0.5 + lift),
    ))
}

fn add_lengthwise_loft(
    mesh: &mut BMesh,
    profile: &[[f32; 5]],
    sides: usize,
    colors: [usize; 3],
) -> Result<()> {
    let mut rings = Vec::new();
    for &section in profile {
        let mut ring = Vec::new();
        for i in 0..sides {
            ring.push(mesh.verts.new(section_point(
                section,
                TAU * i as f32 / sides as f32,
                sides,
                0.,
            )?));
        }
        rings.push(ring);
    }
    let (_, walls, _) = close_loft(mesh, &rings, colors[1], None, None, true)?;
    for row in walls {
        for (i, f) in row.into_iter().enumerate() {
            let up = (TAU * (i as f32 + 0.5) / sides as f32).cos();
            mesh.faces[f].material_index = if up > 0.65 {
                colors[0]
            } else if up < -0.51 {
                colors[2]
            } else {
                colors[1]
            };
        }
    }
    Ok(())
}

fn curved_point(
    mesh: &mut BMesh,
    root: Vec3,
    tip: Vec3,
    radius: f32,
    sides: usize,
    material: usize,
    curve: Option<Vec3>,
) -> Result<()> {
    if let Some(curve) = curve.filter(|_| sides > 3) {
        let bend = root.lerp(tip, 0.52) + curve;
        add_tube(
            mesh,
            &[root, bend, tip],
            &[radius, 0.55 * radius, 0.025 * radius],
            sides,
            material,
            None,
            None,
            0.,
            true,
        )?;
    } else {
        let axis = tip - root;
        add_lathe(
            mesh,
            &[(0., radius), (axis.length(), 0.)],
            material,
            root,
            axis,
            sides,
            0.,
            true,
            false,
        )?;
    }
    Ok(())
}

// Overlapping shields are closed so that lifted tips have a shaded underside.
#[allow(clippy::too_many_arguments)]
fn add_scale(
    mesh: &mut BMesh,
    sample: impl Fn(f32, f32, f32) -> Result<Vec3>,
    at: f32,
    heading: f32,
    length: f32,
    width: f32,
    rise: f32,
    color: usize,
) -> Result<()> {
    let mut rim = Vec::new();
    for &[down, across, lift] in SCALE_RIM {
        rim.push(mesh.verts.new(sample(
            at + down * length,
            heading + across * width,
            lift * rise,
        )?));
    }
    let crown = mesh.verts.new(sample(at + length * 0.10, heading, rise)?);
    let underside = mesh.verts.new(sample(at, heading, -0.32 * rise)?);
    for (i, &a) in rim.iter().enumerate() {
        let b = rim[(i + 1) % rim.len()];
        for vertices in [[a, crown, b], [a, b, underside]] {
            let f = mesh.faces_mut().new(&vertices)?;
            mesh.faces[f].material_index = color;
        }
    }
    Ok(())
}

fn add_scales(
    mesh: &mut BMesh,
    profile: &[[f32; 5]],
    sides: usize,
    lod: usize,
    head: bool,
) -> Result<()> {
    let mut rng = Random::new(if head { 158 } else { 962 });
    let (mut at, end) = if head { (-6.47, -4.99) } else { (-4.92, 8.73) };
    let mut row = 0;
    let sample = |y, heading, lift| {
        let p = sample_profile(profile, y)?;
        section_point([y, p[0], p[1], p[2], p[3]], heading, sides, lift)
    };
    while at < end {
        let p = sample_profile(profile, at)?;
        let (width, low, high) = (p[1], p[2], p[3]);
        let mut step = if head {
            (0.195 * width).max(0.105)
        } else {
            (0.237 * width).max(0.15)
        };
        step *= if lod != 0 {
            2.60
        } else if head {
            1.
        } else {
            1.23
        };
        let count = ((TAU * (width + (high - low) * 0.5) / (2.15 * step)).round_ties_even()
            as usize)
            .max(8);
        let ring_step = TAU / count as f32;
        for column in 0..count {
            let mut angle = (column as f32 + 0.5 * (row % 2) as f32) * ring_step;
            let up = angle.cos();
            if up < (if head { -0.58 } else { 0.32 })
                || (head && up < 0.36 && -5.79 < at && at < -5.02)
            {
                continue;
            }
            angle += rng.uniform(-0.08, 0.08) * ring_step;
            let up = angle.cos();
            let colors: &[usize] = if up > 0.68 {
                &[DORSAL, DORSAL, SCALE_DARK, SAPPHIRE]
            } else {
                &[SAPPHIRE, SAPPHIRE, AZURE, AZURE, SCALE_LIGHT, SCALE_DARK]
            };
            let relief = if up < -0.18 || lod == 2 { 0.72 } else { 1. };
            add_scale(
                mesh,
                sample,
                at,
                angle,
                step * rng.uniform(0.85, 1.15),
                ring_step * rng.uniform(0.92, 1.07),
                relief * step * rng.uniform(0.065, 0.13),
                rng.choice(colors),
            )?;
        }
        row += 1;
        at += step;
    }
    if !head && lod == 0 {
        for i in 0..13 {
            add_scale(
                mesh,
                sample,
                -4.70 + i as f32 * 0.245,
                PI,
                0.256,
                1.16,
                0.036,
                THROAT,
            )?;
        }
    }
    Ok(())
}

fn add_leg_scales(mesh: &mut BMesh, profile: &[[f32; 5]], sides: usize) -> Result<()> {
    let mut rng = Random::new(264);
    let sample = |z, heading, lift| {
        let p = sample_profile(profile, z)?;
        let (across, forward) = polygon_direction(heading, sides)?;
        Ok(Vec3::new(
            p[0] + across * (p[2] + lift),
            p[1] + forward * (p[3] + lift),
            z,
        ))
    };
    for row in 7..=11 {
        let height = 0.37 + row as f32 * 0.169;
        let p = sample_profile(profile, height)?;
        let count = ((TAU * (p[2] + p[3]) / 0.32).round_ties_even() as usize).max(10);
        let step = TAU / count as f32;
        for col in 0..count {
            let heading = (col as f32 + 0.5 * (row % 2) as f32) * step;
            if heading.cos() >= -0.31 {
                add_scale(
                    mesh,
                    sample,
                    height,
                    heading,
                    0.174,
                    step,
                    0.022,
                    rng.choice(&[SAPPHIRE, SAPPHIRE, AZURE, SCALE_DARK]),
                )?;
            }
        }
    }
    Ok(())
}

fn add_dorsal_spines(mesh: &mut BMesh, profile: &[[f32; 5]], lod: usize) -> Result<()> {
    // The saddle hollow interrupts the row where neck meets shoulders.
    let stations = [
        -4.69, -4.29, -3.84, -3.35, -2.8, -1.55, -0.98, -0.4, 0.19, 0.8, 1.39, 1.99, 2.6, 3.23,
        3.86, 4.49, 5.14, 5.78, 6.42, 7.08, 7.75, 8.4, 9.03, 9.55, 10.02,
    ];
    for y in stations.into_iter().step_by(if lod == 4 { 2 } else { 1 }) {
        let p = sample_profile(profile, y)?;
        let (x, width, high) = (p[0], p[1], p[3]);
        let h = 0.60 * width + 0.065;
        curved_point(
            mesh,
            Vec3::new(x, y, high - 0.08 * width),
            Vec3::new(x, y + 0.49 * h, high + h),
            0.20 * width,
            detail_sides(lod),
            BONE,
            (lod <= 2).then_some(Vec3::new(0., -0.075, 0.06) * width),
        )?;
    }
    Ok(())
}

fn add_head_side(mesh: &mut BMesh, lod: usize) -> Result<()> {
    let sides = detail_sides(lod);
    for (root, tip, radius, color, bend) in [
        (
            [0.24, -6.30, 4.24],
            [0.31, -6.21, 3.90],
            0.082,
            BONE,
            [0.033, -0.051, -0.016],
        ),
        (
            [0.38, -5.03, 4.72],
            [0.65, -4.20, 5.48],
            0.18,
            BONE,
            [0.055, 0.04, 0.085],
        ),
        (
            [0.43, -5.14, 4.35],
            [0.84, -4.58, 4.48],
            0.135,
            DORSAL,
            [0.11, -0.054, 0.03],
        ),
    ] {
        curved_point(
            mesh,
            root.into(),
            tip.into(),
            radius,
            sides,
            color,
            Some(bend.into()),
        )?;
    }
    let eye = Vec3::new(if lod == 4 { 0.350 } else { 0.417 }, -5.68, 4.55);
    let outward = Vec3::new(0.89, -0.41, 0.13).normalize();
    let sub = if lod <= 2 { 2 } else { 1 };
    if lod < 4 {
        add_ellipsoid(
            mesh,
            eye,
            Vec3::new(0.233, 0.130, 0.10),
            CREASE,
            outward,
            Vec3::Z,
            if lod == 0 { 3 } else { sub },
            true,
        )?;
    }
    add_ellipsoid(
        mesh,
        eye + outward * 0.074,
        Vec3::new(0.164, 0.090, 0.058),
        IRIS,
        outward,
        Vec3::Z,
        sub,
        true,
    )?;
    add_ellipsoid(
        mesh,
        eye + outward * 0.130,
        Vec3::new(0.030, 0.080, 0.017),
        CREASE,
        outward,
        Vec3::Z,
        1,
        true,
    )?;
    if lod < 4 {
        let brow = [
            [0.320, -5.92, 4.57],
            [0.443, -5.73, 4.65],
            [0.510, -5.49, 4.69],
            [0.485, -5.24, 4.68],
        ]
        .map(Vec3::from);
        add_tube(
            mesh,
            &brow,
            &[0.038, 0.065, 0.088, 0.042],
            sides,
            SAPPHIRE,
            None,
            None,
            0.,
            true,
        )?;
        add_ellipsoid(
            mesh,
            Vec3::new(0.228, -6.47, 4.431),
            Vec3::new(0.083, 0.039, 0.024),
            CREASE,
            Vec3::new(0.72, -0.33, 0.61),
            Vec3::Z,
            sub,
            true,
        )?;
    }
    if lod <= 2 {
        add_ellipsoid(
            mesh,
            eye + outward * 0.141 + Vec3::new(0., -0.025, 0.038),
            Vec3::new(0.026, 0.023, 0.011),
            GLINT,
            outward,
            Vec3::Y,
            1,
            true,
        )?;
        curved_point(
            mesh,
            Vec3::new(0.46, -5.27, 4.26),
            Vec3::new(0.72, -4.77, 4.19),
            0.094,
            sides,
            SAPPHIRE,
            None,
        )?;
        curved_point(
            mesh,
            Vec3::new(0.28, -5.32, 4.84),
            Vec3::new(0.35, -4.95, 5.08),
            0.086,
            sides,
            BONE,
            None,
        )?;
        for (y, x) in [(-6., 0.32), (-5.85, 0.35), (-5.70, 0.39)] {
            curved_point(
                mesh,
                Vec3::new(x, y, 4.205),
                Vec3::new(x + 0.014, y + 0.05, 4.07),
                0.034,
                sides,
                BONE,
                None,
            )?;
        }
    }
    Ok(())
}

fn add_head(mesh: &mut BMesh, lod: usize) -> Result<()> {
    let sides = [32, 0, 16, 10, 6][lod];
    let skull_short = [0, 1, 3, 4, 5, 6, 8].map(|i| SKULL[i]);
    let jaw_short = [0, 2, 4, 6].map(|i| JAW[i]);
    let skull = if lod < 3 { SKULL } else { &skull_short };
    let jaw = if lod < 3 { JAW } else { &jaw_short };
    add_lengthwise_loft(mesh, skull, sides, [DORSAL, SAPPHIRE, SAPPHIRE])?;
    add_lengthwise_loft(mesh, jaw, sides, [CREASE, AZURE, THROAT])?;
    if lod < 4 {
        let mouth: Vec<_> = jaw
            .iter()
            .map(|&[y, cx, width, _, high]| [y, cx, width * 0.91, high - 0.04, high + 0.095])
            .collect();
        add_lengthwise_loft(mesh, &mouth, sides, [CREASE; 3])?;
    }
    if lod == 0 {
        add_scales(mesh, skull, sides, lod, true)?;
    }
    Ok(())
}

fn add_feet_and_legs(mesh: &mut BMesh, lod: usize) -> Result<()> {
    let sides = [20, 0, 12, 8, 5][lod];
    for (hind, profile) in [(false, FORELEG), (true, HINDLEG)] {
        let indices: &[usize] = match (lod, hind) {
            (4, true) => &[0, 1, 3, 6, 8, 10],
            (4, false) => &[0, 1, 4, 7, 9],
            (3, true) => &[0, 1, 3, 5, 7, 9, 10],
            (3, false) => &[0, 1, 3, 4, 6, 7, 9],
            _ => &[],
        };
        let sections: Vec<_> = if indices.is_empty() {
            profile.to_vec()
        } else {
            indices.iter().map(|&i| profile[i]).collect()
        };
        add_loft(mesh, &sections, sides, SAPPHIRE, None, None, 0., true)?;
        if lod == 0 {
            add_leg_scales(mesh, &sections, sides)?;
        }
        let [_, x, y, width, depth] = profile[1];
        let toes: &[f32] = if lod < 4 {
            &[-1., 0., 1.]
        } else {
            &[-0.65, 0.65]
        };
        for &toe in toes {
            let root = Vec3::new(x + toe * width * 0.68, y - depth * 0.62, 0.16);
            let end = Vec3::new(
                root.x + toe * 0.10,
                y - depth - 0.34 + 0.10 * toe.abs(),
                0.033,
            );
            curved_point(
                mesh,
                root,
                end,
                0.107,
                detail_sides(lod),
                BONE,
                Some(Vec3::new(0., -0.02, 0.06)),
            )?;
            if lod <= 2 {
                add_ellipsoid(
                    mesh,
                    Vec3::new(root.x, root.y + 0.01, 0.17),
                    Vec3::new(0.116, 0.155, 0.115),
                    AZURE,
                    Vec3::Z,
                    Vec3::Y,
                    if lod == 0 { 2 } else { 1 },
                    true,
                )?;
            }
        }
    }
    Ok(())
}
// Every patch shares its radial boundary with the neighbouring digit. The
// scallop is strongest at the trailing margin, dying away toward the wrist.
fn add_wing_patch(
    mesh: &mut BMesh,
    wrist: usize,
    left: &[usize],
    right: &[usize],
    span: usize,
    hollow: f32,
) -> Result<()> {
    let mut previous: Vec<usize> = Vec::new();
    for (k, (&a, &b)) in left.iter().zip(right).enumerate() {
        let reach = (k + 1) as f32 / left.len() as f32;
        let mut row = vec![a];
        for i in 1..span {
            let across = i as f32 / span as f32;
            let bow = (PI * across).sin();
            let mut point = mesh.verts[a].co.lerp(mesh.verts[b].co, across);
            point += (mesh.verts[wrist].co - point) * (hollow * bow * reach.powi(4));
            point.z += 0.115 * bow * (PI * reach).sin();
            row.push(mesh.verts.new(point));
        }
        row.push(b);
        for i in 0..span {
            let f = if previous.is_empty() {
                mesh.faces_mut().new(&[wrist, row[i], row[i + 1]])?
            } else {
                mesh.faces_mut()
                    .new(&[previous[i], row[i], row[i + 1], previous[i + 1]])?
            };
            mesh.faces[f].material_index = if k + 1 == left.len() && span > 3 {
                WEB_EDGE
            } else {
                MEMBRANE
            };
            mesh.faces[f].smooth = true;
        }
        previous = row;
    }
    Ok(())
}

fn add_wing(mesh: &mut BMesh, lod: usize) -> Result<()> {
    let (length, span) = [(12, 10), (0, 0), (6, 6), (4, 4), (2, 3)][lod];
    let sides = detail_sides(lod);
    let wrist = mesh.verts.new(WING_WRIST);
    let mut digits = Vec::new();
    for (tip, h1, h2, width) in WING_DIGITS {
        let points = interpolate_bezier(WING_WRIST, h1, h2, tip, length + 1)?;
        let digit: Vec<_> = points[1..].iter().map(|&p| mesh.verts.new(p)).collect();
        digits.push(digit);
        let radii: Vec<_> = (0..=length)
            .map(|i| width * (1. - 0.95 * (i as f32 / length as f32).powf(0.72)))
            .collect();
        add_tube(mesh, &points, &radii, sides, SAPPHIRE, None, None, 0., true)?;
    }
    for (pair, hollow) in digits.windows(2).zip([0.12, 0.18, 0.19, 0.17, 0.08]) {
        add_wing_patch(mesh, wrist, &pair[0], &pair[1], span, hollow)?;
    }
    let mut arm = vec![
        WING_SHOULDER,
        Vec3::new(1.44, -1.22, 3.68),
        WING_ELBOW,
        WING_WRIST,
    ];
    let mut radii = vec![0.35, 0.28, 0.235, 0.18];
    if lod == 4 {
        arm.remove(1);
        radii.remove(1);
    }
    add_tube(mesh, &arm, &radii, sides, DORSAL, None, None, 0., true)?;

    let mut edge = Vec::new();
    for k in 1..=length {
        let reach = k as f32 / length as f32;
        let point = if reach <= 0.50 {
            WING_WRIST.lerp(WING_ELBOW, reach * 2.)
        } else {
            WING_ELBOW.lerp(WING_SHOULDER, (reach - 0.5) * 2.)
        };
        edge.push(mesh.verts.new(point));
    }
    add_wing_patch(mesh, wrist, &digits[5], &edge, span, 0.)?;

    curved_point(
        mesh,
        WING_WRIST,
        Vec3::new(4.57, -2.62, 6.1),
        0.135,
        sides,
        BONE,
        Some(Vec3::new(0., -0.035, 0.05)),
    )?;
    let talons: &[usize] = match lod {
        4 => &[0],
        3 => &[0, 1, 3],
        _ => &[0, 1, 2, 3, 4],
    };
    for &i in talons {
        let tip = WING_DIGITS[i].0;
        curved_point(
            mesh,
            tip - Vec3::new(0.07, 0.035, 0.),
            tip + Vec3::new(0.18, 0.10, -0.085),
            if i < 2 { 0.055 } else { 0.038 },
            sides,
            BONE,
            Some(Vec3::new(0.018, 0., 0.025)),
        )?;
    }
    Ok(())
}

pub fn create(options: impl Into<crate::BuildOptions>) -> Result<Asset> {
    let crate::BuildOptions { lod, bake_ao } = options.into();
    let indices: &[usize] = match lod {
        0 => &[],
        2 => &[
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 22,
        ],
        3 => &[0, 1, 3, 5, 7, 8, 10, 11, 13, 15, 17, 18, 20, 22],
        4 => &[0, 1, 3, 5, 7, 8, 11, 13, 15, 17, 18, 20, 22],
        _ => return Err(format!("Saphira: unsupported LOD {lod}")),
    };
    let lod = lod as usize;
    let profile: Vec<_> = if lod == 0 {
        BODY.to_vec()
    } else {
        indices.iter().map(|&i| BODY[i]).collect()
    };
    let sides = [40, 0, 20, 12, 6][lod];
    let mut mesh = bmesh::new();

    // Reflect only the paired anatomy. The tail curls off the centreline.
    add_feet_and_legs(&mut mesh, lod)?;
    add_wing(&mut mesh, lod)?;
    add_head_side(&mut mesh, lod)?;
    let faces: Vec<_> = mesh.faces.iter().map(|f| f.id).collect();
    mirror_geometry(&mut mesh, &[], &[], &faces, 'X', 0., true)?;

    add_lengthwise_loft(&mut mesh, &profile, sides, [DORSAL, SAPPHIRE, THROAT])?;
    add_head(&mut mesh, lod)?;
    add_dorsal_spines(&mut mesh, &profile, lod)?;
    if lod <= 2 {
        add_scales(&mut mesh, &profile, sides, lod, false)?;
    }

    let materials = make_materials()?;
    let dragon = mesh_object("Saphira", &mut mesh, &materials, None, false)?;
    let mut objects = vec![dragon];
    bake_detail(
        &mut objects,
        0.19,
        DetailArgs {
            bake_ao,
            samples: 12,
            strength: 0.30,
            ..Default::default()
        },
        &[],
    )?;
    Ok(Asset { objects })
}

fn make_materials() -> Result<Vec<Material>> {
    Ok(vec![
        pbr_material(
            "Sapphire scales",
            "12459C",
            MaterialArgs {
                surface: Some("scales"),
                metallic: 0.13,
                roughness: 0.46,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Deep blue dorsal scales",
            "102F71",
            MaterialArgs {
                surface: Some("scales"),
                metallic: 0.15,
                roughness: 0.45,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Azure flank scales",
            "1B5BA9",
            MaterialArgs {
                surface: Some("scales"),
                metallic: 0.14,
                roughness: 0.44,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Pale blue throat",
            "3979B1",
            MaterialArgs {
                surface: Some("scales"),
                metallic: 0.08,
                roughness: 0.52,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Brilliant scale facets",
            "2172C1",
            MaterialArgs {
                metallic: 0.24,
                roughness: 0.37,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Indigo scale facets",
            "16387D",
            MaterialArgs {
                metallic: 0.16,
                roughness: 0.43,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Blue wing membrane",
            "4B82C5",
            MaterialArgs {
                roughness: 0.48,
                opacity: 0.88,
                double_sided: true,
                surface: Some("membrane"),
                ..Default::default()
            },
        )?,
        pbr_material(
            "Blue wing margin",
            "3769A7",
            MaterialArgs {
                roughness: 0.49,
                opacity: 0.91,
                double_sided: true,
                surface: Some("membrane"),
                ..Default::default()
            },
        )?,
        pbr_material(
            "Polished ivory",
            "E3D8BE",
            MaterialArgs {
                roughness: 0.34,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Mouth, nostrils and pupils",
            "111D39",
            MaterialArgs {
                roughness: 0.42,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Ice-blue irises",
            "76D8F5",
            MaterialArgs {
                metallic: 0.14,
                roughness: 0.24,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Eye catchlight",
            "C6F5FF",
            MaterialArgs {
                roughness: 0.22,
                ..Default::default()
            },
        )?,
    ])
}

// Polygon tallies per material from the Blender 5.3.1 recipe at 6dba84d904e6.
// These catch changes to seeded detail placement that a triangle budget misses.
#[test]
fn levels_match_blender_geometry_and_material_counts() -> Result<()> {
    for (lod, vertices, triangles, per_material) in [
        (
            0,
            14387,
            25034,
            [
                6038, 2566, 2762, 524, 360, 1632, 1320, 120, 1140, 1082, 160, 40,
            ],
        ),
        (
            2,
            4706,
            8436,
            [1522, 712, 446, 156, 48, 300, 360, 72, 798, 482, 160, 40],
        ),
        (
            3,
            1760,
            3120,
            [602, 122, 14, 64, 0, 0, 144, 48, 438, 158, 40, 0],
        ),
        (4, 630, 988, [246, 60, 8, 30, 0, 0, 72, 0, 116, 46, 40, 0]),
    ] {
        let asset = create(lod)?;
        let mesh = &asset.objects[0].data;
        assert_eq!(mesh.vertices.len(), vertices, "LOD{lod}");
        assert_eq!(mesh.loop_triangles.len(), triangles, "LOD{lod}");
        let mut counts = [0usize; 12];
        for face in &mesh.polygons {
            counts[face.material_index] += 1;
        }
        assert_eq!(counts, per_material, "LOD{lod}");
        assert_eq!(mesh.uv_layers[0].len(), mesh.loops.len());
        assert_eq!(mesh.detail.len(), vertices);
    }
    Ok(())
}
