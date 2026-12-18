//! A timber hunting shelter with a layered reed roof and a separate stone hearth.

use glam::vec3 as v;
use pipeline::prelude::*;
use std::f32::consts::{PI, TAU};

const EAVE: f32 = 1.76;
const RIDGE: f32 = 2.69;
const ROOF_DEPTH: f32 = 1.66;
const FIREPIT_POSITION: Vec3 = v(0.86, -2.63, 0.0);
const SIDES: [f32; 2] = [-1.0, 1.0];

// Always consume the two offsets, even when a distant pole omits its midpoint.
// This keeps the following poles in the same places at different resolutions.
#[allow(
    clippy::too_many_arguments,
    reason = "Keep the modelling parameters together at each recipe call"
)]
fn timber(
    mesh: &mut BMesh,
    rng: &mut Random,
    lod: u8,
    start: Vec3,
    end: Vec3,
    radius: f32,
    material: usize,
    planted: bool,
) -> Result<()> {
    let mut middle = start.lerp(end, 0.53);
    middle.x += rng.uniform(-0.019, 0.019);
    middle.y += rng.uniform(-0.019, 0.019);
    let phase = rng.uniform(0.0, TAU);
    let rings = if lod == 0 {
        add_tube(
            mesh,
            &[start, middle, end],
            &[radius, radius * 0.94, radius * 0.77],
            7,
            material,
            Some(2),
            Some(2),
            phase,
            false,
        )?
    } else {
        add_cylinder(
            mesh,
            start,
            end,
            radius,
            material,
            Some(radius * 0.77),
            if lod == 4 { 4 } else { 5 },
            Some(2),
            Some(2),
            phase,
            false,
        )?
    };
    if planted {
        for &vertex in &rings[0] {
            mesh.verts[vertex].co.z = 0.0;
        }
    }
    Ok(())
}

fn lashing(mesh: &mut BMesh, lod: u8, center: Vec3, radius: f32, turns: usize) -> Result<()> {
    if lod >= 3 {
        let offset = Vec3::Z * (0.0115 * turns as f32);
        add_cylinder(
            mesh,
            center - offset,
            center + offset,
            radius,
            3,
            None,
            if lod == 3 { 6 } else { 4 },
            None,
            None,
            0.0,
            false,
        )?;
        return Ok(());
    }
    let steps = if lod == 0 { 9 } else { 6 };
    let turns = if lod == 0 { turns } else { 2 };
    let centers: Vec<_> = (0..=turns * steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let (s, c) = (TAU * t).sin_cos();
            center
                + v(
                    radius * c,
                    0.90 * radius * s,
                    0.023 * (t - turns as f32 / 2.0),
                )
        })
        .collect();
    add_tube(
        mesh,
        &centers,
        &vec![0.012; centers.len()],
        4,
        3,
        None,
        None,
        0.0,
        false,
    )?;
    if lod == 0 {
        let knot = center - Vec3::Y * (0.89 * radius);
        for side in SIDES {
            let tail = [
                knot + v(-side * 0.032, 0.008, 0.034),
                knot + v(side * 0.008, -0.014, 0.002),
                knot + v(side * 0.028, -0.004, -0.041),
                knot + v(side * 0.049, 0.002, -0.067 - 0.013 * side),
            ];
            add_tube(
                mesh,
                &tail,
                &[0.012, 0.015, 0.011, 0.008],
                4,
                3,
                None,
                None,
                0.0,
                false,
            )?;
        }
    }
    Ok(())
}

fn add_board_wall(mesh: &mut BMesh, y: f32, left: f32, right: f32, count: usize) -> Result<()> {
    let x = |i| left + (right - left) * (i as f32 / count as f32);
    for i in 0..count {
        let (a, b) = (x(i), x(i + 1));
        let outline = [
            v(a, y, 0.0),
            v(b, y, 0.0),
            v(b, y, 2.58 - 1.23 * b.abs()),
            v(a, y, 2.58 - 1.23 * a.abs()),
        ];
        add_panel(mesh, &outline, Vec3::Y * 0.12, [0, 4, 1][i % 3], None, None)?;
    }
    Ok(())
}

fn add_frame(mesh: &mut BMesh, rng: &mut Random, lod: u8) -> Result<()> {
    // The front pair crosses above the roof. The rear pair sits below the ridge.
    for (y, tip, height, binding) in [(-1.77, 0.135, 2.77, 2.59), (1.44, 0.055, 2.56, 2.46)] {
        for side in SIDES {
            let py = y + 0.065 * side;
            timber(
                mesh,
                rng,
                lod,
                v(side * 1.97, py, 0.0),
                v(-side * tip, py, height),
                0.104,
                0,
                true,
            )?;
        }
        if lod < 4 || y < 0.0 {
            lashing(mesh, lod, v(0.0, y, binding), 0.133, 5)?;
        }
    }
    timber(
        mesh,
        rng,
        lod,
        v(0.0, -1.96, 2.58),
        v(-0.022, 1.84, 2.60),
        0.103,
        0,
        false,
    )?;
    if lod < 4 {
        for side in SIDES {
            for (x, z) in [(1.50, 0.85), (0.80, 1.73)] {
                timber(
                    mesh,
                    rng,
                    lod,
                    v(side * x, -1.83, z),
                    v(side * (x - 0.025), 1.55, z - 0.025),
                    0.072,
                    0,
                    false,
                )?;
            }
        }
    }
    let front = -1.82;
    timber(
        mesh,
        rng,
        lod,
        v(-1.03, front, 1.71),
        v(1.09, front + 0.045, 1.68),
        0.078,
        0,
        false,
    )?;
    for side in SIDES {
        timber(
            mesh,
            rng,
            lod,
            v(side * 0.69, front + 0.04, 0.0),
            v(side * 0.59, front + 0.045, 1.85),
            0.082,
            1,
            true,
        )?;
        lashing(mesh, lod, v(side * 0.60, front + 0.02, 1.69), 0.105, 4)?;
        if lod < 4 {
            lashing(mesh, lod, v(side * 1.42, -1.75, 0.75), 0.117, 3)?;
        }
    }
    if lod >= 3 {
        let (back, flank, count) = if lod == 3 { (10, 4, 5) } else { (4, 2, 1) };
        add_board_wall(mesh, 1.31, -1.68, 1.68, back)?;
        add_board_wall(mesh, -1.61, -1.69, -0.75, flank)?;
        add_board_wall(mesh, -1.61, 0.75, 1.69, flank)?;
        for side in SIDES {
            let x = side * 1.67;
            let y = |i| -1.56 + 2.88 * i as f32 / count as f32;
            for i in 0..count {
                let (a, b) = (y(i), y(i + 1));
                let outline = [
                    v(x, a, 0.0),
                    v(x, b, 0.0),
                    v(x - side * 0.12, b, 0.78),
                    v(x - side * 0.12, a, 0.78),
                ];
                add_panel(
                    mesh,
                    &outline,
                    v(-side * 0.14, 0.0, 0.0),
                    [0, 1, 4][i % 3],
                    None,
                    None,
                )?;
            }
            if lod == 3 {
                timber(
                    mesh,
                    rng,
                    lod,
                    v(side * 1.641, -1.64, 0.36),
                    v(side * 1.634, 1.44, 0.34),
                    0.055,
                    0,
                    false,
                )?;
            }
        }
        return Ok(());
    }
    // Split poles close the rear and flank the open doorway.
    let rear = (0..21).map(|i| (-1.64 + i as f32 * 0.164, 1.37));
    let doorway = SIDES
        .into_iter()
        .flat_map(|side| [0.82, 0.99, 1.16, 1.33, 1.50, 1.66].map(|x| (side * x, -1.61)));
    for (x, y) in rear.chain(doorway) {
        let height = 2.58 - 1.23 * x.abs() + rng.uniform(-0.045, 0.035);
        let tip = v(x * 0.98, y + rng.uniform(-0.055, 0.055), height);
        let radius = rng.uniform(0.097, 0.116);
        let color = rng.choice(&[0, 0, 1, 4]);
        timber(mesh, rng, lod, v(x, y, 0.0), tip, radius, color, true)?;
    }
    for side in SIDES {
        let x = side * 1.62;
        for i in 0..13 {
            let y = -1.48 + i as f32 * 0.224;
            let end = v(
                x - side * 0.12,
                y + rng.uniform(-0.055, 0.055),
                rng.uniform(0.74, 0.89),
            );
            let radius = rng.uniform(0.102, 0.121);
            let color = rng.choice(&[0, 1, 4]);
            timber(mesh, rng, lod, v(x, y, 0.0), end, radius, color, true)?;
        }
        timber(
            mesh,
            rng,
            lod,
            v(x + side * 0.021, -1.64, 0.36),
            v(x + side * 0.014, 1.44, 0.34),
            0.055,
            0,
            false,
        )?;
    }
    Ok(())
}

fn roof_vertex((run, y): (f32, f32), lift: f32) -> Vec3 {
    let slope = run.abs();
    v(
        EAVE * run,
        y,
        RIDGE - 2.10 * slope + 0.105 * (PI * slope).sin() + lift,
    )
}

// Thread a crown through the high point of each mat where a flat face
// would lose the bulge of the bundles along the length of the reeds.
#[allow(
    clippy::too_many_arguments,
    reason = "Keep the modelling parameters together at each recipe call"
)]
fn thatch_patch(
    mesh: &mut BMesh,
    outline: &[(f32, f32)],
    lift: f32,
    depth: f32,
    color: usize,
    rim: usize,
    center: Option<(f32, f32)>,
    crown: f32,
) -> Result<()> {
    let top: Vec<_> = outline
        .iter()
        .map(|&p| mesh.verts.new(roof_vertex(p, lift)))
        .collect();
    let mut bottom: Vec<_> = outline
        .iter()
        .map(|&p| mesh.verts.new(roof_vertex(p, lift - depth)))
        .collect();
    bottom.reverse();
    let cap = mesh.faces_mut().new(&bottom)?;
    mesh.faces[cap].material_index = rim;
    bottom.reverse();
    if let Some(p) = center {
        let apex = mesh.verts.new(roof_vertex(p, lift + crown));
        for (i, &vertex) in top.iter().enumerate() {
            let f = mesh
                .faces_mut()
                .new(&[vertex, top[(i + 1) % top.len()], apex])?;
            mesh.faces[f].material_index = color;
        }
    } else {
        let f = mesh.faces_mut().new(&top)?;
        mesh.faces[f].material_index = color;
    }
    for f in bridge_rings(mesh, &bottom, &top)? {
        mesh.faces[f].material_index = rim;
    }
    Ok(())
}

fn add_coarse_thatch(mesh: &mut BMesh, rng: &mut Random, lod: u8) -> Result<()> {
    let courses: &[(f32, f32)] = if lod == 3 {
        &[(0.012, 0.31), (0.25, 0.56), (0.49, 0.81), (0.74, 1.044)]
    } else {
        &[(0.012, 0.40), (0.33, 0.75), (0.68, 1.044)]
    };
    let depth = ROOF_DEPTH + 0.018;
    for side in SIDES {
        for (row, &(head, tip)) in courses.iter().enumerate() {
            let offset = if row % 2 == 1 { 0.16 } else { -0.16 };
            let (cuts, offsets): (&[f32], &[f32]) = if lod == 3 {
                (
                    &[-depth, -depth / 3.0 + offset, depth / 3.0 + offset, depth],
                    &[0.0, -0.027, 0.018, -0.021, 0.008],
                )
            } else {
                (&[-depth, depth], &[0.0, 0.0, 0.0])
            };
            for (column, pair) in cuts.windows(2).enumerate() {
                let (left, right) = (pair[0], pair[1]);
                let mut outline = vec![(side * head, left)];
                for (i, &notch) in offsets.iter().enumerate() {
                    let y = left + (right - left) * i as f32 / (offsets.len() - 1) as f32;
                    outline.push((side * (tip + notch + rng.uniform(-0.009, 0.010)), y));
                }
                outline.push((side * head, right));
                thatch_patch(
                    mesh,
                    &outline,
                    0.10 - row as f32 * 0.025,
                    0.084,
                    2 + (row + column) % 2,
                    1,
                    None,
                    0.0,
                )?;
            }
        }
    }
    let ridge = [
        (-0.125, -depth),
        (0.0, -depth),
        (0.127, -depth),
        (0.134, depth),
        (0.0, depth),
        (-0.122, depth),
    ];
    thatch_patch(mesh, &ridge, 0.155, 0.126, 3, 1, Some((0.0, 0.0)), 0.017)
}

fn add_thatch(mesh: &mut BMesh, rng: &mut Random, lod: u8) -> Result<()> {
    if lod >= 3 {
        return add_coarse_thatch(mesh, rng, lod);
    }
    let courses = [
        (0.022, 0.26),
        (0.205, 0.46),
        (0.395, 0.665),
        (0.600, 0.858),
        (0.789, 1.036),
    ];
    for side in SIDES {
        let mut lining = Vec::new();
        for y in [-ROOF_DEPTH + 0.055, ROOF_DEPTH - 0.055] {
            for run in [0.007, 0.32, 0.66, 0.995] {
                lining.push((side * run, y));
            }
        }
        lining[4..].reverse();
        thatch_patch(
            mesh,
            &lining,
            -0.032,
            0.087,
            0,
            0,
            Some((side * 0.5, 0.0)),
            0.0,
        )?;
        for (row, &(start, end)) in courses.iter().enumerate() {
            let count = if lod == 0 { 11 } else { 7 } + row % 2;
            let width = 2.0 * ROOF_DEPTH / count as f32;
            for column in 0..count {
                let y = -ROOF_DEPTH + width * (column as f32 + 0.5) + rng.uniform(-0.021, 0.021);
                let head = start + rng.uniform(-0.015, 0.015);
                let tip = end + rng.uniform(-0.023, 0.020);
                let lift = 0.104 - row as f32 * 0.022 + rng.uniform(-0.012, 0.012);
                // Keep uneven tips in the outline. The surface supplies the fine reeds.
                let outline = [
                    (head, -0.53),
                    (tip - 0.038, -0.56),
                    (tip + 0.012, -0.33),
                    (tip - 0.024, -0.17),
                    (tip, 0.090),
                    (tip - 0.019, 0.22),
                    (tip + 0.006, 0.42),
                    (tip - 0.035, 0.56),
                    (head + 0.013, 0.50),
                ]
                .map(|(run, across)| (side * run, y + across * width));
                let center = (side * (head + 0.52 * (tip - head)), y);
                let color = rng.choice(&[1, 1, 2, 2, 3]);
                thatch_patch(mesh, &outline, lift, 0.063, color, 1, Some(center), 0.021)?;
            }
        }
    }
    // Folded caps follow the wavy ridge.
    let count = if lod == 0 { 15 } else { 11 };
    for i in 0..count {
        let y = -ROOF_DEPTH + (i as f32 + 0.5) * (2.0 * ROOF_DEPTH / count as f32);
        let width = rng.uniform(0.116, 0.137) * 15.0 / count as f32;
        let left = rng.uniform(0.098, 0.137);
        let right = rng.uniform(0.105, 0.141);
        let cap = [
            (-left, y - width),
            (0.0, y - width - 0.025),
            (right, y - width + 0.012),
            (right * 0.94, y + width),
            (0.0, y + width + 0.02),
            (-left * 0.87, y + width),
        ];
        thatch_patch(
            mesh,
            &cap,
            rng.uniform(0.137, 0.157),
            0.132,
            rng.choice(&[2, 3, 3]),
            1,
            Some((0.0, y)),
            0.017,
        )?;
    }
    Ok(())
}

#[allow(
    clippy::too_many_arguments,
    reason = "Keep the modelling parameters together at each recipe call"
)]
fn rock(
    mesh: &mut BMesh,
    rng: &mut Random,
    lod: u8,
    origin: Vec3,
    size: Vec3,
    heading: f32,
    color: usize,
    top: usize,
) -> Result<()> {
    let (s, c) = heading.sin_cos();
    let [width, length, height] = size.to_array();
    let samples: [_; 7] = std::array::from_fn(|i| (TAU * i as f32 / 7.0, rng.uniform(0.86, 1.15)));
    let selected: &[usize] = match lod {
        0 => &[0, 1, 2, 3, 4, 5, 6],
        4 => &[0, 2, 4, 6],
        _ => &[0, 1, 3, 4, 6],
    };
    let mut rings: Vec<Vec<usize>> = Vec::new();
    for (scale, elevation, skew) in [(0.73, 0.0, 0.0), (1.0, 0.39, -0.04), (0.67, 0.83, 0.11)] {
        let points = samples.map(|(angle, variation)| {
            let (sin, cos) = angle.sin_cos();
            let u = width * (scale * variation * cos + skew);
            let w = length * scale * variation * sin;
            let dz = if elevation > 0.0 {
                height * rng.uniform(-0.17, 0.17)
            } else {
                0.0
            };
            origin + v(c * u - s * w, s * u + c * w, height * elevation + dz)
        });
        if lod < 3 || scale != 1.0 {
            rings.push(
                selected
                    .iter()
                    .map(|&i| mesh.verts.new(points[i]))
                    .collect(),
            );
        }
    }
    let cap = mesh
        .faces_mut()
        .new(&rings[0].iter().rev().copied().collect::<Vec<_>>())?;
    mesh.faces[cap].material_index = color;
    let peak = mesh
        .verts
        .new(origin + v(0.13 * width, -0.12 * length, height));
    let last = &rings[rings.len() - 1];
    for (i, &vertex) in last.iter().enumerate() {
        let f = mesh
            .faces_mut()
            .new(&[vertex, last[(i + 1) % last.len()], peak])?;
        mesh.faces[f].material_index = top;
    }
    for pair in rings.windows(2) {
        for f in bridge_rings(mesh, &pair[0], &pair[1])? {
            mesh.faces[f].material_index = color;
        }
    }
    Ok(())
}

fn add_firepit(mesh: &mut BMesh, rng: &mut Random, lod: u8) -> Result<()> {
    rock(mesh, rng, lod, Vec3::ZERO, v(0.38, 0.38, 0.041), 0.0, 2, 2)?;
    for i in 0..11 {
        let angle = TAU * (i as f32 + rng.uniform(-0.12, 0.12)) / 11.0;
        let radius = rng.uniform(0.368, 0.408);
        let position = v(radius * angle.cos(), radius * angle.sin(), 0.0);
        let size = v(
            rng.uniform(0.132, 0.163),
            rng.uniform(0.128, 0.163),
            rng.uniform(0.145, 0.245),
        );
        let heading = angle + rng.uniform(-0.24, 0.24);
        let color = rng.choice(&[0, 0, 1]);
        rock(mesh, rng, lod, position, size, heading, color, 1)?;
    }
    let logs = [
        (v(-0.21, -0.14, 0.074), v(0.22, 0.14, 0.055)),
        (v(-0.15, 0.20, 0.053), v(0.17, -0.13, 0.117)),
        (v(-0.23, 0.02, 0.059), v(0.12, -0.20, 0.076)),
    ];
    for (start, end) in logs.into_iter().take(if lod < 4 { 3 } else { 2 }) {
        add_cylinder(
            mesh,
            start,
            end,
            0.043,
            3,
            Some(0.033),
            if lod < 3 { 6 } else { 4 },
            Some(2),
            Some(2),
            0.0,
            false,
        )?;
    }
    if lod < 3 {
        let embers = [
            (-0.11, 0.05),
            (-0.031, -0.078),
            (0.084, 0.035),
            (0.136, 0.104),
            (0.03, 0.139),
        ];
        for (x, y) in embers.into_iter().step_by(if lod == 0 { 1 } else { 2 }) {
            let size = v(0.028, 0.024, rng.uniform(0.022, 0.040));
            let heading = rng.uniform(0.0, TAU);
            rock(mesh, rng, lod, v(x, y, 0.038), size, heading, 4, 4)?;
        }
    }
    Ok(())
}

fn palette(entries: &[(&str, &str, f32, Option<&str>)]) -> Result<Vec<Material>> {
    entries
        .iter()
        .map(|&(name, color, roughness, surface)| {
            let wear_color = matches!(surface, Some("oak" | "bark")).then_some("D3A679");
            pbr_material(
                name,
                color,
                MaterialArgs {
                    roughness,
                    surface,
                    wear_color,
                    ..Default::default()
                },
            )
        })
        .collect()
}

pub fn create(options: impl Into<crate::BuildOptions>) -> Result<Asset> {
    let crate::BuildOptions { lod, bake_ao } = options.into();
    if !matches!(lod, 0 | 2 | 3 | 4) {
        return Err(format!("Hunter's hut has no LOD{lod}"));
    }
    let mut timber = bmesh::new();
    add_frame(&mut timber, &mut Random::new(21), lod)?;
    let frame = mesh_object(
        "Timber frame and lashings",
        &mut timber,
        &palette(&[
            ("Weathered bark", "76513A", 0.91, Some("bark")),
            ("Split timber", "986B43", 0.87, Some("oak")),
            ("Cut ends", "B28B60", 0.92, None),
            ("Flax lashings", "C5A772", 0.90, None),
            ("Dark timber", "5A3C2B", 0.95, Some("oak")),
        ])?,
        None,
        true,
    )?;
    let mut wear = Vec::new();
    if lod == 0 {
        // Restrict wear to cut ends so the long facets stay dark.
        let tips: Vec<_> = timber
            .edges
            .iter()
            .filter(|e| {
                e.link_faces
                    .iter()
                    .any(|&f| timber.faces[f].material_index == 2)
            })
            .map(|e| e.id)
            .collect();
        wear.push((
            0,
            edge_wear(
                &mut timber,
                &tips,
                0.04,
                WearArgs {
                    strength: 0.24,
                    variation: 0.85,
                    ..Default::default()
                },
            )?,
        ));
    }
    let mut thatch = bmesh::new();
    add_thatch(&mut thatch, &mut Random::new(62), lod)?;
    thatch.normal_update();
    let uv = thatch.loops.layers.uv.verify();
    let slope = (1.0 + (2.1 / EAVE).powi(2)).sqrt();
    for face in thatch.faces.iter() {
        if face.normal.z.abs() >= 0.3 {
            for &id in &face.loops {
                let point = thatch.verts[thatch.loops[id].vert].co;
                thatch.loops[id][uv].uv = Vec2::new(point.y, -point.x.abs() * slope);
            }
        }
    }
    let roof = mesh_object(
        "Layered reed thatch",
        &mut thatch,
        &palette(&[
            ("Reed lining", "75613F", 0.98, Some("reed")),
            ("Brown reeds", "A7753E", 0.93, Some("reed")),
            ("Dry reeds", "BC8947", 0.92, Some("reed")),
            ("Golden reeds", "C99C59", 0.90, Some("reed")),
            ("Straw tips", "DCB575", 0.92, Some("reed")),
        ])?,
        None,
        true,
    )?;
    let mut stone = bmesh::new();
    add_firepit(&mut stone, &mut Random::new(126), lod)?;
    let mut hearth = mesh_object(
        "Stone firepit",
        &mut stone,
        &palette(&[
            ("Basalt", "686763", 0.94, Some("stone")),
            ("Weathered stone", "8D8880", 0.93, Some("stone")),
            ("Ash", "474039", 0.98, None),
            ("Charred wood", "302722", 0.97, None),
            ("Embers", "C3582C", 0.89, None),
        ])?,
        None,
        true,
    )?;
    hearth.location = FIREPIT_POSITION;
    let mut objects = vec![frame, roof, hearth];
    bake_detail(
        &mut objects,
        0.36,
        DetailArgs {
            bake_ao,
            samples: 16,
            strength: 0.42,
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
    fn hut_reference_slots_and_positions() -> Result<()> {
        let cases = [
            (
                0,
                [
                    [980, 560, 730, 2088, 504],
                    [60, 3423, 495, 288, 0],
                    [165, 275, 64, 36, 200],
                ],
                [2613, 2395, 410],
                [
                    v(0.001121, -0.482074, 1.140185),
                    v(0.000749, 0.006167, 1.644886),
                    v(0.870402, -2.616919, 0.074117),
                ],
            ),
            (
                2,
                [
                    [350, 200, 438, 600, 180],
                    [60, 2170, 345, 243, 0],
                    [115, 193, 52, 36, 84],
                ],
                [1042, 1583, 276],
                [
                    v(0.002908, -0.380229, 0.975766),
                    v(-0.001204, 0.009452, 1.656074),
                    v(0.867269, -2.618362, 0.077834),
                ],
            ),
            (
                3,
                [
                    [264, 128, 84, 120, 84],
                    [0, 472, 60, 66, 0],
                    [65, 133, 30, 24, 0],
                ],
                [436, 349, 156],
                [
                    v(0.000436, -0.359369, 0.962208),
                    v(0.000452, 0.0, 1.573552),
                    v(0.869682, -2.63176, 0.087902),
                ],
            ),
            (
                4,
                [
                    [120, 28, 32, 36, 36],
                    [0, 94, 12, 12, 0],
                    [50, 104, 22, 16, 0],
                ],
                [168, 73, 124],
                [
                    v(0.000905, -0.590595, 1.117495),
                    v(0.000897, 0.0, 1.762444),
                    v(0.874182, -2.628291, 0.089753),
                ],
            ),
        ];
        for (lod, slots, vertices, averages) in cases {
            let asset = create(lod)?;
            assert_eq!(asset.objects.len(), 3);
            for (i, obj) in asset.objects.iter().enumerate() {
                let mesh = &obj.data;
                assert_eq!(mesh.vertices.len(), vertices[i]);
                let mut counts = [0; 5];
                for triangle in &mesh.loop_triangles {
                    counts[mesh.polygons[triangle.polygon_index].material_index] += 1;
                }
                assert_eq!(slots[i], counts, "LOD{lod} object {}", obj.name);
                let center =
                    mesh.vertices.iter().map(|x| x.co).sum::<Vec3>() / mesh.vertices.len() as f32;
                let world = obj.matrix_world().transform_point3(center);
                assert!(
                    world.distance(averages[i]) < 0.00002,
                    "LOD{lod} object {} centroid {world:?}",
                    obj.name
                );
            }
        }
        Ok(())
    }
}
