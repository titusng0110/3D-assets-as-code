//! Component construction in metres. Rings are returned in caller order.
#![allow(clippy::too_many_arguments)]
use crate::transforms::{align_axis, local_frame};
use blender::{
    Result,
    bmesh::{ops, types::BMesh},
};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::collections::HashSet;
use std::f32::consts::TAU;

pub type Ring = Vec<usize>;

fn positive(x: f32) -> Result<()> {
    if x.is_finite() && x > 0. {
        Ok(())
    } else {
        Err("expected finite positive dimensions".into())
    }
}
fn check_angles(n: usize, phase: f32) -> Result<()> {
    if n < 3 || !phase.is_finite() {
        return Err("expected 3 or more sides and finite angle".into());
    }
    Ok(())
}
fn angles(n: usize, phase: f32) -> Result<Vec<f32>> {
    check_angles(n, phase)?;
    Ok((0..n)
        .map(|i| phase.rem_euclid(TAU) + TAU * i as f32 / n as f32)
        .collect())
}
fn normal(p: &[Vec3]) -> Vec3 {
    p[1..]
        .windows(2)
        .map(|w| (w[0] - p[0]).cross(w[1] - p[0]))
        .sum()
}
fn pairs(n: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..n).map(move |i| (i, (i + 1) % n))
}
fn validate_ring(p: &[Vec3]) -> Result<()> {
    if p.len() < 3
        || p.iter()
            .enumerate()
            .any(|(i, v)| !v.is_finite() || p[..i].contains(v))
        || normal(p) == Vec3::ZERO
    {
        return Err("need distinct finite points enclosing nonzero area".into());
    }
    Ok(())
}
fn validate_sections(a: &[Vec3], b: &[Vec3]) -> Result<()> {
    for (i, j) in pairs(a.len()) {
        validate_ring(&[a[i], a[j], b[j], b[i]])?;
    }
    Ok(())
}
fn commit(m: &mut BMesh, sections: &[Vec<Vec3>]) -> Result<Vec<Ring>> {
    for s in sections {
        if s.len() > 1 {
            validate_ring(s)?;
        } else if !s[0].is_finite() {
            return Err("invalid pole".into());
        }
    }
    for w in sections.windows(2) {
        if w[0].len() > 1 && w[1].len() > 1 {
            validate_sections(&w[0], &w[1])?;
        }
    }
    Ok(sections
        .iter()
        .map(|s| s.iter().map(|&p| m.verts.new(p)).collect())
        .collect())
}
pub fn add_ring(m: &mut BMesh, angles: &[f32], radii: &[f32], z: f32) -> Result<Ring> {
    if angles.len() != radii.len() || angles.len() < 3 {
        return Err("need at least three matching angles and radii".into());
    }
    let mut ordered: Vec<_> = angles.iter().map(|a| a.rem_euclid(TAU)).collect();
    ordered.sort_by(f32::total_cmp);
    if ordered.windows(2).any(|w| w[0] == w[1]) || ordered[0] + TAU == ordered[ordered.len() - 1] {
        return Err("angles must be distinct".into());
    }
    let mut p = Vec::new();
    for (&a, &r) in angles.iter().zip(radii) {
        positive(r)?;
        p.push(Vec3::new(r * a.cos(), r * a.sin(), z));
    }
    validate_ring(&p)?;
    Ok(p.into_iter().map(|v| m.verts.new(v)).collect())
}
fn check_sections<'a>(
    m: &BMesh,
    rings: impl Iterator<Item = &'a [usize]>,
    caps: bool,
) -> Result<()> {
    let mut used = HashSet::new();
    let mut prev: Option<&[usize]> = None;
    for ring in rings {
        if ring.len() < 3
            || ring
                .iter()
                .any(|&v| !m.verts.contains(v) || !used.insert(v))
        {
            return Err("expected disjoint rings of live vertices".into());
        }
        if let Some(a) = prev {
            if a.len() != ring.len() {
                return Err("unequal ring lengths".into());
            }
            for (i, j) in pairs(a.len()) {
                let q = [a[i], a[j], ring[j], ring[i]];
                if m.faces.get(&q).is_some() || normal(&q.map(|v| m.verts[v].co)) == Vec3::ZERO {
                    return Err("duplicate or degenerate wall".into());
                }
            }
        }
        if caps && prev.is_none() {
            check_cap(m, ring)?
        }
        prev = Some(ring);
    }
    if caps {
        check_cap(m, prev.unwrap())?
    }
    Ok(())
}
fn check_cap(m: &BMesh, ring: &[usize]) -> Result<()> {
    if m.faces.get(ring).is_some()
        || normal(&ring.iter().map(|&v| m.verts[v].co).collect::<Vec<_>>()) == Vec3::ZERO
    {
        return Err("duplicate or degenerate cap".into());
    }
    Ok(())
}
fn face(m: &mut BMesh, verts: &[usize], material: usize, smooth: bool) -> Result<usize> {
    let id = m.faces_mut().new(verts)?;
    m.faces[id].material_index = material;
    m.faces[id].smooth = smooth;
    Ok(id)
}
fn walls(
    m: &mut BMesh,
    a: &[usize],
    b: &[usize],
    material: usize,
    smooth: bool,
) -> Result<Vec<usize>> {
    pairs(a.len())
        .map(|(i, j)| face(m, &[a[i], a[j], b[j], b[i]], material, smooth))
        .collect()
}
pub fn bridge_rings(m: &mut BMesh, first: &[usize], second: &[usize]) -> Result<Vec<usize>> {
    check_sections(m, [first, second].into_iter(), false)?;
    walls(m, first, second, 0, false)
}
pub fn close_loft(
    m: &mut BMesh,
    rings: &[Ring],
    material: usize,
    start_material: Option<usize>,
    end_material: Option<usize>,
    smooth: bool,
) -> Result<(usize, Vec<Vec<usize>>, usize)> {
    if rings.len() < 2 {
        return Err("need at least two rings".into());
    }
    check_sections(m, rings.iter().map(Vec::as_slice), true)?;
    let start = face(
        m,
        &rings[0].iter().rev().copied().collect::<Ring>(),
        start_material.unwrap_or(material),
        false,
    )?;
    let end = face(
        m,
        rings.last().unwrap(),
        end_material.unwrap_or(material),
        false,
    )?;
    let rows = rings
        .windows(2)
        .map(|w| walls(m, &w[0], &w[1], material, smooth))
        .collect::<Result<_>>()?;
    Ok((start, rows, end))
}
pub fn add_tube(
    m: &mut BMesh,
    centers: &[Vec3],
    radii: &[f32],
    sides: usize,
    material: usize,
    start_material: Option<usize>,
    end_material: Option<usize>,
    phase: f32,
    smooth: bool,
) -> Result<Vec<Ring>> {
    let a = angles(sides, phase)?;
    if centers.len() < 2 || centers.len() != radii.len() {
        return Err("expected matching radii and at least two centers".into());
    }
    let dirs: Vec<_> = centers
        .windows(2)
        .map(|w| (w[1] - w[0]).try_normalize().ok_or("invalid path segment"))
        .collect::<std::result::Result<_, _>>()?;
    if dirs.windows(2).any(|w| w[0].dot(w[1]) <= -1.0 + 1e-6) {
        return Err("path reverses at station".into());
    }
    let mut prev = dirs[0];
    let mut x = align_axis(prev, Vec3::Z)?.x_axis;
    let mut sections = Vec::new();
    for (i, (&p, &r)) in centers.iter().zip(radii).enumerate() {
        positive(r)?;
        let z = if i == 0 {
            dirs[0]
        } else if i == dirs.len() {
            dirs[i - 1]
        } else {
            (dirs[i - 1] + dirs[i]).normalize()
        };
        if prev.dot(z) <= -1.0 + 1e-6 {
            return Err("opposite sweep tangents".into());
        }
        x = Quat::from_rotation_arc(prev, z) * x;
        x = (x - z * x.dot(z)).normalize();
        let y = z.cross(x);
        sections.push(
            a.iter()
                .map(|t| p + r * (x * t.cos() + y * t.sin()))
                .collect(),
        );
        prev = z;
    }
    let rings = commit(m, &sections)?;
    close_loft(m, &rings, material, start_material, end_material, smooth)?;
    Ok(rings)
}
pub fn add_cylinder(
    m: &mut BMesh,
    start: Vec3,
    end: Vec3,
    radius: f32,
    material: usize,
    end_radius: Option<f32>,
    sides: usize,
    start_material: Option<usize>,
    end_material: Option<usize>,
    phase: f32,
    smooth: bool,
) -> Result<Vec<Ring>> {
    add_tube(
        m,
        &[start, end],
        &[radius, end_radius.unwrap_or(radius)],
        sides,
        material,
        start_material,
        end_material,
        phase,
        smooth,
    )
}
pub fn add_box(
    m: &mut BMesh,
    center: Vec3,
    size: Vec3,
    material: usize,
    rotation: Mat3,
    smooth: bool,
) -> Result<Ring> {
    for d in size.to_array() {
        positive(d)?
    }
    if !rotation.is_finite()
        || (rotation.determinant() - 1.).abs() > 1e-5
        || !(rotation.transpose() * rotation).abs_diff_eq(Mat3::IDENTITY, 1e-5)
    {
        return Err("need a right handed orthonormal rotation".into());
    }
    let [x, y, z] = (size * 0.5).to_array();
    let sections = [-z, z].map(|h| {
        [(-x, -y), (x, -y), (x, y), (-x, y)]
            .into_iter()
            .map(|(a, b)| center + rotation * Vec3::new(a, b, h))
            .collect()
    });
    let rings = commit(m, &sections)?;
    let (a, _, b) = close_loft(m, &rings, material, None, None, smooth)?;
    m.faces[a].smooth = smooth;
    m.faces[b].smooth = smooth;
    Ok(rings.into_iter().flatten().collect())
}
pub fn add_beam(
    m: &mut BMesh,
    start: Vec3,
    end: Vec3,
    width: f32,
    depth: f32,
    material: usize,
    up_hint: Vec3,
    roll: f32,
    smooth: bool,
) -> Result<(Ring, Ring)> {
    let d = end - start;
    let rotation = align_axis(d, up_hint)? * Mat3::from_rotation_z(roll);
    let mut corners = add_box(
        m,
        start.lerp(end, 0.5),
        Vec3::new(width, depth, d.length()),
        material,
        rotation,
        smooth,
    )?;
    let top = corners.split_off(4);
    Ok((corners, top))
}
pub fn add_ellipsoid(
    m: &mut BMesh,
    center: Vec3,
    radii: Vec3,
    material: usize,
    axis: Vec3,
    up_hint: Vec3,
    subdivisions: usize,
    smooth: bool,
) -> Result<Ring> {
    for r in radii.to_array() {
        positive(r)?
    }
    if subdivisions == 0 {
        return Err("subdivisions must be positive".into());
    }
    let matrix = local_frame(center, axis, up_hint)? * Mat4::from_scale(radii);
    let verts = ops::create_icosphere(
        m,
        ops::CreateIcosphereArgs {
            subdivisions,
            radius: 1.,
            matrix,
            calc_uvs: false,
        },
    )?
    .verts;
    for &v in &verts {
        for &f in &m.verts[v].link_faces {
            m.faces[f].material_index = material;
            m.faces[f].smooth = smooth;
        }
    }
    Ok(verts)
}
fn validate_outline(p: &[Vec3], d: Vec3) -> Result<Vec3> {
    validate_ring(p)?;
    let n = normal(p).normalize();
    let scale = p.iter().map(|v| v.distance(p[0])).fold(0., f32::max);
    if n.dot(d).abs() <= 1e-6 || p.iter().any(|&v| (v - p[0]).dot(n).abs() > scale * 0.15) {
        return Err("outline must be nearly planar and transverse to offset".into());
    }
    let basis = align_axis(d, Vec3::Z)?.transpose();
    let q: Vec<_> = p.iter().map(|&v| (basis * (v - p[0])).truncate()).collect();
    let eps = scale * scale * 1e-8;
    let touch = |a: Vec2, b: Vec2, c: Vec2| {
        (b - a).perp_dot(c - a).abs() <= eps && (c - a).dot(c - b) <= eps
    };
    let crosses = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| {
        let u = (b - a).perp_dot(c - a);
        let v = (b - a).perp_dot(d - a);
        u.min(v) < -eps && u.max(v) > eps
    };
    for (i, j) in pairs(q.len()) {
        let (a, b) = (q[i], q[j]);
        if a.distance(b) <= scale * 1e-8 {
            return Err("edge parallel to extrusion".into());
        }
        for (k, l) in pairs(q.len()).skip(i + 2) {
            if l == i {
                continue;
            }
            let (c, d) = (q[k], q[l]);
            if (crosses(a, b, c, d) && crosses(c, d, a, b))
                || touch(a, b, c)
                || touch(a, b, d)
                || touch(c, d, a)
                || touch(c, d, b)
            {
                return Err("outline intersects itself".into());
            }
        }
    }
    Ok(n)
}
pub fn add_panel(
    m: &mut BMesh,
    outline: &[Vec3],
    offset: Vec3,
    material: usize,
    back_material: Option<usize>,
    side_material: Option<usize>,
) -> Result<(Ring, Ring)> {
    let d = offset.try_normalize().ok_or("offset must be nonzero")?;
    let flip = validate_outline(outline, d)?.dot(d) < 0.;
    let mut rings = commit(
        m,
        &[
            outline.to_vec(),
            outline.iter().map(|v| *v + offset).collect(),
        ],
    )?;
    if flip {
        for r in &mut rings {
            r.reverse()
        }
    }
    close_loft(
        m,
        &rings,
        side_material.unwrap_or(material),
        Some(material),
        back_material.or(Some(material)),
        false,
    )?;
    if flip {
        for r in &mut rings {
            r.reverse()
        }
    }
    let rear = rings.pop().unwrap();
    Ok((rings.pop().unwrap(), rear))
}
pub fn add_loft(
    m: &mut BMesh,
    stations: &[[f32; 5]],
    sides: usize,
    material: usize,
    start_material: Option<usize>,
    end_material: Option<usize>,
    phase: f32,
    smooth: bool,
) -> Result<Vec<Ring>> {
    let a = angles(sides, phase)?;
    if stations.len() < 2 {
        return Err("need two loft stations".into());
    }
    let dz = stations.last().unwrap()[0] - stations[0][0];
    if dz == 0. || stations.windows(2).any(|w| (w[1][0] - w[0][0]) * dz < 0.) {
        return Err("loft heights must be monotonic with distinct endpoints".into());
    }
    let mut sections = Vec::new();
    for &[z, x, y, rx, ry] in stations {
        positive(rx)?;
        positive(ry)?;
        sections.push(
            a.iter()
                .map(|t| Vec3::new(x + rx * t.cos(), y + ry * t.sin(), z))
                .collect(),
        );
    }
    let mut rings = commit(m, &sections)?;
    if dz < 0. {
        for r in &mut rings {
            r.reverse()
        }
    }
    close_loft(m, &rings, material, start_material, end_material, smooth)?;
    if dz < 0. {
        for r in &mut rings {
            r.reverse()
        }
    }
    Ok(rings)
}
pub fn add_lathe(
    m: &mut BMesh,
    profile: &[(f32, f32)],
    material: usize,
    origin: Vec3,
    axis: Vec3,
    sides: usize,
    phase: f32,
    caps: bool,
    smooth: bool,
) -> Result<Vec<Ring>> {
    let mut a = angles(sides, phase)?;
    let frame = local_frame(origin, axis, Vec3::Z)?;
    if profile.len() < 2 {
        return Err("need two lathe stations".into());
    }
    for (i, &(h, r)) in profile.iter().enumerate() {
        if !h.is_finite() || !r.is_finite() || r < 0. || (r == 0. && i > 0 && i + 1 < profile.len())
        {
            return Err("invalid lathe station".into());
        }
    }
    let mut volume = 0.;
    for w in profile.windows(2) {
        let ((z, r), (y, s)) = (w[0], w[1]);
        if w[0] == w[1] || (r == 0. && s == 0.) {
            return Err("degenerate lathe station pair".into());
        }
        volume += (y - z) * (r * r + r * s + s * s);
    }
    if caps && volume == 0. {
        return Err("capped lathe requires nonzero volume".into());
    }
    if volume < 0. || (volume == 0. && profile.last().unwrap().1 >= profile[0].1) {
        let p = a[0];
        for t in &mut a {
            *t = p - (*t - p)
        }
    }
    let sections: Vec<_> = profile
        .iter()
        .map(|&(h, r)| {
            a.iter()
                .take(if r == 0. { 1 } else { sides })
                .map(|t| frame.transform_point3(Vec3::new(r * t.cos(), r * t.sin(), h)))
                .collect()
        })
        .collect();
    let rings = commit(m, &sections)?;
    for w in rings.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if a.len() == 1 || b.len() == 1 {
            for (i, j) in pairs(sides) {
                let v = if a.len() == 1 {
                    [a[0], b[j], b[i]]
                } else {
                    [a[i], a[j], b[0]]
                };
                face(m, &v, material, smooth)?;
            }
        } else {
            walls(m, a, b, material, smooth)?;
        }
    }
    if caps {
        if rings[0].len() > 1 {
            face(
                m,
                &rings[0].iter().rev().copied().collect::<Ring>(),
                material,
                false,
            )?;
        }
        let end = rings.last().unwrap();
        if end.len() > 1 {
            face(m, end, material, false)?;
        }
    }
    Ok(rings)
}
pub fn add_torus(
    m: &mut BMesh,
    center: Vec3,
    major_radius: f32,
    minor_radius: f32,
    material: usize,
    axis: Vec3,
    major_segments: usize,
    minor_segments: usize,
    phase: f32,
    smooth: bool,
) -> Result<Vec<Ring>> {
    positive(major_radius)?;
    positive(minor_radius)?;
    if major_radius <= minor_radius {
        return Err("major radius must exceed minor".into());
    }
    let frame = local_frame(center, axis, Vec3::Y)?;
    let minor = angles(minor_segments, 0.)?;
    let sections: Vec<Vec<Vec3>> = angles(major_segments, phase)?
        .into_iter()
        .map(|t| {
            minor
                .iter()
                .map(|u| {
                    let r = major_radius + minor_radius * u.cos();
                    frame.transform_point3(Vec3::new(
                        r * t.cos(),
                        r * t.sin(),
                        -minor_radius * u.sin(),
                    ))
                })
                .collect()
        })
        .collect();
    validate_sections(&sections[0], sections.last().unwrap())?;
    let rings = commit(m, &sections)?;
    for (i, j) in pairs(rings.len()) {
        walls(m, &rings[i], &rings[j], material, smooth)?;
    }
    Ok(rings)
}
pub fn polygon_direction(heading: f32, sides: usize) -> Result<(f32, f32)> {
    check_angles(sides, heading)?;
    let step = TAU / sides as f32;
    let i = heading.rem_euclid(TAU) / step;
    let a = i.floor() * step;
    let v = Vec2::from_angle(a).lerp(Vec2::from_angle(a + step), i.fract());
    Ok((v.x, v.y))
}
pub fn sample_profile<const N: usize>(stations: &[[f32; N]], at: f32) -> Result<Vec<f32>> {
    if N == 0 || !at.is_finite() {
        return Err("invalid profile coordinate".into());
    }
    for w in stations.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if a[0] >= b[0] {
            return Err("profile coordinates must increase".into());
        }
        if (a[0]..=b[0]).contains(&at) {
            let t = (at - a[0]) / (b[0] - a[0]);
            return Ok((1..N).map(|i| a[i] + (b[i] - a[i]) * t).collect());
        }
    }
    Err(format!("profile coordinate {at} outside stations"))
}
pub fn bevel_edges(
    m: &mut BMesh,
    edges: &[usize],
    width: f32,
    segments: usize,
) -> Result<Vec<usize>> {
    positive(width)?;
    if segments == 0
        || edges.is_empty()
        || edges.iter().copied().collect::<HashSet<_>>().len() != edges.len()
    {
        return Err("bevel needs distinct edges and positive segments".into());
    }
    m.normal_update();
    let result = ops::bevel(
        m,
        ops::BevelArgs {
            geom: edges.to_vec(),
            offset: width,
            segments,
            profile: 0.5,
            clamp_overlap: true,
            material: -1,
            affect: "EDGES",
            ..Default::default()
        },
    )?;
    m.normal_update();
    Ok(result.faces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transforms::{mirror_geometry, transform_vertices};
    use blender::bmesh;

    // Reference probes in bpy 5.3.1, build 6dba84d904e6, radius=1,
    // identity transform. These catch a different subdivision order even
    // when a triangulator happens to produce the same counts.
    #[test]
    fn icosphere_blender_samples() -> Result<()> {
        for (n, v, f, index, p, first, last) in [
            (
                1,
                12,
                20,
                1,
                [0.7236, -0.52572, -0.447215],
                [0, 1, 2],
                [10, 9, 11],
            ),
            (
                2,
                42,
                80,
                12,
                [-0.1624556, -0.4999953, -0.8506544],
                [0, 13, 12],
                [13, 1, 14],
            ),
            (
                3,
                162,
                320,
                102,
                [0.3618003, 0.26286295, 0.8944292],
                [0, 15, 14],
                [17, 1, 18],
            ),
        ] {
            let mut m = bmesh::new();
            let verts = add_ellipsoid(&mut m, Vec3::ZERO, Vec3::ONE, 3, Vec3::Z, Vec3::Y, n, true)?;
            assert_eq!(verts.len(), v);
            assert_eq!(m.faces.len(), f);
            assert_eq!(m.faces[0].verts, first);
            assert_eq!(m.faces[f - 1].verts, last);
            assert!(m.verts[index].co.abs_diff_eq(Vec3::from_array(p), 1e-6));
            assert!(
                m.faces
                    .iter()
                    .all(|face| face.material_index == 3 && face.smooth)
            );
            assert!(m.edges.iter().all(|e| e.link_faces.len() == 2));
        }
        Ok(())
    }
    #[test]
    fn bevel_blender_rim_and_isolated() -> Result<()> {
        for (n_edges, segments, v, f) in
            [(1, 1, 10, 7), (4, 1, 12, 10), (1, 2, 12, 8), (4, 2, 16, 14)]
        {
            let mut m = bmesh::new();
            let corners = add_box(
                &mut m,
                Vec3::ZERO,
                Vec3::splat(2.),
                3,
                Mat3::IDENTITY,
                false,
            )?;
            let edges: Vec<_> = pairs(4)
                .take(n_edges)
                .map(|(i, j)| m.edges.get([corners[4 + i], corners[4 + j]]).unwrap())
                .collect();
            let bands = bevel_edges(&mut m, &edges, 0.2, segments)?;
            assert_eq!(bands.len(), n_edges * segments);
            assert_eq!(m.verts.len(), v);
            assert_eq!(m.faces.len(), f);
            assert!(m.edges.iter().all(|e| e.link_faces.len() == 2));
            assert!(
                m.verts
                    .iter()
                    .any(|v| v.co.abs_diff_eq(Vec3::new(-1., -1., 0.8), 1e-6))
            );
            if segments == 2 {
                assert!(m.verts.iter().any(|v| v.co.abs_diff_eq(
                    Vec3::new(
                        if n_edges == 1 { -1. } else { -0.941_421_4 },
                        -0.941_421_4,
                        0.941_421_4
                    ),
                    1e-6
                )));
            }
            assert!(bands.iter().all(|&f| m.faces[f].material_index == 3));
        }
        Ok(())
    }
    #[test]
    fn helpers_use_right_handed_frames_and_distinct_rings() -> Result<()> {
        let mut m = bmesh::new();
        let rings = add_tube(
            &mut m,
            &[Vec3::ZERO, Vec3::Z, Vec3::Z + Vec3::Y],
            &[0.1, 0.12, 0.14],
            8,
            2,
            Some(1),
            None,
            0.,
            true,
        )?;
        assert_eq!(m.faces.len(), 18);
        assert_eq!(m.faces[0].material_index, 1);
        assert!(!m.faces[1].smooth && m.faces[2].smooth);
        assert_eq!(m.faces[2].verts, [0, 1, 9, 8]);
        assert_eq!(m.verts[rings[0][0]].co, Vec3::NEG_Y * 0.1);
        let ids: Vec<_> = m.faces.iter().map(|f| f.id).collect();
        let (v, _, f) = mirror_geometry(&mut m, &[], &[], &ids, 'X', 1., true)?;
        assert_eq!(v.len(), 24);
        assert_eq!(f.len(), 18);
        let unique = transform_vertices(&mut m, &[v[0], v[0]], Mat4::from_translation(Vec3::X))?;
        assert_eq!(unique.len(), 1);
        assert!(m.verts[v[0]].co.x > 2.8);
        Ok(())
    }
    #[test]
    fn profile_sampling_and_invalid_inputs() -> Result<()> {
        assert_eq!(
            sample_profile(&[[0., 1., 2.], [2., 3., 6.]], 0.5)?,
            vec![1.5, 3.]
        );
        let mut m = bmesh::new();
        assert!(add_ring(&mut m, &[0., 1., TAU], &[1.; 3], 0.).is_err());
        assert!(
            add_panel(
                &mut m,
                &[Vec3::ZERO, Vec3::X, Vec3::Y],
                Vec3::X,
                0,
                None,
                None
            )
            .is_err()
        );
        assert!(
            add_loft(
                &mut m,
                &[[0., 0., 0., 1., 1.]; 2],
                6,
                0,
                None,
                None,
                0.,
                false
            )
            .is_err()
        );
        assert!(add_torus(&mut m, Vec3::ZERO, 1., 1., 0, Vec3::Z, 8, 8, 0., false).is_err());
        assert_eq!(m.verts.len(), 0);
        Ok(())
    }
}

#[test]
fn all_box_edges_match_blender_corner_grid() -> Result<()> {
    for (n, v, e, f, patches) in [(1, 24, 48, 26, 20), (2, 56, 108, 54, 48)] {
        let mut m = blender::bmesh::new();
        add_box(
            &mut m,
            Vec3::ZERO,
            Vec3::splat(2.),
            1,
            Mat3::IDENTITY,
            false,
        )?;
        let all = m.edges.iter().map(|e| e.id).collect::<Vec<_>>();
        let faces = bevel_edges(&mut m, &all, 0.2, n)?;
        assert_eq!(faces.len(), patches);
        assert_eq!((m.verts.len(), m.edges.len(), m.faces.len()), (v, e, f));
        assert!(m.edges.iter().all(|e| e.is_contiguous(&m)));
        assert!(
            m.faces
                .iter()
                .all(|f| f.normal.dot(f.calc_center_median(&m)) > 0.)
        );
        if n == 2 {
            assert!(
                m.verts
                    .iter()
                    .any(|v| v.co.abs_diff_eq(Vec3::splat(-0.91547), 1e-5))
            );
        }
    }
    Ok(())
}
