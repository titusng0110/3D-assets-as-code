//! Deterministic edge wear and local ambient accessibility.
use crate::random::Random;
use blender::{
    Result,
    bmesh::types::BMesh,
    bpy::types::Object,
    mathutils::{VectorExt, bvhtree::BVHTree},
};
use glam::{Mat3, Vec3};
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    f32::consts::{FRAC_PI_2, PI},
};

#[derive(Clone, Copy)]
pub struct WearArgs {
    pub strength: f32,
    pub min_angle: f32,
    pub variation: f32,
    pub seed: u64,
}
impl Default for WearArgs {
    fn default() -> Self {
        Self {
            strength: 1.,
            min_angle: 35f32.to_radians(),
            variation: 0.35,
            seed: 0,
        }
    }
}
fn unit(x: f32) -> bool {
    (0.0..=1.0).contains(&x)
}

/// Return weights in live vertex order. Only convex selected edges seed
/// wear; the multi-source walk never jumps a gap between components.
pub fn edge_wear(
    mesh: &mut BMesh,
    edges: &[usize],
    distance: f32,
    args: WearArgs,
) -> Result<Vec<f32>> {
    let WearArgs {
        strength,
        min_angle,
        variation,
        seed,
    } = args;
    if !distance.is_finite()
        || distance <= 0.
        || !unit(strength)
        || !unit(variation)
        || !(0.0..PI).contains(&min_angle)
    {
        return Err("invalid edge wear arguments".into());
    }
    if edges.iter().any(|&e| !mesh.edges.contains(e)) {
        return Err("wear edge is not in mesh".into());
    }
    mesh.normal_update();
    let mut weights = vec![0f32; mesh.verts.capacity_slots()];
    // Positive finite IEEE-754 bit patterns preserve numeric order in the heap.
    let mut queue = BinaryHeap::new();
    for &id in edges {
        let edge = &mesh.edges[id];
        if !edge.is_contiguous(mesh) || edge.calc_length(mesh) == 0. {
            continue;
        }
        let Ok(angle) = edge.calc_face_angle_signed(mesh) else {
            continue;
        };
        if angle <= min_angle {
            continue;
        }
        for v in edge.verts {
            queue.push(((angle / FRAC_PI_2).min(1.).to_bits(), Reverse(v)))
        }
    }
    while let Some((bits, Reverse(v))) = queue.pop() {
        let strength = f32::from_bits(bits);
        if strength <= weights[v] {
            continue;
        }
        weights[v] = strength;
        for &id in &mesh.verts[v].link_edges {
            let e = &mesh.edges[id];
            let other = e.other_vert(v).ok_or("invalid edge linkage")?;
            let candidate = strength - e.calc_length(mesh) / distance;
            if candidate > weights[other] {
                queue.push((candidate.to_bits(), Reverse(other)))
            }
        }
    }
    let mut rng = Random::new(seed);
    Ok(mesh
        .verts
        .iter()
        .map(|v| strength * weights[v.id] * (1. - variation * rng.random() as f32))
        .collect())
}

#[derive(Clone, Copy)]
pub struct DetailArgs {
    /// Skip visibility rays and retain independent edge wear when false.
    pub bake_ao: bool,
    pub samples: usize,
    pub strength: f32,
    pub bias: f32,
}
impl Default for DetailArgs {
    fn default() -> Self {
        Self {
            bake_ao: true,
            samples: 12,
            strength: 0.5,
            bias: 0.0001,
        }
    }
}
fn hemisphere(samples: usize) -> Vec<Vec3> {
    let golden_angle = std::f64::consts::PI * (3. - 5f64.sqrt());
    (0..samples)
        .map(|i| {
            let r = ((i as f64 + 0.5) / samples as f64).sqrt();
            let (sin, cos) = (i as f64 * golden_angle).sin_cos();
            Vec3::new(
                (r * cos) as f32,
                (r * sin) as f32,
                (1. - r * r).sqrt() as f32,
            )
        })
        .collect()
}

/// Trace all objects together in world space. The return value contains raw
/// accessibility; the packed vertex data contains strength-adjusted values.
pub fn bake_detail(
    objects: &mut [Object],
    distance: f32,
    args: DetailArgs,
    wear: &[(usize, Vec<f32>)],
) -> Result<Vec<Vec<f32>>> {
    let DetailArgs {
        bake_ao,
        samples,
        strength,
        bias,
    } = args;
    if objects.is_empty()
        || !distance.is_finite()
        || samples == 0
        || !bias.is_finite()
        || bias <= 0.
        || bias >= distance
        || !unit(strength)
    {
        return Err("invalid bake_detail arguments".into());
    }
    let mut wear_by_object = vec![None; objects.len()];
    for (index, values) in wear {
        let obj = objects.get(*index).ok_or("invalid wear receiver")?;
        if values.len() != obj.data.vertices.len()
            || values.iter().any(|&x| !unit(x))
            || wear_by_object[*index].is_some()
        {
            return Err("expected a single normalized wear value per receiver vertex".into());
        }
        wear_by_object[*index] = Some(values);
    }
    let byte = |value: f32| (255. * value).round_ties_even() as u8;
    if !bake_ao {
        // With no wear, omit the optional vertex attribute altogether.
        for (obj, wear) in objects.iter_mut().zip(wear_by_object) {
            let detail = &mut obj.data.detail;
            detail.clear();
            if let Some(weights) = wear {
                detail.extend(weights.iter().map(|&w| [255, byte(w), 0, 255]));
            }
        }
        return Ok(objects
            .iter()
            .map(|o| vec![1.; o.data.vertices.len()])
            .collect());
    }
    let vertex_count = objects.iter().map(|o| o.data.vertices.len()).sum();
    let triangle_count = objects.iter().map(|o| o.data.loop_triangles.len()).sum();
    let mut points = Vec::with_capacity(vertex_count);
    let mut triangles = Vec::with_capacity(triangle_count);
    for obj in objects.iter() {
        let offset = points.len();
        let transform = obj.matrix_world();
        if !transform.is_finite() || transform.determinant() == 0. {
            return Err("singular or invalid object transform".into());
        }
        for vertex in &obj.data.vertices {
            points.push(transform.transform_point3(vertex.co));
        }
        triangles.extend(
            obj.data
                .loop_triangles
                .iter()
                .map(|t| t.vertices.map(|v| offset + v)),
        );
    }
    let tree = BVHTree::FromPolygons(&points, &triangles, true, 0.)?;
    drop(triangles);
    let rays = hemisphere(samples);
    let mut accessibility = Vec::with_capacity(objects.len());
    let mut start = 0;
    for (obj, wear) in objects.iter_mut().zip(wear_by_object) {
        let normal_matrix = Mat3::from_mat4(obj.matrix_world()).inverse().transpose();
        let count = obj.data.vertices.len();
        let mut exposure = Vec::with_capacity(count);
        let detail = &mut obj.data.detail;
        detail.clear();
        detail.reserve(count);
        for i in 0..count {
            let normal = (normal_matrix * obj.data.vertices[i].normal).normalize_or_zero();
            let origin = points[start + i] + normal * bias;
            let frame = Mat3::from_quat(normal.to_track_quat('Z', 'Y'));
            let mut blocked = 0.;
            for &ray in &rays {
                if let Some((_, _, _, d)) = tree.ray_cast(origin, frame * ray, distance) {
                    blocked += (1. - d / distance).max(0.);
                }
            }
            let access = (1. - blocked / samples as f32).max(0.);
            exposure.push(access);
            detail.push([
                byte(1. - strength * (1. - access)),
                byte(wear.map_or(0., |w| w[i])),
                0,
                255,
            ]);
        }
        accessibility.push(exposure);
        start += count;
    }
    Ok(accessibility)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{add_box, bevel_edges};
    use blender::bmesh;
    #[test]
    fn wear_matches_blender_box_and_compacts_removed_vertices() -> Result<()> {
        let mut m = bmesh::new();
        let v = add_box(&mut m, Vec3::ZERO, Vec3::ONE, 0, Mat3::IDENTITY, false)?;
        let e = m.edges.get([v[4], v[5]]).unwrap();
        let args = WearArgs {
            strength: 0.6,
            variation: 0.,
            ..Default::default()
        };
        let mask = edge_wear(&mut m, &[e], 2., args)?;
        for (actual, expected) in mask.into_iter().zip([0.3, 0.3, 0., 0., 0.6, 0.6, 0.3, 0.3]) {
            assert!((actual - expected).abs() < 1e-5)
        }
        let f = bevel_edges(&mut m, &[e], 0.1, 1)?[0];
        let edges = m.faces[f].edges.clone();
        let mask = edge_wear(&mut m, &edges, 0.1, args)?;
        assert_eq!(mask.len(), 10);
        assert!(mask.iter().any(|&w| w > 0.));
        assert!(edge_wear(&mut m, &[e], 0.1, args).is_err());
        Ok(())
    }
}

#[test]
fn exposure_matches_blender_transformed_roof() -> Result<()> {
    fn plane(radius: f32) -> Result<Object> {
        let mut obj = Object::default();
        let vertices = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(x, y)| Vec3::new(x * radius, y * radius, 0.));
        obj.data.from_pydata(&vertices, &[], &[vec![0, 1, 2, 3]])?;
        Ok(obj)
    }
    let mut objects = [plane(0.1)?, plane(3.)?];
    objects[1].location.z = 0.1;
    let args = DetailArgs {
        samples: 24,
        ..Default::default()
    };
    let weights = [(0, vec![1.; 4])];
    let access = bake_detail(&mut objects, 1., args, &weights)?;
    for &v in &access[0] {
        assert!((v - 0.1874685).abs() < 1e-5)
    }
    assert_eq!(access[1], [1.; 4]);
    assert_eq!(objects[0].data.detail, [[151, 255, 0, 255]; 4]);
    let skip = DetailArgs {
        bake_ao: false,
        ..args
    };
    assert_eq!(bake_detail(&mut objects, 1., skip, &weights)?, [[1.; 4]; 2]);
    assert_eq!(objects[0].data.detail, [[255, 255, 0, 255]; 4]);
    assert!(objects[1].data.detail.is_empty());
    objects[1].location.x = 5.;
    assert_eq!(bake_detail(&mut objects, 1., args, &weights)?[0], [1.; 4]);
    Ok(())
}
