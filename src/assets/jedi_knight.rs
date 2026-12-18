//! A robe-clad knight in a two-handed forward guard, with a separate grip pivot.

use glam::vec3 as v;
use pipeline::prelude::*;
use std::f32::consts::TAU;

const TUNIC: usize = 0;
const LAPEL: usize = 1;
const SHADOW: usize = 2;
const LINEN: usize = 3;
const LEATHER: usize = 4;
const SOLE: usize = 5;
const SKIN: usize = 6;
const SKIN_SHADE: usize = 7;
const HAIR: usize = 8;
const HAIR_LIGHT: usize = 9;
const EYE: usize = 10;
const DARK: usize = 11;
const BRASS: usize = 12;

const HILT_BASE: Vec3 = v(-0.027, -0.444, 1.135);
const EMITTER: f32 = 0.287;
const BLADE_LENGTH: f32 = 0.985;

fn saber_axis() -> Vec3 {
    v(0.22, -0.72, 0.66).normalize()
}
fn saber_point(distance: f32) -> Vec3 {
    HILT_BASE + saber_axis() * distance
}

// A loft section is [height, centre x, centre y, radius x, radius y].
type Section = [f32; 5];

fn front_y(stations: &[Section], x: f32, z: f32) -> Result<f32> {
    let section = sample_profile(stations, z)?;
    let u = (x - section[0]) / section[2];
    Ok(section[1] - section[3] * (1.0 - u * u).max(0.0).sqrt())
}

// Fit a closed ribbon to the chest. Track the lapel UV distance along the hem.
fn cloth_strip(
    mesh: &mut BMesh,
    stations: &[Section],
    path: &[(f32, f32, f32)],
    color: usize,
    lift: f32,
) -> Result<()> {
    let mut rows = Vec::with_capacity(path.len());
    for (i, &(x, z, width)) in path.iter().enumerate() {
        let (bx, bz, _) = path[i.saturating_sub(1)];
        let (fx, fz, _) = path[(i + 1).min(path.len() - 1)];
        let scale = width / (2.0 * (fx - bx).hypot(fz - bz));
        let (dx, dz) = ((bz - fz) * scale, (fx - bx) * scale);
        let left = v(x - dx, front_y(stations, x - dx, z - dz)? - lift, z - dz);
        let right = v(x + dx, front_y(stations, x + dx, z + dz)? - lift, z + dz);
        let thickness = Vec3::Y * 0.012;
        rows.push(
            [left, right, right + thickness, left + thickness]
                .map(|point| mesh.verts.new(point))
                .to_vec(),
        );
    }
    let (_, walls, _) = close_loft(mesh, &rows, color, Some(SHADOW), Some(SHADOW), false)?;
    if color == LAPEL {
        let uv = mesh.loops.layers.uv.verify();
        let mut distance = 0.0;
        for (part, faces) in rows.windows(2).zip(walls) {
            let length = mesh.verts[part[0][0]]
                .co
                .distance(mesh.verts[part[1][0]].co);
            for &corner in &mesh.faces[faces[0]].loops {
                let vert = mesh.loops[corner].vert;
                let u = if vert == part[0][1] || vert == part[1][1] {
                    0.065
                } else {
                    0.0
                };
                let along = if part[0].contains(&vert) {
                    distance
                } else {
                    distance + length
                };
                mesh.loops[corner][uv].uv = Vec2::new(u, -along);
            }
            distance += length;
        }
    }
    Ok(())
}

fn add_lower_body(mesh: &mut BMesh, lod: u8) -> Result<()> {
    let sides = match lod {
        0 => 12,
        3 => 8,
        _ => 6,
    };
    // The leading knee is bent with the heel planted ahead of the hips.
    for (x, y, kx, ky, hip, knee_offset, hip_offset) in [
        (-0.207, -0.260, -0.196, -0.203, -0.096, 0.006, 0.014),
        (0.203, 0.253, 0.190, 0.155, 0.097, 0.018, -0.014),
    ] {
        let boot = [
            [0.000, x, y - 0.037, 0.077, 0.139],
            [0.030, x, y - 0.037, 0.083, 0.145],
            [0.079, x, y - 0.026, 0.082, 0.130],
            [0.122, x, y + 0.004, 0.067, 0.090],
            [0.255, x, y + 0.006, 0.064, 0.071],
            [0.299, x, y + 0.007, 0.077, 0.079],
        ];
        let sections: &[Section] = if lod == 4 {
            &[boot[0], boot[1], boot[3], boot[5]]
        } else {
            &boot
        };
        let rings = add_loft(mesh, sections, sides, LEATHER, Some(SOLE), None, 0.0, false)?;
        for &vertex in &rings[0] {
            for &face in &mesh.verts[vertex].link_faces {
                mesh.faces[face].material_index = SOLE;
            }
        }
        let leg = [
            [0.245, x, y + 0.006, 0.058, 0.061],
            [0.346, x * 0.99, y * 0.98, 0.068, 0.076],
            [0.470, kx, ky + knee_offset, 0.078, 0.086],
            [0.545, kx * 0.93, ky, 0.083, 0.091],
            [0.665, (hip + kx) * 0.50, ky * 0.57, 0.092, 0.102],
            [0.817, hip + hip_offset, ky * 0.17, 0.105, 0.116],
            [0.966, hip, 0.018, 0.098, 0.112],
        ];
        let sections: &[Section] = match lod {
            3 => &[leg[0], leg[1], leg[3], leg[5], leg[6]],
            4 => &[leg[0], leg[3], leg[5], leg[6]],
            _ => &leg,
        };
        add_loft(mesh, sections, sides, SHADOW, None, None, 0.0, lod < 4)?;
        if lod == 0 {
            let cuff = [
                [0.267, x, y + 0.006, 0.072, 0.077],
                [0.291, x, y + 0.007, 0.079, 0.081],
            ];
            add_loft(mesh, &cuff, 12, SOLE, None, None, 0.0, false)?;
        }
    }
    Ok(())
}

fn add_tunic(mesh: &mut BMesh, lod: u8) -> Result<()> {
    let sides = match lod {
        0 => 14,
        3 => 10,
        _ => 8,
    };
    let torso = [
        [0.880, 0.000, 0.025, 0.172, 0.116],
        [0.982, 0.000, 0.014, 0.159, 0.115],
        [1.079, 0.006, 0.010, 0.170, 0.122],
        [1.205, 0.003, 0.032, 0.191, 0.125],
        [1.367, 0.000, 0.033, 0.233, 0.134],
        [1.443, -0.002, 0.029, 0.206, 0.114],
        [1.491, -0.005, 0.018, 0.106, 0.086],
    ];
    let torso: &[Section] = if lod == 4 {
        &[torso[0], torso[1], torso[3], torso[4], torso[6]]
    } else {
        &torso
    };
    add_loft(mesh, torso, sides, TUNIC, None, None, 0.0, lod < 4)?;
    let neck = [
        [1.462, 0.0, 0.014, 0.070, 0.065],
        [1.507, 0.0, 0.000, 0.060, 0.058],
        [1.585, 0.0, -0.011, 0.049, 0.050],
    ];
    add_loft(mesh, &neck, sides, SKIN_SHADE, None, None, 0.0, false)?;
    let collar = [
        [1.470, 0.0, 0.013, 0.085, 0.076],
        [1.514, 0.0, 0.001, 0.072, 0.066],
    ];
    add_loft(mesh, &collar, sides, SHADOW, None, None, 0.0, false)?;

    // Cross the lapels over the linen inset and tuck both under the belt.
    cloth_strip(
        mesh,
        torso,
        &[
            (0.004, 1.476, 0.154),
            (0.006, 1.427, 0.139),
            (0.014, 1.378, 0.087),
            (0.020, 1.326, 0.024),
        ],
        LINEN,
        0.007,
    )?;
    cloth_strip(
        mesh,
        torso,
        &[
            (0.103, 1.467, 0.059),
            (0.059, 1.409, 0.057),
            (-0.017, 1.321, 0.052),
            (-0.082, 1.226, 0.048),
            (-0.126, 1.057, 0.043),
        ],
        SHADOW,
        0.016,
    )?;
    cloth_strip(
        mesh,
        torso,
        &[
            (-0.104, 1.466, 0.068),
            (-0.066, 1.407, 0.065),
            (-0.009, 1.329, 0.057),
            (0.065, 1.245, 0.053),
            (0.131, 1.133, 0.044),
            (0.124, 1.040, 0.040),
        ],
        LAPEL,
        0.030,
    )?;

    for (side, swing, drop, color) in [(-1.0, -0.083, 0.041, TUNIC), (1.0, 0.006, 0.0, LAPEL)] {
        let front = [
            v(side * 0.153, -0.103, 1.004),
            v(side * 0.041, -0.125, 1.002),
            v(side * 0.044, -0.137 + swing * 0.36, 0.846),
            v(side * 0.058, -0.139 + swing, 0.699 - drop),
            v(side * 0.194, -0.099 + swing, 0.720 - drop),
            v(side * 0.207, -0.067, 0.866),
        ];
        add_panel(
            mesh,
            &front,
            Vec3::Y * 0.023,
            color,
            Some(SHADOW),
            Some(SHADOW),
        )?;
        let rear = [
            v(side * 0.014, 0.125, 1.004),
            v(side * 0.154, 0.102, 1.004),
            v(side * 0.196, 0.150, 0.719),
            v(side * 0.037, 0.175, 0.688),
        ];
        add_panel(
            mesh,
            &rear,
            -Vec3::Y * 0.023,
            TUNIC,
            Some(SHADOW),
            Some(SHADOW),
        )?;
    }
    let belt = [
        [0.960, 0.0, 0.013, 0.177, 0.139],
        [0.972, 0.0, 0.013, 0.183, 0.145],
        [1.031, 0.0, 0.013, 0.181, 0.145],
        [1.046, 0.0, 0.013, 0.175, 0.136],
    ];
    let belt: &[Section] = if lod < 4 { &belt } else { &[belt[0], belt[2]] };
    add_loft(mesh, belt, sides, LEATHER, None, None, 0.0, false)?;
    let (buckle, _) = add_panel(
        mesh,
        &[
            v(-0.048, -0.139, 0.981),
            v(0.047, -0.139, 0.981),
            v(0.047, -0.139, 1.023),
            v(-0.048, -0.139, 1.023),
        ],
        Vec3::Y * 0.012,
        BRASS,
        None,
        None,
    )?;
    if lod == 0 {
        let mut edges = Vec::new();
        for i in 0..buckle.len() {
            edges.push(
                mesh.edges
                    .get([buckle[i], buckle[(i + 1) % buckle.len()]])
                    .ok_or("missing buckle rim")?,
            );
        }
        bevel_edges(mesh, &edges, 0.002, 1)?;
    }
    if lod < 4 {
        for x in [-0.158, 0.158] {
            let pouch = [
                [0.887, x, 0.062, 0.048, 0.038],
                [0.906, x, 0.063, 0.052, 0.042],
                [0.992, x, 0.068, 0.050, 0.043],
                [1.009, x, 0.065, 0.041, 0.037],
            ];
            let rings = add_loft(mesh, &pouch, 6, LEATHER, None, None, 0.0, false)?;
            for &vertex in &rings[3] {
                for &face in &mesh.verts[vertex].link_faces {
                    if mesh.faces[face].verts.len() == 4 {
                        mesh.faces[face].material_index = SOLE;
                    }
                }
            }
        }
    }
    Ok(())
}

fn add_guard(mesh: &mut BMesh, lod: u8) -> Result<()> {
    // Both hands use the same hilt frame so the grip survives a change of angle.
    let axis = saber_axis();
    let across = Vec3::Z.cross(axis).normalize();
    let up = axis.cross(across);
    let sides = match lod {
        0 => 12,
        3 => 8,
        _ => 6,
    };
    for (side, distance, shoulder, elbow, wrist) in [
        (
            -1.0,
            0.199,
            v(-0.211, 0.016, 1.410),
            v(-0.267, -0.212, 1.238),
            v(-0.042, -0.545, 1.238),
        ),
        (
            1.0,
            0.089,
            v(0.211, 0.025, 1.407),
            v(0.279, -0.147, 1.184),
            v(0.048, -0.444, 1.179),
        ),
    ] {
        let palm = saber_point(distance);
        let (path, radii): (&[Vec3], &[f32]) = if lod == 4 {
            (&[shoulder, elbow, wrist], &[0.083, 0.063, 0.046])
        } else {
            (
                &[
                    shoulder,
                    shoulder.lerp(elbow, 0.38),
                    elbow,
                    elbow.lerp(wrist, 0.46),
                    wrist,
                ],
                &[0.083, 0.072, 0.063, 0.067, 0.046],
            )
        };
        add_tube(mesh, path, radii, sides, TUNIC, None, None, 0.0, lod < 4)?;
        let sleeve = (wrist - elbow).normalize();
        if lod < 4 {
            let cuff = [
                wrist - sleeve * 0.065,
                wrist - sleeve * 0.053,
                wrist + sleeve * 0.009,
            ];
            add_tube(
                mesh,
                &cuff,
                &[0.058, 0.059, 0.047],
                sides,
                LEATHER,
                Some(SOLE),
                Some(SOLE),
                0.0,
                false,
            )?;
        }
        add_tube(
            mesh,
            &[wrist - sleeve * 0.011, palm],
            &[0.035, 0.030],
            if lod == 0 { 8 } else { 6 },
            SKIN,
            None,
            None,
            0.0,
            false,
        )?;
        add_ellipsoid(
            mesh,
            palm + across * (side * 0.019),
            v(0.038, 0.031, 0.044),
            SKIN,
            axis,
            Vec3::Y,
            if lod == 0 { 2 } else { 1 },
            false,
        )?;

        let fingers: &[f32] = match lod {
            0 => &[-0.026, -0.008, 0.010, 0.027],
            3 => &[-0.017, 0.017],
            _ => &[],
        };
        for (i, &offset) in fingers.iter().enumerate() {
            let base = palm + axis * offset;
            let points = [
                (0.033, 0.016),
                (0.014, 0.034),
                (-0.012, 0.031),
                (-0.029, 0.013),
            ]
            .map(|(x, y)| base + across * (side * x) + up * y);
            let r = if lod == 0 {
                0.012 - i as f32 * 0.0007
            } else {
                0.014
            };
            add_tube(
                mesh,
                &points,
                &[r, r, r * 0.94, r * 0.82],
                5,
                SKIN,
                Some(SKIN_SHADE),
                Some(SKIN_SHADE),
                0.0,
                true,
            )?;
        }
        if lod == 0 {
            let thumb = [
                palm + side * 0.029 * across - 0.024 * up,
                palm + 0.027 * axis + side * 0.016 * across - 0.031 * up,
                palm + 0.034 * axis - side * 0.010 * across - 0.027 * up,
            ];
            add_tube(
                mesh,
                &thumb,
                &[0.017, 0.014, 0.011],
                6,
                SKIN,
                None,
                None,
                0.0,
                true,
            )?;
        }
    }
    Ok(())
}

fn add_head(mesh: &mut BMesh, lod: u8) -> Result<()> {
    let profile = [
        [1.553, 0.0, -0.036, 0.041, 0.048],
        [1.576, 0.0, -0.022, 0.064, 0.065],
        [1.627, 0.0, -0.010, 0.076, 0.085],
        [1.676, 0.0, -0.006, 0.088, 0.087],
        [1.727, 0.0, -0.003, 0.090, 0.090],
        [1.781, 0.0, 0.001, 0.084, 0.089],
        [1.814, 0.0, 0.004, 0.062, 0.066],
    ];
    let profile: &[Section] = if lod == 4 {
        &[profile[0], profile[1], profile[3], profile[4], profile[6]]
    } else {
        &profile
    };
    let sides = match lod {
        0 => 16,
        3 => 10,
        _ => 8,
    };
    add_loft(mesh, profile, sides, SKIN, None, None, 0.0, lod < 4)?;

    let feature =
        |x: f32, z: f32, lift: f32| -> Result<Vec3> { Ok(v(x, front_y(profile, x, z)? - lift, z)) };
    for side in [-1.0, 1.0] {
        if lod < 4 {
            add_ellipsoid(
                mesh,
                v(side * 0.086, -0.005, 1.649),
                v(0.017, 0.025, 0.031),
                SKIN_SHADE,
                Vec3::Z,
                Vec3::Y,
                if lod == 3 { 1 } else { 2 },
                false,
            )?;
        }
        let patch = |points: &[(f32, f32)], lift: f32| -> Result<Vec<Vec3>> {
            points
                .iter()
                .map(|&(x, z)| feature(side * x, z, lift))
                .collect()
        };
        let outline = patch(
            &[
                (0.014, 1.683),
                (0.035, 1.698),
                (0.064, 1.689),
                (0.046, 1.677),
            ],
            0.004,
        )?;
        add_panel(mesh, &outline, Vec3::Y * 0.009, DARK, None, None)?;
        if lod < 4 {
            let white = patch(
                &[
                    (0.020, 1.684),
                    (0.035, 1.694),
                    (0.059, 1.689),
                    (0.045, 1.680),
                ],
                0.007,
            )?;
            add_panel(mesh, &white, Vec3::Y * 0.006, EYE, None, None)?;
            add_ellipsoid(
                mesh,
                feature(side * 0.033, 1.687, 0.008)?,
                v(0.008, 0.005, 0.008),
                DARK,
                Vec3::Z,
                Vec3::Y,
                1,
                false,
            )?;
            let brow = patch(
                &[
                    (0.012, 1.706),
                    (0.032, 1.720),
                    (0.059, 1.720),
                    (0.066, 1.712),
                    (0.035, 1.713),
                ],
                0.005,
            )?;
            add_panel(mesh, &brow, Vec3::Y * 0.008, HAIR, None, None)?;
        }
    }
    let mut rim = Vec::new();
    for (x, z) in [(0.0, 1.709), (-0.022, 1.652), (0.0, 1.646), (0.021, 1.653)] {
        rim.push(mesh.verts.new(feature(x, z, -0.004)?));
    }
    let tip = mesh.verts.new(feature(0.0, 1.657, 0.027)?);
    let cap = mesh.faces_mut().new(&[rim[3], rim[2], rim[1], rim[0]])?;
    mesh.faces[cap].material_index = SKIN;
    for (i, &point) in rim.iter().enumerate() {
        let face = mesh
            .faces_mut()
            .new(&[point, rim[(i + 1) % rim.len()], tip])?;
        mesh.faces[face].material_index = if i == 0 || i == 3 { SKIN } else { SKIN_SHADE };
    }
    if lod < 4 {
        let lip = [
            feature(-0.020, 1.626, 0.002)?,
            feature(0.0, 1.624, 0.002)?,
            feature(0.020, 1.627, 0.002)?,
        ];
        add_tube(
            mesh,
            &lip,
            &[0.0015, 0.0032, 0.0015],
            5,
            SKIN_SHADE,
            None,
            None,
            0.0,
            false,
        )?;
    }
    add_hair(mesh, lod)
}

fn add_hair(mesh: &mut BMesh, lod: u8) -> Result<()> {
    let sides = match lod {
        0 => 16,
        3 => 12,
        _ => 8,
    };
    let mut hairline = Vec::new();
    let mut sweep = Vec::new();
    let mut crown = Vec::new();
    for i in 0..sides {
        let (y, x) = (TAU * i as f32 / sides as f32).sin_cos();
        let front = (-y).max(0.0);
        let line_z =
            1.717 + 0.061 * front - 0.018 * y.max(0.0) + 0.012 * x - 0.014 * (-x).max(0.0) * front;
        hairline.push(mesh.verts.new(v(0.096 * x, 0.008 + 0.103 * y, line_z)));
        sweep.push(mesh.verts.new(v(
            -0.004 + 0.100 * x,
            0.015 + 0.101 * y,
            1.785 + 0.028 * front + 0.008 * x,
        )));
        crown.push(mesh.verts.new(v(
            -0.018 + 0.061 * x,
            0.019 + 0.064 * y,
            1.836 + 0.009 * y - 0.006 * x,
        )));
    }
    let cap = mesh
        .faces_mut()
        .new(&hairline.iter().rev().copied().collect::<Vec<_>>())?;
    mesh.faces[cap].material_index = HAIR;
    for (a, b) in [(&hairline, &sweep), (&sweep, &crown)] {
        for (i, face) in bridge_rings(mesh, a, b)?.into_iter().enumerate() {
            mesh.faces[face].material_index = if i % 5 == 1 { HAIR_LIGHT } else { HAIR };
        }
    }
    let crest = mesh.verts.new(v(-0.020, 0.020, 1.852));
    for (i, &vertex) in crown.iter().enumerate() {
        let face = mesh
            .faces_mut()
            .new(&[vertex, crown[(i + 1) % sides], crest])?;
        mesh.faces[face].material_index = if i % 4 == 1 { HAIR_LIGHT } else { HAIR };
    }
    Ok(())
}

fn add_saber(mesh: &mut BMesh, lod: u8) -> Result<()> {
    let sides = match lod {
        0 => 14,
        3 => 10,
        _ => 6,
    };
    let grip = [0.0, 0.016, 0.050, 0.238, 0.259, EMITTER].map(saber_point);
    add_tube(
        mesh,
        &grip,
        &[0.027, 0.031, 0.022, 0.022, 0.033, 0.030],
        sides,
        0,
        None,
        None,
        0.0,
        lod < 4,
    )?;
    if lod < 4 {
        for (start, end, radius, color) in [
            (0.014, 0.033, 0.030, 1),
            (0.040, 0.056, 0.025, 1),
            (0.232, 0.246, 0.027, 2),
            (0.251, 0.280, 0.0335, 1),
        ] {
            add_tube(
                mesh,
                &[start, end].map(saber_point),
                &[radius; 2],
                sides,
                color,
                None,
                None,
                0.0,
                false,
            )?;
        }
    }
    let blade = [
        EMITTER,
        EMITTER + 0.024,
        EMITTER + BLADE_LENGTH - 0.020,
        EMITTER + BLADE_LENGTH,
    ];
    let mut glow = blade;
    glow[3] += 0.004;
    add_tube(
        mesh,
        &blade.map(saber_point),
        &[0.014, 0.014, 0.013, 0.003],
        sides,
        3,
        None,
        None,
        0.0,
        true,
    )?;
    add_tube(
        mesh,
        &glow.map(saber_point),
        &[0.021, 0.022, 0.021, 0.002],
        sides,
        4,
        None,
        None,
        0.0,
        true,
    )?;
    Ok(())
}

pub fn create(options: impl Into<crate::BuildOptions>) -> Result<Asset> {
    let crate::BuildOptions { lod, bake_ao } = options.into();
    if !matches!(lod, 0 | 3 | 4) {
        return Err(format!("Jedi knight has no LOD{lod}"));
    }
    let palette = [
        ("Slate tunic", "5A606B"),
        ("Wrapped lapel", "8994A0"),
        ("Deep charcoal linen", "30333B"),
        ("Sand linen", "C2AD89"),
        ("Weathered leather", "50392D"),
        ("Dark boot leather", "2E2729"),
        ("Warm skin", "D79D73"),
        ("Skin shadow", "AF764F"),
        ("Sandy brown hair", "795238"),
        ("Hair highlights", "97704F"),
        ("Eye white", "EBDDC8"),
        ("Deep brown", "33241F"),
        ("Brushed brass", "A7824E"),
    ];
    let materials = palette
        .iter()
        .enumerate()
        .map(|(slot, &(name, color))| {
            let surface = match slot {
                TUNIC | LINEN | SHADOW => Some("linen"),
                LAPEL => Some("trim"),
                LEATHER | SOLE => Some("leather"),
                BRASS => Some("iron"),
                _ => None,
            };
            pbr_material(
                name,
                color,
                MaterialArgs {
                    surface,
                    wear_color: (slot == BRASS).then_some("E5C487"),
                    roughness: if matches!(slot, LEATHER | BRASS) {
                        0.54
                    } else {
                        0.83
                    },
                    metallic: if slot == BRASS { 0.55 } else { 0.0 },
                    ..Default::default()
                },
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let mut knight = bmesh::new();
    add_lower_body(&mut knight, lod)?;
    add_tunic(&mut knight, lod)?;
    add_guard(&mut knight, lod)?;
    add_head(&mut knight, lod)?;
    let figure = mesh_object("Jedi knight", &mut knight, &materials, None, true)?;
    let mut wear = Vec::new();
    if lod == 0 {
        let edges = knight
            .edges
            .iter()
            .filter(|e| {
                e.link_faces
                    .iter()
                    .all(|&f| knight.faces[f].material_index == BRASS)
            })
            .map(|e| e.id)
            .collect::<Vec<_>>();
        wear.push((
            0,
            edge_wear(
                &mut knight,
                &edges,
                0.003,
                WearArgs {
                    strength: 0.38,
                    ..Default::default()
                },
            )?,
        ));
    }
    let mut saber = bmesh::new();
    add_saber(&mut saber, lod)?;
    let weapon = mesh_object(
        "Lightsaber",
        &mut saber,
        &[
            pbr_material(
                "Blackened hilt",
                "343941",
                MaterialArgs {
                    metallic: 0.68,
                    roughness: 0.43,
                    surface: Some("iron"),
                    ..Default::default()
                },
            )?,
            pbr_material(
                "Machined emitter",
                "ADB9C1",
                MaterialArgs {
                    metallic: 0.82,
                    roughness: 0.38,
                    ..Default::default()
                },
            )?,
            pbr_material(
                "Emitter accent",
                "B28B50",
                MaterialArgs {
                    metallic: 0.65,
                    roughness: 0.43,
                    ..Default::default()
                },
            )?,
            pbr_material(
                "Green blade core",
                "B6FFD2",
                MaterialArgs {
                    roughness: 0.5,
                    emission_strength: 2.1,
                    ..Default::default()
                },
            )?,
            pbr_material(
                "Green blade sheath",
                "19EF67",
                MaterialArgs {
                    roughness: 0.5,
                    emission_strength: 1.4,
                    opacity: 0.42,
                    ..Default::default()
                },
            )?,
        ],
        Some(saber_point(0.089)),
        false,
    )?;
    let mut objects = vec![figure, weapon];
    bake_detail(
        &mut objects,
        0.092,
        DetailArgs {
            bake_ao,
            strength: 0.36,
            ..Default::default()
        },
        &wear,
    )?;
    Ok(Asset { objects })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Python source builders, Blender 5.3.1 build 6dba84d904e6.
    #[test]
    fn knight_reference_slots_and_grip() -> Result<()> {
        let cases = [
            (
                0,
                [432, 44, 476, 24, 480, 220, 744, 316, 110, 16, 24, 64, 20],
                [164, 156, 52, 108, 108],
                v(0.055401, -0.713677, 1.382204),
            ),
            (
                3,
                [296, 44, 284, 24, 344, 92, 340, 148, 87, 15, 24, 64, 12],
                [116, 108, 36, 76, 76],
                v(0.055401, -0.713677, 1.382204),
            ),
            (
                4,
                [148, 44, 212, 24, 84, 32, 160, 46, 36, 10, 0, 24, 12],
                [68, 0, 0, 44, 44],
                v(0.084406, -0.808603, 1.469219),
            ),
        ];
        for (lod, figure, weapon, average) in cases {
            let asset = create(lod)?;
            assert_eq!(asset.objects.len(), 2);
            for (obj, expected) in asset
                .objects
                .iter()
                .zip([figure.as_slice(), weapon.as_slice()])
            {
                let mesh = &obj.data;
                let mut counts = vec![0; mesh.materials.len()];
                for triangle in &mesh.loop_triangles {
                    counts[mesh.polygons[triangle.polygon_index].material_index] += 1;
                }
                assert_eq!(counts, expected, "LOD{lod} object {}", obj.name);
            }
            let saber = &asset.objects[1];
            let center = saber.data.vertices.iter().map(|x| x.co).sum::<Vec3>()
                / saber.data.vertices.len() as f32;
            let world = saber.matrix_world().transform_point3(center);
            assert!(
                world.distance(average) < 0.00002,
                "LOD{lod} saber centroid {world:?}"
            );
            assert!(saber.location.distance(saber_point(0.089)) < 0.000001);
        }
        Ok(())
    }
}
