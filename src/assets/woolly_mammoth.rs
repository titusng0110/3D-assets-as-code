//! A low-poly woolly mammoth with a layered coat and curled ivory tusks.
use blender::mathutils::geometry::interpolate_bezier;
use pipeline::prelude::*;
use std::f32::consts::{PI, TAU};
// Stations along Y, facing -Y. Heights and widths are measured in metres.
const BODY: &[[f32; 4]] = &[
    [-1.48, 0.54, 2.08, 3.56],
    [-1.26, 0.95, 1.69, 4.06],
    [-1.06, 1.12, 1.47, 4.37],
    [-0.9, 1.2, 1.41, 4.51],
    [-0.69, 1.26, 1.35, 4.56],
    [-0.46, 1.3, 1.29, 4.51],
    [-0.14, 1.32, 1.24, 4.38],
    [0.28, 1.31, 1.22, 4.18],
    [0.77, 1.25, 1.26, 3.91],
    [1.28, 1.05, 1.42, 3.56],
    [1.66, 0.81, 1.59, 3.22],
    [1.93, 0.5, 1.88, 2.99],
    [2.04, 0.2, 2.13, 2.79],
];

const HEAD: &[[f32; 4]] = &[
    [-2.5, 0.31, 2.46, 3.13],
    [-2.38, 0.5, 2.35, 3.51],
    [-2.17, 0.67, 2.26, 3.76],
    [-1.91, 0.75, 2.22, 3.84],
    [-1.61, 0.69, 2.31, 3.79],
    [-1.31, 0.53, 2.58, 3.54],
    [-1.03, 0.49, 2.68, 3.48],
];

const COAT: usize = 0;
const OCHRE: usize = 1;
const RUSSET: usize = 2;
const SHADOW: usize = 3;
const HIDE: usize = 4;
const CREASE: usize = 5;
const EAR: usize = 6;
const NAIL: usize = 7;
const IVORY: usize = 8;
const SCLERA: usize = 9;
const IRIS: usize = 10;
const PUPIL: usize = 11;
const BODY_STATIONS: [&[usize]; 5] = [
    &[],
    &[],
    &[],
    &[0, 1, 3, 4, 6, 8, 10, 12],
    &[0, 1, 4, 7, 10, 12],
];
const HEAD_STATIONS: [&[usize]; 5] = [&[], &[], &[], &[0, 1, 2, 3, 4, 6], &[0, 2, 3, 6]];
const LEG_STATIONS: [&[usize]; 5] = [
    &[],
    &[],
    &[0, 1, 3, 4, 6, 7, 8, 10],
    &[0, 1, 4, 6, 8, 10],
    &[0, 1, 5, 10],
];
const TRUNK_STATIONS: [&[usize]; 5] = [
    &[],
    &[],
    &[],
    &[0, 1, 2, 4, 6, 7, 8, 9, 11, 12],
    &[0, 1, 3, 6, 8, 10, 12],
];
const TUSK_STATIONS: [&[usize]; 5] = [
    &[],
    &[],
    &[],
    &[0, 1, 2, 4, 6, 7, 8, 10, 11, 12],
    &[0, 2, 4, 6, 8, 10, 12],
];
const LOCK_EDGES: &[[f32; 3]] = &[
    [0.0, -0.35, -0.05],
    [0.22, -0.46, 0.006],
    [0.46, -0.37, 0.016],
    [0.74, -0.2, 0.03],
    [0.96, -0.047, 0.044],
    [1.0, 0.059, 0.051],
    [0.95, 0.145, 0.046],
    [0.67, 0.25, 0.028],
    [0.32, 0.43, 0.006],
    [0.0, 0.35, -0.05],
];

const CLUMP_OUTLINE: &[[f32; 3]] = &[
    [0.0, -0.32, -0.046],
    [0.18, -0.49, -0.012],
    [0.49, -0.47, 0.023],
    [0.73, -0.36, 0.037],
    [0.96, -0.2, 0.061],
    [0.85, -0.095, 0.037],
    [0.99, 0.015, 0.061],
    [1.0, 0.13, 0.066],
    [0.89, 0.27, 0.051],
    [0.57, 0.45, 0.03],
    [0.25, 0.43, 0.001],
    [0.0, 0.32, -0.046],
];

const TRUNK: &[[f32; 4]] = &[
    [0.0, -2.27, 2.83, 0.357],
    [0.0, -2.53, 2.67, 0.371],
    [0.021, -2.68, 2.46, 0.342],
    [0.045, -2.78, 2.2, 0.316],
    [0.068, -2.84, 1.91, 0.281],
    [0.087, -2.89, 1.61, 0.246],
    [0.113, -2.97, 1.31, 0.216],
    [0.14, -3.06, 1.06, 0.186],
    [0.162, -3.15, 0.84, 0.167],
    [0.173, -3.23, 0.64, 0.155],
    [0.17, -3.237, 0.49, 0.147],
    [0.158, -3.207, 0.42, 0.133],
    [0.145, -3.176, 0.377, 0.117],
];
const TUSKS: &[[f32; 4]] = &[
    [0.45, -2.1, 2.53, 0.223],
    [0.59, -2.34, 2.32, 0.251],
    [0.81, -2.67, 2.09, 0.232],
    [1.05, -3.03, 1.89, 0.205],
    [1.28, -3.43, 1.81, 0.178],
    [1.49, -3.81, 1.84, 0.15],
    [1.64, -4.1, 1.96, 0.123],
    [1.74, -4.32, 2.14, 0.097],
    [1.77, -4.47, 2.34, 0.076],
    [1.74, -4.57, 2.54, 0.055],
    [1.66, -4.6, 2.72, 0.036],
    [1.56, -4.6, 2.85, 0.014],
    [1.52, -4.588, 2.9, 0.003],
];

const BODY_SIDES: [usize; 5] = [22, 18, 14, 10, 8];
const LEG_SIDES: [usize; 5] = [18, 14, 10, 8, 6];

fn select_stations<T: Copy>(profile: &[T], indices: &[usize]) -> Vec<T> {
    if indices.is_empty() {
        profile.to_vec()
    } else {
        indices.iter().map(|&i| profile[i]).collect()
    }
}

fn head_placement() -> Mat4 {
    let pivot = Vec3::new(0., -1.88, 2.52);
    Mat4::from_translation(pivot + Vec3::new(0., -0.14, 0.025))
        * Mat4::from_scale(Vec3::new(1.21, 1.02, 1.42))
        * Mat4::from_translation(-pivot)
}

fn body_length(y: f32) -> f32 {
    let chest = BODY[0][0];
    chest + (y - chest) * 1.18
}

fn body_point(profile: &[[f32; 4]], sides: usize, y: f32, heading: f32, lift: f32) -> Result<Vec3> {
    let p = sample_profile(profile, y)?;
    let (width, low, high) = (p[0], p[1], p[2]);
    let (up, x) = polygon_direction(heading, sides)?;
    Ok(Vec3::new(
        x * (width + lift),
        y,
        (high + low) * 0.5 + up * ((high - low) * 0.5 + lift),
    ))
}

fn leg_point(profile: &[[f32; 5]], sides: usize, heading: f32, z: f32, lift: f32) -> Result<Vec3> {
    let p = sample_profile(profile, z)?;
    let (dy, dx) = polygon_direction(heading, sides)?;
    Ok(Vec3::new(
        p[0] + dx * (p[2] + lift),
        p[1] + dy * (p[3] + lift),
        z,
    ))
}

type Sample<'a> = &'a dyn Fn(f32, f32, f32) -> Result<Vec3>;

fn add_torso(
    mesh: &mut BMesh,
    profile: &[[f32; 4]],
    sample: Sample,
    bands: &[usize],
    sides: usize,
) -> Result<()> {
    let mut rings = Vec::new();
    for &[y, _, _, _] in profile {
        let mut ring = Vec::new();
        for i in 0..sides {
            ring.push(
                mesh.verts
                    .new(sample(y, TAU * i as f32 / sides as f32, 0.)?),
            );
        }
        rings.push(ring);
    }
    let (_, walls, _) = close_loft(mesh, &rings, COAT, None, None, true)?;
    for row in walls {
        for (i, f) in row.into_iter().enumerate() {
            mesh.faces[f].material_index = bands[i * bands.len() / sides];
        }
    }
    Ok(())
}

fn fur_faces(
    mesh: &mut BMesh,
    outline: &[Vec3],
    keel: Vec3,
    underside: Vec3,
    color: usize,
) -> Result<()> {
    let rim: Vec<_> = outline.iter().map(|&p| mesh.verts.new(p)).collect();
    let top = mesh.verts.new(keel);
    let bottom = mesh.verts.new(underside);
    for (i, &a) in rim.iter().enumerate() {
        let b = rim[(i + 1) % rim.len()];
        for (vertices, mat) in [([a, b, top], color), ([b, a, bottom], SHADOW)] {
            let f = mesh.faces_mut().new(&vertices)?;
            mesh.faces[f].material_index = mat;
            mesh.faces[f].smooth = true;
        }
    }
    Ok(())
}

fn flowing_lock(
    mesh: &mut BMesh,
    root: Vec3,
    tip: Vec3,
    width: f32,
    normal: Vec3,
    color: usize,
) -> Result<()> {
    let normal = normal.normalize();
    let across = (tip - root).cross(normal).normalize();
    let outline: Vec<_> = LOCK_EDGES
        .iter()
        .map(|&[down, edge, lift]| {
            root.lerp(tip, down) + across * (width * edge) + normal * (0.65 * lift)
        })
        .collect();
    let middle = root.lerp(tip, 0.45);
    fur_faces(
        mesh,
        &outline,
        middle + normal * 0.054,
        middle - normal * 0.046,
        color,
    )
}

#[allow(clippy::too_many_arguments)]
fn pelt_clump(
    mesh: &mut BMesh,
    sample: Sample,
    rng: &mut Random,
    across: f32,
    start: f32,
    width: f32,
    length: f32,
    drift: f32,
    color: usize,
    layer_lift: f32,
    rim: &[usize],
) -> Result<()> {
    let curl = rng.uniform(-0.26, 0.26) * width;
    let flip = rng.choice(&[-1., 1.]);
    let taper = rng.uniform(-0.19, 0.19);
    let loft = rng.uniform(0.050, 0.083);
    // Keep all random draws even at levels that omit this clump.
    if rim.is_empty() {
        return Ok(());
    }

    // Parametric unwrap follows the lock through bends, with separate UVs at seams.
    let uv = mesh.loops.layers.uv.verify();
    let point = |mesh: &mut BMesh, [down, edge, rise]: [f32; 3]| -> Result<(usize, Vec2)> {
        let lateral = across + width * flip * edge + drift * down + curl * (PI * down).sin();
        let drop = length * down * (1. + taper * edge * down);
        let stacking = layer_lift * (down * 4.).min(1.);
        let vert = mesh
            .verts
            .new(sample(lateral, start + drop, rise + stacking)?);
        Ok((
            vert,
            Vec2::new(across + edge * width.min(0.48), -start - length * down),
        ))
    };
    let mut shell = Vec::new();
    for &i in rim {
        shell.push(point(mesh, CLUMP_OUTLINE[i])?);
    }
    let top = point(mesh, [0.44, 0., loft + 0.006])?;
    let bottom = point(mesh, [0.45, 0., -0.051])?;
    for (i, &a) in shell.iter().enumerate() {
        let b = shell[(i + 1) % shell.len()];
        for (tri, mat) in [([a, b, top], color), ([a, bottom, b], SHADOW)] {
            let f = mesh.faces_mut().new(&tri.map(|(id, _)| id))?;
            mesh.faces[f].material_index = mat;
            mesh.faces[f].smooth = true;
            for (&corner, (_, coord)) in mesh.faces[f].loops.iter().zip(tri) {
                mesh.loops[corner][uv].uv = coord;
            }
        }
    }
    Ok(())
}

// Overlap locks along staggered root lines. Lower levels keep fewer roots
// while widening the surviving clumps to preserve the silhouette.
#[allow(clippy::too_many_arguments)]
fn lay_clumps(
    mesh: &mut BMesh,
    rng: &mut Random,
    sample: Sample,
    lod: usize,
    span: [f32; 2],
    starts: &[f32],
    widths: [f32; 2],
    lengths: [f32; 2],
    flow: [f32; 2],
    jitter: f32,
    colors: &[usize],
) -> Result<()> {
    let full = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
    let mid = &[0, 2, 4, 6, 7, 9, 10, 11];
    let reduced = &[0, 2, 4, 6, 8, 10];
    for (layer, &start) in starts.iter().enumerate() {
        let mut across = span[0] + rng.uniform(0., widths[0] * 0.50);
        let mut index = 0;
        while across < span[1] {
            let width = rng.uniform(widths[0], widths[1]);
            let (rim, scale): (&[usize], f32) = match lod {
                0 => (full, 1.),
                1 if layer > 0 && (layer + index) % 3 == 0 => (&[], 1.),
                1 => (mid, 1.13),
                2 => (
                    if (index + layer) % 2 == 0 {
                        reduced
                    } else {
                        &[]
                    },
                    1.24,
                ),
                _ => {
                    let hem = layer == 0 || layer == starts.len() - 2;
                    let interval = if starts.len() > 3 { 2 } else { 4 };
                    (
                        if hem && (index + layer) % interval == 0 {
                            reduced
                        } else {
                            &[]
                        },
                        1.43,
                    )
                }
            };
            let root = start + rng.uniform(-jitter, jitter);
            let length = rng.uniform(lengths[0], lengths[1]);
            let drift = rng.uniform(flow[0], flow[1]);
            let color = rng.choice(colors);
            pelt_clump(
                mesh,
                sample,
                rng,
                across,
                root,
                width * scale,
                length,
                drift,
                color,
                0.018 * layer as f32,
                rim,
            )?;
            across += width * rng.uniform(0.56, 0.87);
            index += 1;
        }
    }
    Ok(())
}

fn add_coat(mesh: &mut BMesh, rng: &mut Random, lod: usize) -> Result<()> {
    let sides = BODY_SIDES[lod];
    let mut profile = select_stations(BODY, BODY_STATIONS[lod]);
    if lod >= 3 {
        for p in &mut profile {
            p[2] -= 0.14 * p[1];
            p[1] *= 1.035;
        }
    }
    let torso_surface = |y: f32, heading: f32, lift: f32| -> Result<Vec3> {
        let mut point = body_point(&profile, sides, y, heading, lift)?;
        point.y = body_length(y);
        if lod >= 3 {
            let fringe = (-heading.cos()).max(0.) * heading.sin().abs();
            point.z -=
                0.20 * fringe * (0.5 + 0.5 * (TAU * (y + 0.12 * heading.sin()) / 0.63).cos());
        }
        Ok(point)
    };
    add_torso(
        mesh,
        &profile,
        &torso_surface,
        &[
            OCHRE, COAT, COAT, COAT, SHADOW, SHADOW, SHADOW, SHADOW, SHADOW, SHADOW, COAT, COAT,
            COAT, OCHRE,
        ],
        sides,
    )?;
    if lod == 4 {
        return Ok(());
    }
    for side in [-1., 1.] {
        let surface = |y: f32, heading: f32, lift: f32| -> Result<Vec3> {
            // The skirt hangs under gravity instead of curling under the belly.
            let sample = torso_surface(y, side * heading.min(2.02), lift)?;
            let hem = (heading - 2.02).max(0.);
            Ok(sample + Vec3::new(-side * 0.24 * hem, 0., -1.39 * hem))
        };
        let (front, back) = if lod <= 1 {
            (-1.18, 1.70)
        } else {
            (-1.12, 1.62)
        };
        lay_clumps(
            mesh,
            rng,
            &surface,
            lod,
            [front, -0.34],
            &[1.70, 1.28, 0.83, 0.43, 0.055],
            [0.21, 0.43],
            [0.57, 1.05],
            [-0.11, 0.16],
            0.137,
            &[COAT, COAT, COAT, OCHRE, RUSSET, SHADOW],
        )?;
        lay_clumps(
            mesh,
            rng,
            &surface,
            lod,
            [-0.53, 1.13],
            &[1.72, 1.28, 0.81, 0.42, 0.095],
            [0.24, 0.46],
            [0.53, 0.99],
            [0.045, 0.20],
            0.157,
            &[COAT, COAT, OCHRE, OCHRE, SHADOW],
        )?;
        lay_clumps(
            mesh,
            rng,
            &surface,
            lod,
            [0.97, back],
            &[1.60, 1.17, 0.77, 0.32, 0.06],
            [0.18, 0.35],
            [0.46, 0.83],
            [0.01, 0.15],
            0.126,
            &[COAT, COAT, COAT, OCHRE, SHADOW],
        )?;
    }
    Ok(())
}

fn leg_profile(side: f32, rear: bool) -> [[f32; 5]; 11] {
    let shift = 0.14 * side + if rear { body_length(1.28) } else { -0.98 };
    let outer = if rear { 0.69 } else { 0.75 };
    // Z, lateral offset, fore and hind offsets, width, depth.
    #[allow(clippy::approx_constant)] // 318 mm leg radius
    let shape: [[f32; 6]; 11] = [
        [0., 0., 0., 0., 0.280, 0.340],
        [0.13, 0., 0.015, 0.015, 0.354, 0.392],
        [0.23, 0.016, 0.043, 0.043, 0.341, 0.372],
        [0.36, 0.028, 0.065, 0.065, 0.312, 0.322],
        [0.65, 0.057, 0.070, 0.14, 0.268, 0.278],
        [0.81, 0.050, 0.026, 0.054, 0.281, 0.305],
        [0.99, 0.026, -0.015, -0.09, 0.318, 0.350],
        [1.35, 0.004, 0.010, -0.20, 0.400, 0.480],
        [1.8, -0.035, 0.080, -0.18, 0.490, 0.555],
        [2.17, -0.12, 0.099, -0.11, 0.472, 0.535],
        [2.48, -0.20, 0.155, -0.02, 0.322, 0.382],
    ];
    shape.map(|[z, x, front, back, width, depth]| {
        let rise = (z - 0.68).max(0.);
        [
            z,
            side * (outer + x),
            shift + if rear { back } else { front },
            width * (1. + rise * if rear { 0.081 } else { 0.117 }),
            depth * (1. + rise * if rear { 0.073 } else { 0.115 }),
        ]
    })
}

fn add_legs(mesh: &mut BMesh, rng: &mut Random, lod: usize) -> Result<()> {
    let sides = LEG_SIDES[lod];
    for rear in [false, true] {
        for side in [-1., 1.] {
            let profile = select_stations(&leg_profile(side, rear), LEG_STATIONS[lod]);
            let mut rings = Vec::new();
            for station in &profile {
                let mut ring = Vec::new();
                for i in 0..sides {
                    ring.push(mesh.verts.new(leg_point(
                        &profile,
                        sides,
                        TAU * i as f32 / sides as f32,
                        station[0],
                        0.,
                    )?));
                }
                ring.reverse();
                rings.push(ring);
            }
            let (_, walls, _) = close_loft(mesh, &rings, COAT, Some(HIDE), None, true)?;
            for &f in &walls[0] {
                mesh.faces[f].material_index = HIDE;
            }
            if lod < 3 {
                for direction in [-0.56, 0., 0.56] {
                    let angle = PI + direction;
                    let nail = leg_point(&profile, sides, angle, 0.115, 0.008)?;
                    add_ellipsoid(
                        mesh,
                        nail,
                        Vec3::new(0.083, 0.102, 0.046),
                        NAIL,
                        Vec3::new(angle.sin(), angle.cos(), 0.08),
                        Vec3::Z,
                        if lod == 0 { 2 } else { 1 },
                        true,
                    )?;
                }
            }
            if lod == 4 {
                continue;
            }
            let seam = rng.uniform(-0.30, 0.27);
            let surface = |heading: f32, down: f32, lift: f32| {
                leg_point(&profile, sides, heading, -down, lift)
            };
            lay_clumps(
                mesh,
                rng,
                &surface,
                lod,
                [seam, seam + TAU - 0.26],
                &[-1.05, -1.54, -2.04],
                [0.68, 1.24],
                [0.49, 0.865],
                [-0.26, 0.25],
                0.113,
                &[COAT, COAT, COAT, OCHRE, SHADOW],
            )?;
        }
    }
    Ok(())
}

fn add_ear(mesh: &mut BMesh, side: f32, lod: usize) -> Result<()> {
    let rim = [
        [0.58, -1.68, 3.36],
        [0.83, -1.62, 3.41],
        [1.01, -1.53, 3.28],
        [1., -1.55, 3.04],
        [0.88, -1.62, 2.87],
        [0.67, -1.76, 2.92],
    ]
    .map(|[x, y, z]| Vec3::new(side * x, y, z));
    let center = Vec3::new(side * 0.81, -1.72, 3.15);
    let rear = center + Vec3::Y * 0.125;
    if lod == 4 {
        return fur_faces(mesh, &[0, 1, 3, 4].map(|i| rim[i]), center, rear, EAR);
    }
    let outside = rim.map(|p| mesh.verts.new(p));
    let inside = rim.map(|p| mesh.verts.new(p.lerp(center, 0.26)));
    for f in bridge_rings(mesh, &outside, &inside)? {
        mesh.faces[f].material_index = COAT;
    }
    let tip = mesh.verts.new(center);
    let back = mesh.verts.new(rear);
    for i in 0..inside.len() {
        let j = (i + 1) % inside.len();
        let face = mesh.faces_mut().new(&[inside[i], inside[j], tip])?;
        mesh.faces[face].material_index = EAR;
        let face = mesh.faces_mut().new(&[outside[i], back, outside[j]])?;
        mesh.faces[face].material_index = SHADOW;
    }
    Ok(())
}

fn add_eye(mesh: &mut BMesh, side: f32, lod: usize) -> Result<()> {
    let center = Vec3::new(side * 0.625, -2.184, 3.235);
    let outward = Vec3::new(side * 0.80, -0.59, 0.07).normalize();
    let glance = Vec3::new(-side * 0.035, -0.04, 0.006);
    let across = Vec3::new(side * 0.59, 0.80, 0.).normalize();
    if lod == 4 {
        let eye = center + outward * 0.075;
        let up = Vec3::Z * 0.071;
        return fur_faces(
            mesh,
            &[eye - across * 0.12, eye + up, eye + across * 0.12, eye - up],
            eye + outward * 0.025,
            center - outward * 0.035,
            PUPIL,
        );
    }
    let subdivisions = if lod <= 1 { 2 } else { 1 };
    let iris = center + outward * 0.072 + glance;
    let parts = [
        (center, [0.181, 0.105, 0.070], CREASE),
        (center + outward * 0.042, [0.136, 0.070, 0.042], SCLERA),
        (iris, [0.078, 0.062, 0.025], IRIS),
        (iris + outward * 0.019, [0.054, 0.047, 0.014], PUPIL),
        (
            iris + outward * 0.033 + Vec3::new(0., -0.019, 0.023),
            [0.019, 0.018, 0.010],
            SCLERA,
        ),
    ];
    for (i, (point, radii, mat)) in parts.into_iter().enumerate() {
        if (lod >= 3 && matches!(mat, CREASE | IRIS)) || (lod > 1 && i == 4) {
            continue;
        }
        add_ellipsoid(
            mesh,
            point,
            radii.into(),
            mat,
            outward,
            Vec3::Z,
            subdivisions,
            false,
        )?;
    }
    if lod == 3 {
        let ridge = center + outward * 0.078 + Vec3::Z * 0.075;
        let up = Vec3::Z * 0.058;
        return fur_faces(
            mesh,
            &[
                ridge - across * 0.17 - up * 0.4,
                ridge + up,
                ridge + across * 0.18 + up * 0.5,
                ridge - up,
            ],
            ridge + outward * 0.036,
            ridge - outward * 0.065,
            COAT,
        );
    }
    let brow = [
        [-0.19, 0.002, 0.073],
        [-0.068, 0.045, 0.090],
        [0.064, 0.045, 0.115],
        [0.188, -0.007, 0.123],
    ]
    .map(|[x, depth, height]| center + across * x + outward * depth + Vec3::Z * height);
    add_tube(
        mesh,
        &brow,
        &[0.045, 0.067, 0.076, 0.048],
        8,
        COAT,
        None,
        None,
        0.,
        false,
    )?;
    Ok(())
}

fn add_head(mesh: &mut BMesh, rng: &mut Random, lod: usize) -> Result<()> {
    let start = mesh.verts.len();
    let profile = select_stations(HEAD, HEAD_STATIONS[lod]);
    let sides = BODY_SIDES[lod];
    let sample = |y, heading, lift| body_point(&profile, sides, y, heading, lift);
    add_torso(
        mesh,
        &profile,
        &sample,
        &[
            OCHRE, COAT, COAT, COAT, COAT, SHADOW, SHADOW, SHADOW, SHADOW, COAT, COAT, COAT, COAT,
            OCHRE,
        ],
        sides,
    )?;
    for side in [-1., 1.] {
        add_ear(mesh, side, lod)?;
        add_eye(mesh, side, lod)?;
        if lod >= 3 {
            continue;
        }
        for (x, y, z, color) in [
            (0.46, -1.48, 3.38, OCHRE),
            (0.46, -1.29, 3.30, COAT),
            (0.42, -1.11, 3.22, COAT),
        ] {
            flowing_lock(
                mesh,
                Vec3::new(side * x, y, z),
                Vec3::new(side * (x + 0.1), y + 0.12, z - 0.72),
                0.19,
                Vec3::new(side, 0., 0.17),
                color,
            )?;
        }
        let cheek = [
            ([0.48, -1.38, 3.09], [0.70, -1.50, 2.01]),
            ([0.72, -1.59, 3.09], [0.91, -1.73, 2.29]),
            ([0.68, -1.79, 3.00], [0.84, -1.89, 2.20]),
            ([0.66, -1.72, 2.95], [0.76, -1.83, 2.03]),
            ([0.55, -2.10, 3.02], [0.69, -2.19, 2.32]),
            ([0.43, -2.29, 2.84], [0.51, -2.44, 2.28]),
            ([0.28, -2.42, 2.98], [0.34, -2.56, 2.46]),
        ];
        let reflect = Vec3::new(side, 1., 1.);
        for (i, (root, tip)) in cheek.into_iter().enumerate() {
            flowing_lock(
                mesh,
                Vec3::from(root) * reflect,
                Vec3::from(tip) * reflect,
                rng.uniform(0.186, 0.26),
                Vec3::new(side * 0.8, -0.6, 0.05),
                [COAT, OCHRE, SHADOW][i % 3],
            )?;
        }
        flowing_lock(
            mesh,
            Vec3::new(side * 0.49, -2.164, 3.52),
            Vec3::new(side * 0.79, -2.075, 3.343),
            0.22,
            Vec3::new(side * 0.76, -0.64, 0.09),
            COAT,
        )?;
        for (i, color) in [OCHRE, RUSSET, COAT, OCHRE].into_iter().enumerate() {
            let t = i as f32;
            let x = 0.14 + t * 0.17;
            let root = Vec3::new(side * (x - 0.05), -1.94 + t * 0.045, 3.83 - t * 0.079);
            let tip = Vec3::new(side * (x + 0.034), -2.50 + t * 0.089, 3.27 + t * 0.061);
            flowing_lock(
                mesh,
                root,
                tip,
                0.20,
                Vec3::new(side * 0.42, -0.89, 0.25),
                color,
            )?;
        }
    }
    if lod < 3 {
        flowing_lock(
            mesh,
            Vec3::new(0.12, -1.83, 3.86),
            Vec3::new(-0.16, -2.51, 3.30),
            0.23,
            Vec3::new(0., -0.77, 0.64),
            RUSSET,
        )?;
    }
    let selection: Vec<_> = (start..mesh.verts.len()).collect();
    transform_vertices(mesh, &selection, head_placement())?;
    Ok(())
}

// Blend head placement into the roots, leaving each tip free to follow its path.
fn fit_to_head(profile: &[[f32; 4]], weights: &[f32]) -> (Vec<Vec3>, Vec<f32>) {
    let matrix = head_placement();
    profile
        .iter()
        .enumerate()
        .map(|(i, &[x, y, z, radius])| {
            let weight = weights.get(i).copied().unwrap_or(0.);
            let p = Vec3::new(x, y, z);
            (
                p.lerp(matrix.transform_point3(p), weight),
                radius * (1. + 0.14 * weight),
            )
        })
        .unzip()
}

fn sample_sweep(path: &[Vec3], radii: &[f32], steps: usize) -> Result<(Vec<Vec3>, Vec<f32>)> {
    let mut points = Vec::new();
    let mut widths = Vec::new();
    let last = path.len() - 1;
    for i in 0..last {
        let start = path[i];
        let end = path[i + 1];
        let h1 = start + (end - path[i.saturating_sub(1)]) / 6.;
        let h2 = end - (path[(i + 2).min(last)] - start) / 6.;
        let arc = interpolate_bezier(start, h1, h2, end, steps + 1)?;
        points.extend_from_slice(&arc[..steps]);
        widths.extend(
            (0..steps).map(|j| radii[i] + (radii[i + 1] - radii[i]) * j as f32 / steps as f32),
        );
    }
    points.push(path[last]);
    widths.push(radii[last]);
    Ok((points, widths))
}

fn add_trunk(mesh: &mut BMesh, lod: usize) -> Result<()> {
    let (mut path, mut radii) = fit_to_head(TRUNK, &[1., 1., 0.83, 0.62, 0.38, 0.15]);
    let root = path[0];
    for p in &mut path {
        p.y = root.y + (p.y - root.y) * 1.08;
        p.z = root.z + (p.z - root.z) * 1.08;
    }
    for r in &mut radii {
        *r *= 1.11;
    }
    let stations = TRUNK_STATIONS[lod];
    let steps = [3, 2, 1, 1, 1][lod];
    let (path, radii) = sample_sweep(
        &select_stations(&path, stations),
        &select_stations(&radii, stations),
        steps,
    )?;
    let sides = [24, 18, 14, 10, 6][lod];
    let rings = add_tube(mesh, &path, &radii, sides, HIDE, None, None, 0., true)?;
    if lod >= 3 {
        return Ok(());
    }

    // Folds narrow toward the tip, following the front of successive rings.
    let folds = [
        (2, 0, 5),
        (3, 0, 5),
        (4, 0, 4),
        (4, 2, 4),
        (5, 1, 4),
        (6, 0, 3),
        (7, 0, 3),
        (8, 1, 3),
        (10, 0, 2),
    ];
    for (station, step, width) in folds.into_iter().step_by(lod + 1) {
        let i = station * steps + step.min(steps - 1);
        let width = ((width as f32 * sides as f32 / 24.).round_ties_even() as i32).max(1);
        let front = (0..sides)
            .min_by(|&a, &b| {
                mesh.verts[rings[i][a]]
                    .co
                    .y
                    .total_cmp(&mesh.verts[rings[i][b]].co.y)
            })
            .unwrap();
        let mut points = Vec::new();
        let mut thickness = Vec::new();
        for j in -width..=width {
            let k = (front as i32 + j).rem_euclid(sides as i32) as usize;
            let point = mesh.verts[rings[i][k]].co.lerp(
                mesh.verts[rings[i + 1][k]].co,
                0.32 * (j as f32 / width as f32).powi(2),
            );
            points.push(path[i].lerp(point, 1.005));
            thickness.push(if j.abs() == width { 0.004 } else { 0.009 });
        }
        add_tube(mesh, &points, &thickness, 6, CREASE, None, None, 0., true)?;
    }
    let last = path.len() - 1;
    let outward = (path[last] - path[last - 1]).normalize();
    for x in [-0.046, 0.046] {
        let position = path[last] + Vec3::X * x + outward * 0.005;
        add_ellipsoid(
            mesh,
            position,
            Vec3::new(0.030, 0.040, 0.010),
            CREASE,
            outward,
            Vec3::Z,
            3 - lod,
            true,
        )?;
    }
    Ok(())
}

fn add_tusks(mesh: &mut BMesh, lod: usize) -> Result<()> {
    for side in [-1., 1.] {
        let mirrored: Vec<_> = TUSKS
            .iter()
            .enumerate()
            .map(|(i, &[x, y, z, r])| {
                let asymmetry = (i as f32 / (TUSKS.len() - 1) as f32).powi(2) * side;
                [side * x, y + 0.056 * asymmetry, z + 0.067 * asymmetry, r]
            })
            .collect();
        let (mut path, radii) = fit_to_head(&mirrored, &[1., 0.90, 0.65, 0.37, 0.13]);
        let root = path[0];
        for p in &mut path {
            p.y = root.y + (p.y - root.y) * 1.15;
            p.z = root.z + (p.z - root.z) * 1.04;
        }
        let stations = TUSK_STATIONS[lod];
        let (path, radii) = sample_sweep(
            &select_stations(&path, stations),
            &select_stations(&radii, stations),
            [3, 2, 2, 1, 1][lod],
        )?;
        add_tube(
            mesh,
            &path,
            &radii,
            [18, 14, 10, 8, 5][lod],
            IVORY,
            None,
            None,
            0.,
            true,
        )?;
    }
    Ok(())
}

fn add_tail(mesh: &mut BMesh, lod: usize) -> Result<()> {
    let path = [
        [0., 1.92, 2.6],
        [-0.075, 2.16, 2.44],
        [-0.16, 2.31, 2.16],
        [-0.20, 2.38, 1.91],
    ]
    .map(|[x, y, z]| Vec3::new(x, body_length(y), z));
    let indices: &[usize] = if lod == 4 { &[0, 1, 3] } else { &[] };
    let (path, radii) = sample_sweep(
        &select_stations(&path, indices),
        &select_stations(&[0.125, 0.106, 0.076, 0.056], indices),
        if lod <= 1 { 2 } else { 1 },
    )?;
    add_tube(
        mesh,
        &path,
        &radii,
        [12, 8, 7, 6, 4][lod],
        COAT,
        None,
        None,
        0.,
        true,
    )?;
    if lod < 3 {
        for offset in [-0.073, 0., 0.072] {
            flowing_lock(
                mesh,
                Vec3::new(-0.19 + offset, body_length(2.353), 2.10),
                Vec3::new(
                    -0.27 + 1.28 * offset,
                    body_length(2.49),
                    1.62 + offset.abs(),
                ),
                0.145,
                Vec3::Y,
                SHADOW,
            )?;
        }
    }
    Ok(())
}

pub fn create(options: impl Into<crate::BuildOptions>) -> Result<Asset> {
    let crate::BuildOptions { lod, bake_ao } = options.into();
    if lod > 4 {
        return Err(format!("Woolly mammoth: unsupported LOD {lod}"));
    }
    let lod = lod as usize;
    let palette = [
        ("Umber coat", "895739", 0.94),
        ("Ochre wool", "A97046", 0.95),
        ("Russet guard hairs", "BC8057", 0.93),
        ("Dark underwool", "593528", 0.96),
        ("Trunk and feet", "775344", 0.84),
        ("Skin creases", "402922", 0.88),
        ("Inner ear", "986549", 0.89),
        ("Toenails", "8F7564", 0.81),
        ("Ivory tusks", "DFCCA6", 0.59),
        ("Eye white and glint", "FFF1CE", 0.38),
        ("Amber iris", "AF6829", 0.47),
        ("Pupil", "201616", 0.29),
    ];
    let mut materials = Vec::new();
    for (i, (label, color, roughness)) in palette.into_iter().enumerate() {
        let surface = match i {
            COAT | OCHRE | RUSSET | SHADOW => Some("wool"),
            HIDE | EAR => Some("hide"),
            _ => None,
        };
        materials.push(pbr_material(
            label,
            color,
            MaterialArgs {
                roughness,
                surface,
                ..Default::default()
            },
        )?);
    }
    let mut mesh = bmesh::new();
    let mut rng = Random::new(42);
    mesh.loops.layers.uv.verify();
    add_coat(&mut mesh, &mut rng, lod)?;
    add_legs(&mut mesh, &mut rng, lod)?;
    add_head(&mut mesh, &mut rng, lod)?;
    add_trunk(&mut mesh, lod)?;
    add_tusks(&mut mesh, lod)?;
    add_tail(&mut mesh, lod)?;
    if lod >= 2 {
        for f in mesh.faces.iter_mut() {
            f.material_index = match f.material_index {
                RUSSET | OCHRE if lod >= 3 => COAT,
                RUSSET => OCHRE,
                NAIL => HIDE,
                EAR => COAT,
                CREASE if lod >= 3 => HIDE,
                IRIS if lod >= 3 => PUPIL,
                other => other,
            };
        }
    }
    let mammoth = mesh_object("Woolly mammoth", &mut mesh, &materials, None, true)?;
    let mut objects = vec![mammoth];
    bake_detail(
        &mut objects,
        0.21,
        DetailArgs {
            bake_ao,
            samples: 16,
            strength: 0.36,
            ..Default::default()
        },
        &[],
    )?;
    Ok(Asset { objects })
}

// Polygon tallies per material from the Blender 5.3.1 recipe at 6dba84d904e6.
// These catch changes to seeded detail placement that a triangle budget misses.
#[test]
fn levels_match_blender_geometry_and_material_counts() -> Result<()> {
    for (lod, vertices, triangles, per_material) in [
        (
            0,
            9360,
            17360,
            [
                2722, 838, 138, 4400, 942, 1214, 12, 960, 1300, 320, 160, 160,
            ],
        ),
        (
            1,
            5488,
            9884,
            [1746, 490, 86, 2456, 494, 498, 12, 240, 676, 320, 160, 160],
        ),
        (
            2,
            3192,
            5584,
            [1015, 376, 0, 1424, 454, 170, 0, 0, 484, 40, 40, 40],
        ),
        (
            3,
            1080,
            1900,
            [486, 0, 0, 406, 128, 0, 0, 0, 148, 40, 0, 40],
        ),
        (4, 324, 592, [114, 0, 0, 40, 66, 0, 0, 0, 64, 0, 0, 8]),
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
