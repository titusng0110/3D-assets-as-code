//! Reference observations from bpy 5.3.1 (6dba84d904e6).
use blender::{
    Result,
    bmesh::{new, ops::*, types::BMesh},
    bpy::types::*,
};
use glam::{Mat4, Vec2, Vec3};

fn patch() -> Result<BMesh> {
    let mut m = new();
    for i in 0..9 {
        m.verts
            .new(Vec3::new((i % 3) as f32 - 1., (i / 3) as f32 - 1., 0.));
    }
    for a in [0, 1, 3, 4] {
        m.faces_mut().new(&[a, a + 1, a + 4, a + 3])?;
    }
    m.normal_update();
    Ok(m)
}

#[test]
fn bmesh_adjacency_and_removal() -> Result<()> {
    let mut m = patch()?;
    assert_eq!(m.edges[0].verts, [3, 0]);
    assert_eq!(m.faces[0].edges, [1, 2, 3, 0]);
    assert_eq!(m.faces.get(&[3, 4, 1, 0]), Some(0));
    assert!(m.faces_mut().new(&[3, 4, 1, 0]).is_err());
    assert_eq!(m.verts[4].index, -1);
    assert!(!m.verts[4].is_boundary(&m) && m.verts[4].is_manifold(&m));
    assert!(m.verts[0].is_boundary(&m) && m.verts[0].is_manifold(&m));
    assert!(m.edges[2].is_contiguous(&m));
    assert_eq!(m.edges[2].calc_face_angle_signed(&m)?, 0.);
    assert_eq!(m.loops[0].calc_normal(&m), -Vec3::Z);
    assert_eq!(m.edges[1].calc_tangent(&m, 0)?, Vec3::Y);
    assert_eq!(
        m.faces[0].calc_center_median_weighted(&m),
        Vec3::new(-0.5, -0.5, 0.)
    );
    assert_eq!(m.faces[0].calc_area(&m), 1.);
    assert_eq!(m.faces[0].calc_perimeter(&m), 4.);
    assert_eq!(m.verts[4].calc_shell_factor(&m), 1.);
    assert_eq!(m.calc_loop_triangles()?.len(), 8);
    let mut copy = m.copy();
    m.verts_mut().remove(0)?;
    m.verts.index_update();
    assert_eq!(m.verts[1].index, 0);
    assert!(!m.verts[0].is_valid && !m.faces[0].is_valid && !m.loops[0].is_valid);
    assert!(m.edges[2].is_boundary());
    for l in m.loops.iter() {
        assert_eq!(m.loops[l.link_loop_radial_next].link_loop_radial_prev, l.id);
        assert_eq!(m.loops[l.link_loop_prev].link_loop_next, l.id);
    }
    assert_eq!(copy.verts.len(), 9);
    copy.clear();
    assert!(copy.faces.is_empty());
    Ok(())
}
#[test]
fn uv_seam_survives_conversion_and_flip() -> Result<()> {
    let mut m = patch()?;
    let layer = m.loops.layers.uv.verify();
    for l in m.loops.iter_mut() {
        l[layer].uv = Vec2::new(l.face as f32, l.vert as f32);
    }
    m.normal_flip(1);
    assert_eq!(m.faces[1].verts, [1, 4, 5, 2]);
    assert!(!m.edges[2].is_contiguous(&m));
    m.faces[1].material_index = 2;
    let mut mesh = Mesh::default();
    m.to_mesh(&mut mesh)?;
    assert_eq!(mesh.loop_triangles[2].polygon_index, 1);
    assert_eq!(mesh.uv_layers[0][1], Vec2::new(0., 1.));
    assert_eq!(mesh.uv_layers[0][4], Vec2::new(1., 1.));
    mesh.flip_normals()?;
    for (p, f) in mesh.polygons.iter().enumerate() {
        for i in f.loop_start..f.loop_start + f.loop_total {
            let l = &mesh.loops[i];
            assert!(mesh.edges[l.edge_index].vertices.contains(&l.vertex_index));
            assert_eq!(
                mesh.uv_layers[0][i],
                Vec2::new(p as f32, l.vertex_index as f32)
            );
        }
    }
    assert!(mesh.validate_material_indices());
    assert!(!mesh.validate_material_indices());
    Ok(())
}
#[test]
fn bvh_polygon_hits_and_tangent_frame() -> Result<()> {
    let mut m = patch()?;
    let layer = m.loops.layers.uv.verify();
    for l in m.loops.iter_mut() {
        l[layer].uv = m.verts[l.vert].co.truncate()
    }
    let mut o = Object::default();
    m.to_mesh(&mut o.data)?;
    let p = Vec3::new(0.5, 0.5, 1.);
    assert_eq!(o.ray_cast(p, -Vec3::Z, 2.)?.3, 3);
    assert_eq!(o.closest_point_on_mesh(p, 2.)?.3, 3);
    assert!(!o.ray_cast(p, Vec3::Z, 2.)?.0);
    o.data.calc_tangents()?;
    for l in &o.data.loops {
        assert!(l.tangent.distance(Vec3::X) < 1e-6);
        assert_eq!(l.bitangent_sign, 1.);
    }
    o.data.free_tangents();
    assert_eq!(o.data.calc_smooth_groups(false)?.1, 4);
    o.data.set_sharp_from_angle(0.5)?;
    assert_eq!(o.data.calc_smooth_groups(false)?.1, 1);
    o.data.transform(Mat4::from_translation(Vec3::Z))?;
    assert_eq!(o.bound_box()[0], Vec3::new(-1., -1., 1.));
    Ok(())
}
#[test]
fn hull_winding_and_volume() -> Result<()> {
    let mut m = new();
    for p in [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z, Vec3::splat(0.2)] {
        m.verts.new(p);
    }
    let out = convex_hull(
        &mut m,
        ConvexHullArgs {
            input: Geometry {
                verts: (0..5).collect(),
                ..Default::default()
            },
            ..Default::default()
        },
    )?;
    assert_eq!(out.geom_unused.verts, [4]);
    assert_eq!(out.geom.faces.len(), 4);
    assert!((m.calc_volume(true)? - 1. / 6.).abs() < 1e-6);
    assert!(
        m.edges
            .iter()
            .all(|e| e.is_convex(&m) && e.is_contiguous(&m))
    );
    Ok(())
}
#[test]
fn spin_grid_and_region() -> Result<()> {
    let mut m = patch()?;
    let result = region_extend(
        &m,
        RegionExtendArgs {
            geom: Geometry {
                faces: vec![0],
                ..Default::default()
            },
            use_faces: true,
            ..Default::default()
        },
    )?;
    assert_eq!(result.geom.faces, vec![1, 2]);
    let r = spin(
        &mut m,
        SpinArgs {
            geom: Geometry {
                edges: vec![0],
                ..Default::default()
            },
            steps: 2,
            angle: std::f32::consts::FRAC_PI_2,
            axis: Vec3::Y,
            ..Default::default()
        },
    )?;
    assert_eq!(r.geom_last.verts, vec![11, 12]);
    assert_eq!(m.faces[4].verts, [0, 3, 10, 9]);
    assert!(m.verts[11].co.distance(Vec3::new(0., -1., 1.)) < 1e-6);
    Ok(())
}
#[test]
fn topology_only_offset_and_wireframe() -> Result<()> {
    let mut m = patch()?;
    let r = offset_edgeloops(
        &mut m,
        OffsetEdgeloopsArgs {
            edges: vec![2, 8],
            ..Default::default()
        },
    )?;
    assert_eq!((r.edges.len(), m.verts.len(), m.faces.len()), (4, 15, 8));
    let mut m = patch()?;
    let f = wireframe(
        &mut m,
        WireframeArgs {
            faces: vec![0],
            thickness: 0.1,
            use_boundary: true,
            ..Default::default()
        },
    )?;
    assert_eq!(f.faces.len(), 16);
    assert_eq!(m.faces[4].verts, [17, 20, 11, 9]);
    assert!((m.verts[17].co.x + 0.9646447).abs() < 1e-6);
    Ok(())
}

// Observations from Mesh.corner_normals after each operation on Blender 5.3.1.
// Compare the decoded directions, allowing for the signed 16-bit angle encoding.
fn assert_directions(actual: &[Vec3], expected: &[Vec3]) {
    assert_eq!(actual.len(), expected.len());
    for (i, (&a, &b)) in actual.iter().zip(expected).enumerate() {
        assert!(a.abs_diff_eq(b, 6e-5), "corner {i}: {a:?} vs {b:?}");
    }
}

#[test]
fn authored_corner_normals_survive_updates() -> Result<()> {
    let mut mesh = Mesh::default();
    mesh.from_pydata(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[], &[vec![0, 1, 2]])?;
    let authored = Vec3::new(0., 0.6, 0.8);
    mesh.normals_split_custom_set(&[authored, Vec3::ZERO, Vec3::X])?;
    let expected = [authored, Vec3::Z, Vec3::X];
    assert_directions(&mesh.corner_normals, &expected);
    let original = mesh.corner_normals.clone();
    mesh.update()?;
    assert_eq!(mesh.corner_normals, original);
    let mut flipped = mesh.copy();
    flipped.flip_normals()?;
    assert_directions(
        &flipped.corner_normals,
        &[
            Vec3::new(0.6, 0., -0.8),
            Vec3::new(-0.7071338, -0.7070799, 0.),
            Vec3::NEG_Z,
        ],
    );
    flipped.flip_normals()?;
    assert_eq!(flipped.corner_normals, original);
    let mut copy = mesh.copy();
    copy.normals_split_custom_set_from_vertices(&[Vec3::Y; 3])?;
    copy.update()?;
    assert_directions(&copy.corner_normals, &[Vec3::Y; 3]);
    copy.transform(Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2))?;
    assert_directions(&copy.corner_normals, &[Vec3::NEG_X; 3]);
    mesh.vertices[2].co = Vec3::Z;
    mesh.update()?;
    assert_directions(
        &mesh.corner_normals,
        &[Vec3::new(0., -0.8, 0.6), Vec3::NEG_Y, Vec3::X],
    );
    mesh.from_pydata(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[], &[vec![0, 1, 2]])?;
    assert_eq!(mesh.corner_normals, [Vec3::Z; 3]);
    Ok(())
}

#[test]
fn custom_normals_follow_each_corner_after_scale_and_flip() -> Result<()> {
    let mut mesh = Mesh::default();
    mesh.from_pydata(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[], &[vec![0, 1, 2]])?;
    let authored = Vec3::new(0., 0.6, 0.8);
    mesh.normals_split_custom_set(&[authored; 3])?;
    mesh.transform(Mat4::from_scale(Vec3::new(1., 2., 1.)))?;
    assert_directions(
        &mesh.corner_normals,
        &[
            authored,
            Vec3::new(0.1633901, 0.5773442, 0.7999859),
            Vec3::new(0.1097029, 0.589905, 0.7999859),
        ],
    );
    let scaled = mesh.corner_normals.clone();
    mesh.flip_normals()?;
    assert_directions(
        &mesh.corner_normals,
        &[
            Vec3::new(0.6, 0., -0.8),
            Vec3::new(-0.3619348, 0.4785665, -0.7999859),
            Vec3::new(-0.4433221, -0.4043367, -0.7999859),
        ],
    );
    mesh.flip_normals()?;
    assert_eq!(mesh.corner_normals, scaled);
    Ok(())
}

#[test]
fn custom_normals_use_the_whole_smooth_fan_until_split() -> Result<()> {
    let mut mesh = Mesh::default();
    mesh.from_pydata(
        &[Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z],
        &[],
        &[vec![0, 1, 2], vec![0, 3, 1]],
    )?;
    mesh.set_sharp_from_angle(std::f32::consts::PI)?;
    let authored = Vec3::new(0., 0.6, 0.8);
    mesh.normals_split_custom_set(&[authored; 6])?;
    let mut split = mesh.copy();
    mesh.transform(Mat4::from_scale(Vec3::new(1., 2., 1.)))?;
    let shared = Vec3::new(-0.0205374, 0.462583, 0.8863381);
    assert_directions(
        &mesh.corner_normals,
        &[
            authored,
            shared,
            Vec3::new(0.1097029, 0.589905, 0.7999859),
            authored,
            authored,
            shared,
        ],
    );
    mesh.flip_normals()?;
    let a = Vec3::new(0., -0.4808913, -0.8767802);
    let b = Vec3::new(0.0763971, -0.3908765, -0.9172671);
    assert_directions(
        &mesh.corner_normals,
        &[
            a,
            Vec3::new(-0.3619348, 0.4785665, -0.7999859),
            b,
            a,
            b,
            Vec3::new(-0.5657066, -0.5999804, 0.565685),
        ],
    );
    let directions = [authored, authored, authored, Vec3::X, Vec3::X, Vec3::X];
    split.normals_split_custom_set(&directions)?;
    split.update()?;
    assert_directions(&split.corner_normals, &directions);
    assert!(
        split
            .edges
            .iter()
            .any(|e| e.use_edge_sharp && e.vertices.contains(&0) && e.vertices.contains(&1))
    );
    Ok(())
}

#[test]
fn recalc_open_patch_uses_mesh_order_and_only_flips_selected_faces() -> Result<()> {
    for (selection, expected) in [
        (&[1, 0][..], [1., 1.]),
        (&[0, 1][..], [1., 1.]),
        (&[1][..], [1., 1.]),
        (&[0][..], [1., -1.]),
    ] {
        let mut m = new();
        for v in [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y] {
            m.verts.new(v);
        }
        m.faces_mut().new(&[0, 1, 2])?;
        m.faces_mut().new(&[0, 3, 2])?;
        m.normal_update();
        recalc_face_normals(&mut m, selection)?;
        assert_eq!(
            [m.faces[0].normal.z, m.faces[1].normal.z],
            expected,
            "{selection:?}"
        );
    }
    Ok(())
}

#[test]
fn recalc_folded_patch_finds_outward_side_without_a_closed_volume() -> Result<()> {
    for (height, z) in [(-2., 1.), (2., -1.)] {
        let mut m = new();
        for v in [
            Vec3::ZERO,
            Vec3::X,
            Vec3::X + Vec3::Y,
            Vec3::Y + height * Vec3::Z,
        ] {
            m.verts.new(v);
        }
        m.faces_mut().new(&[0, 1, 2])?;
        m.faces_mut().new(&[0, 3, 2])?;
        m.normal_update();
        recalc_face_normals(&mut m, &[0, 1])?;
        assert_eq!(m.faces[0].normal, z * Vec3::Z);
        assert!(m.faces[1].normal.distance(Vec3::new(-2., 2., z) / 3.) < 1e-6);
    }
    Ok(())
}

#[test]
fn custom_normals_use_first_loop_as_reference_on_closed_fans() -> Result<()> {
    let mut mesh = Mesh::default();
    mesh.from_pydata(
        &[0.7 * Vec3::Z, Vec3::X, Vec3::Y, -Vec3::X, -Vec3::Y],
        &[],
        &[vec![0, 1, 2], vec![0, 2, 3], vec![0, 3, 4], vec![0, 4, 1]],
    )?;
    mesh.set_sharp_from_angle(std::f32::consts::PI)?;
    mesh.normals_split_custom_set_from_vertices(&[Vec3::new(0., 0.6, 0.8); 5])?;
    let apex = |m: &Mesh| [0, 3, 6, 9].map(|i| m.corner_normals[i]);
    assert_directions(
        &apex(&mesh),
        &[Vec3::new(-0.0000288, 0.6000218, 0.7999836); 4],
    );
    mesh.transform(Mat4::from_scale(Vec3::new(1., 2., 1.)))?;
    assert_directions(
        &apex(&mesh),
        &[Vec3::new(-0.0000272, 0.5672104, 0.8235729); 4],
    );
    mesh.flip_normals()?;
    assert_directions(
        &apex(&mesh),
        &[Vec3::new(0.3180099, -0.0000153, -0.9480874); 4],
    );
    Ok(())
}
