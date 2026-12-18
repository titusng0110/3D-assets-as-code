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

#[test]
fn authored_corner_normals_survive_updates() -> Result<()> {
    let mut mesh = Mesh::default();
    mesh.from_pydata(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[], &[vec![0, 1, 2]])?;
    let authored = Vec3::new(0., 0.6, 0.8);
    mesh.normals_split_custom_set(&[authored, Vec3::ZERO, Vec3::X])?;
    let expected = [authored, Vec3::Z, Vec3::X];
    assert_eq!(mesh.corner_normals, expected);
    mesh.update()?;
    assert_eq!(mesh.corner_normals, expected);
    let mut flipped = mesh.copy();
    flipped.flip_normals()?;
    assert_eq!(flipped.corner_normals, [authored, Vec3::X, Vec3::NEG_Z]);
    let mut copy = mesh.copy();
    copy.normals_split_custom_set_from_vertices(&[Vec3::Y; 3])?;
    copy.update()?;
    assert_eq!(copy.corner_normals, [Vec3::Y; 3]);
    copy.transform(Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2))?;
    assert!(
        copy.corner_normals
            .iter()
            .all(|n| n.abs_diff_eq(Vec3::NEG_X, 1e-6))
    );
    mesh.vertices[2].co = Vec3::Z;
    mesh.update()?;
    assert_eq!(mesh.corner_normals, [authored, Vec3::NEG_Y, Vec3::X]);
    mesh.from_pydata(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[], &[vec![0, 1, 2]])?;
    assert_eq!(mesh.corner_normals, [Vec3::Z; 3]);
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
