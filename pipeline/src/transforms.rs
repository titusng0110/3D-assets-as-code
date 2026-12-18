//! Rigid frames and mesh transformations.
use blender::{
    Result,
    bmesh::{ops, types::BMesh},
    bpy::types::Object,
};
use glam::{Mat3, Mat4, Vec3};
use std::collections::HashSet;

pub fn align_axis(direction: Vec3, up_hint: Vec3) -> Result<Mat3> {
    let z = direction.try_normalize().ok_or("invalid direction")?;
    let up = up_hint.try_normalize().ok_or("invalid up hint")?;
    let mut x = up.cross(z);
    if x.length() < 1e-6 {
        let i = (0..3)
            .min_by(|&i, &j| z[i].abs().total_cmp(&z[j].abs()))
            .unwrap();
        x = [Vec3::X, Vec3::Y, Vec3::Z][i].cross(z);
    }
    x = x.normalize();
    Ok(Mat3::from_cols(x, z.cross(x), z))
}
pub fn local_frame(origin: Vec3, forward: Vec3, up_hint: Vec3) -> Result<Mat4> {
    if !origin.is_finite() {
        return Err("invalid origin".into());
    }
    let mut m = Mat4::from_mat3(align_axis(forward, up_hint)?);
    m.w_axis = origin.extend(1.);
    Ok(m)
}
pub fn transform_vertices(
    mesh: &mut BMesh,
    vertices: &[usize],
    matrix: Mat4,
) -> Result<Vec<usize>> {
    let mut seen = HashSet::new();
    let ids: Vec<_> = vertices
        .iter()
        .copied()
        .filter(|&v| seen.insert(v))
        .collect();
    if !matrix.is_finite()
        || ids.iter().any(|&v| {
            !mesh.verts.contains(v) || !matrix.transform_point3(mesh.verts[v].co).is_finite()
        })
    {
        return Err("invalid transformation".into());
    }
    for &v in &ids {
        mesh.verts[v].co = matrix.transform_point3(mesh.verts[v].co)
    }
    Ok(ids)
}
pub fn mirror_geometry(
    mesh: &mut BMesh,
    verts: &[usize],
    edges: &[usize],
    faces: &[usize],
    axis: char,
    offset: f32,
    duplicate: bool,
) -> Result<(Vec<usize>, Vec<usize>, Vec<usize>)> {
    let i = "XYZ".find(axis).ok_or("expected X, Y or Z axis")?;
    let mut geom = ops::Geometry {
        verts: verts.to_vec(),
        edges: edges.to_vec(),
        faces: faces.to_vec(),
    };
    geom.complete(mesh)?;
    if !offset.is_finite()
        || geom
            .verts
            .iter()
            .any(|&v| !(offset * 2. - mesh.verts[v].co[i]).is_finite())
    {
        return Err("invalid offset".into());
    }
    if duplicate {
        let result = ops::duplicate(
            mesh,
            ops::DuplicateArgs {
                geom: geom.clone(),
                ..Default::default()
            },
        )?;
        for v in &mut geom.verts {
            *v = result.vert_map[v];
        }
        for e in &mut geom.edges {
            *e = result.edge_map[e];
        }
        for f in &mut geom.faces {
            *f = result.face_map[f];
        }
    } else {
        let e: HashSet<_> = geom.edges.iter().copied().collect();
        let f: HashSet<_> = geom.faces.iter().copied().collect();
        for &v in &geom.verts {
            if mesh.verts[v].link_edges.iter().any(|x| !e.contains(x))
                || mesh.verts[v].link_faces.iter().any(|x| !f.contains(x))
            {
                return Err("unselected geometry shares reflected vertices".into());
            }
        }
    }
    for &v in &geom.verts {
        let x = &mut mesh.verts[v].co[i];
        *x = 2. * offset - *x;
    }
    for &f in &geom.faces {
        mesh.normal_flip(f)
    }
    Ok((geom.verts, geom.edges, geom.faces))
}
pub fn set_pivot(obj: &mut Object, pivot: Vec3) -> Result<()> {
    let m = obj.matrix_world();
    if !pivot.is_finite() || !m.is_finite() || m.determinant() == 0. {
        return Err("noninvertible pivot transformation".into());
    }
    let delta = m.inverse().transform_point3(pivot);
    for v in &mut obj.data.vertices {
        v.co -= delta;
    }
    obj.location = pivot;
    Ok(())
}
