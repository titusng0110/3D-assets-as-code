//! Wooden barrel with a recessed plank lid, fitted hoops and twelve staves.
use pipeline::prelude::*;
use std::f32::consts::TAU;

const STAVES: [usize; 12] = [0, 2, 1, 0, 1, 2, 0, 1, 0, 2, 1, 0];
const GROOVE: usize = 3;
const IRON: usize = 4;
const HOOPS: [f32; 2] = [0.175, 0.725];
const HALF_BAND: f32 = 0.041;
/// [Height, radius] in metres. Both the staves and the hoops follow this profile.
const BODY_PROFILE: [[f32; 2]; 9] = [
    [0.000, 0.298],
    [0.012, 0.315],
    [0.090, 0.334],
    [0.240, 0.368],
    [0.450, 0.385],
    [0.660, 0.368],
    [0.810, 0.334],
    [0.888, 0.315],
    [0.900, 0.298],
];

fn add_body(mesh: &mut BMesh, angles: &[f32], detailed: bool) -> Result<()> {
    let mut profile = if detailed {
        let mut rows = BODY_PROFILE.to_vec();
        // Sample the wood 2 mm beyond each metal edge for the contact shadow.
        for center in HOOPS {
            for side in [-1., 1.] {
                let z = center + side * (HALF_BAND + 0.002);
                rows.push([z, sample_profile(&BODY_PROFILE, z)?[0]]);
            }
        }
        rows.sort_by(|a, b| a[0].total_cmp(&b[0]));
        rows
    } else {
        [0, 2, 3, 4, 5, 6, 8].map(|i| BODY_PROFILE[i]).to_vec()
    };
    profile.splice(0..0, [[0.029, 0.264], [BODY_PROFILE[0][0], 0.269]]);
    profile.extend([[BODY_PROFILE[8][0], 0.269], [0.854, 0.264]]);
    let mut rings = Vec::with_capacity(profile.len());
    for (row, &[z, radius]) in profile.iter().enumerate() {
        let mut radii = vec![radius; angles.len()];
        if detailed && (2..profile.len() - 2).contains(&row) {
            for r in radii.iter_mut().step_by(3) {
                *r -= 0.005;
            }
        }
        rings.push(add_ring(mesh, angles, &radii, z)?);
    }
    let (_, walls, _) = close_loft(mesh, &rings, GROOVE, Some(1), None, false)?;
    for (row, faces) in walls.iter().enumerate() {
        for (i, &face) in faces.iter().enumerate() {
            if row != 0 && row != walls.len() - 1 && (!detailed || i % 3 == 1) {
                mesh.faces[face].material_index = STAVES[if detailed { i / 3 } else { i }];
            }
        }
    }
    Ok(())
}

fn clip_at_x(outline: &[Vec3], x: f64, side: f64) -> Vec<Vec3> {
    let mut clipped = Vec::new();
    let Some(mut start) = outline.last().copied() else {
        return clipped;
    };
    for &end in outline {
        let inside = side * (end.x as f64 - x) >= 0.;
        if (side * (start.x as f64 - x) >= 0.) != inside {
            let t = ((x - start.x as f64) / (end.x as f64 - start.x as f64)) as f32;
            clipped.push(start.lerp(end, t));
        }
        if inside {
            clipped.push(end);
        }
        start = end;
    }
    clipped
}

fn add_lid(mesh: &mut BMesh, angles: &[f64]) -> Result<()> {
    let outline: Vec<_> = angles
        .iter()
        .map(|&a| Vec3::new(0.260 * a.cos() as f32, 0.260 * a.sin() as f32, 0.879))
        .collect();
    let cuts = [-0.270, -0.159, -0.054, 0.071, 0.167, 0.270];
    for (cut, color) in cuts.windows(2).zip([1, 0, 2, 0, 1]) {
        let plank = clip_at_x(
            &clip_at_x(&outline, cut[0] + 0.0015, 1.),
            cut[1] - 0.0015,
            -1.,
        );
        add_panel(
            mesh,
            &plank,
            Vec3::NEG_Z * 0.024,
            color,
            Some(GROOVE),
            Some(GROOVE),
        )?;
    }
    Ok(())
}

fn add_hoop(mesh: &mut BMesh, angles: &[f32], center: f32, detailed: bool) -> Result<()> {
    let mut section = vec![
        (-HALF_BAND, -0.009),
        (-HALF_BAND, 0.016),
        (HALF_BAND, 0.016),
        (HALF_BAND, -0.009),
    ];
    if detailed {
        // Support a narrow wear gradient without lightening the middle of the hoop.
        section.splice(2..2, [(-0.024, 0.016), (0.024, 0.016)]);
    }
    let mut rings = Vec::new();
    for (offset, thickness) in section {
        let z = center + offset;
        let radius = sample_profile(&BODY_PROFILE, z)?[0] + thickness;
        rings.push(add_ring(mesh, angles, &vec![radius; angles.len()], z)?);
    }
    for i in 0..rings.len() {
        for face in bridge_rings(mesh, &rings[i], &rings[(i + 1) % rings.len()])? {
            mesh.faces[face].material_index = IRON;
        }
    }
    if detailed {
        let mut outer = Vec::new();
        for ring in [&rings[1], &rings[rings.len() - 2]] {
            for i in 0..ring.len() {
                outer.push(
                    mesh.edges
                        .get([ring[i], ring[(i + 1) % ring.len()]])
                        .ok_or("Missing hoop edge")?,
                );
            }
        }
        bevel_edges(mesh, &outer, 0.005, 1)?;
    }
    Ok(())
}

pub fn create(options: impl Into<crate::BuildOptions>) -> Result<Asset> {
    let crate::BuildOptions { lod, bake_ao } = options.into();
    if !matches!(lod, 0 | 4) {
        return Err(format!("Unsupported barrel LOD {lod}"));
    }
    let oak = |name: &str, color: &str| {
        pbr_material(
            name,
            color,
            MaterialArgs {
                surface: Some("oak"),
                wear_color: Some("DDA873"),
                ..Default::default()
            },
        )
    };
    let materials = [
        oak("Oak", "A76B38")?,
        oak("Dark oak", "91592F")?,
        oak("Light oak", "B97F49")?,
        pbr_material(
            "Recessed oak",
            "633C25",
            MaterialArgs {
                roughness: 0.85,
                ..Default::default()
            },
        )?,
        pbr_material(
            "Iron",
            "697680",
            MaterialArgs {
                metallic: 0.85,
                roughness: 0.48,
                surface: Some("iron"),
                wear_color: Some("C7CCD1"),
                ..Default::default()
            },
        )?,
    ];
    let detailed = lod == 0;
    let mut mesh = bmesh::new();
    let mut angles = Vec::new();
    for stave in 0..STAVES.len() {
        for offset in [0., 0.035, 0.965] {
            angles.push(std::f64::consts::TAU * (stave as f64 + offset) / STAVES.len() as f64);
            if !detailed {
                break;
            }
        }
    }
    // Preserve the sign of the clipped plank centres at the cylindrical UV seam.
    let ring: Vec<_> = angles.iter().map(|&a| a as f32).collect();
    add_body(&mut mesh, &ring, detailed)?;
    add_lid(&mut mesh, &angles)?;
    let count = if detailed { 24 } else { STAVES.len() };
    let hoop_angles: Vec<_> = (0..count).map(|i| TAU * i as f32 / count as f32).collect();
    for center in HOOPS {
        add_hoop(&mut mesh, &hoop_angles, center, detailed)?;
    }

    // Keep the grain vertical through the bulge. Wrap the seam inside one groove.
    let uv = mesh.loops.layers.uv.verify();
    mesh.normal_update();
    for face in mesh.faces.iter() {
        if face.normal.z.abs() > 0.8 {
            continue;
        }
        let center = face.calc_center_median(&mesh);
        let angle = center.y.atan2(center.x);
        for &id in &face.loops {
            let co = mesh.verts[mesh.loops[id].vert].co;
            let mut a = co.y.atan2(co.x);
            a += ((angle - a) / TAU).round() * TAU;
            mesh.loops[id][uv].uv = Vec2::new(a / TAU * 2.34, co.z);
        }
    }
    let mut wear = Vec::new();
    if detailed {
        let edges: Vec<_> = mesh
            .edges
            .iter()
            .filter(|e| {
                e.link_faces
                    .iter()
                    .all(|&f| mesh.faces[f].material_index == IRON)
                    || e.verts.iter().all(|&v| {
                        let co = mesh.verts[v].co;
                        co.z > 0.881 && co.truncate().length() > 0.28
                    })
            })
            .map(|e| e.id)
            .collect();
        wear.push((
            0,
            edge_wear(
                &mut mesh,
                &edges,
                0.011,
                WearArgs {
                    strength: 0.78,
                    variation: 0.72,
                    ..Default::default()
                },
            )?,
        ));
    }
    let mut objects = vec![mesh_object("Barrel", &mut mesh, &materials, None, false)?];
    bake_detail(
        &mut objects,
        0.065,
        DetailArgs {
            bake_ao,
            samples: 32,
            strength: if detailed { 0.74 } else { 0.32 },
            ..Default::default()
        },
        &wear,
    )?;
    Ok(Asset { objects })
}

#[test]
fn blender_barrel_geometry() -> Result<()> {
    for (lod, vertices, tris, diameter) in [(0, 1100, 2176, 0.7698707), (4, 284, 544, 0.77)] {
        let asset = create(lod)?;
        let mesh = &asset.objects[0].data;
        assert_eq!(mesh.vertices.len(), vertices);
        assert_eq!(mesh.loop_triangles.len(), tris);
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for v in &mesh.vertices {
            lo = lo.min(v.co);
            hi = hi.max(v.co);
        }
        assert!(lo.z.abs() < 1e-6);
        assert!((hi - lo).distance(Vec3::new(diameter, diameter, 0.9)) < 1e-6);
    }
    Ok(())
}
