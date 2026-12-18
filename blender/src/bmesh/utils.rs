// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The convex and planar subdivision routines follow Blender 6dba84d904e6,
//! bmo_connect_concave.cc, bmo_connect_nonplanar.cc and bmo_connect_pair.cc.
//! Local topology operations. Corner data belongs to each incident face separately.
use super::{ops::Geometry, types::BMesh};
use crate::Result;
use glam::{Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet};

struct FaceData {
    material_index: usize,
    smooth: bool,
    normal: Vec3,
    uv: BTreeMap<usize, Vec<Vec2>>,
}
impl FaceData {
    fn from_mesh(m: &BMesh, face: usize) -> Self {
        let f = &m.faces[face];
        let mut data = Self {
            material_index: f.material_index,
            smooth: f.smooth,
            normal: f.normal,
            uv: BTreeMap::new(),
        };
        for &id in &f.loops {
            data.read(m, id);
        }
        data
    }
    fn read(&mut self, m: &BMesh, id: usize) {
        let l = &m.loops[id];
        self.uv.insert(
            l.vert,
            (0..m.loops.layers.uv.len()).map(|i| l[i].uv).collect(),
        );
    }
    fn assign(&self, m: &mut BMesh, id: usize) {
        let f = &mut m.faces[id];
        f.material_index = self.material_index;
        f.smooth = self.smooth;
        f.normal = self.normal;
        for &l in &f.loops {
            let corner = &mut m.loops[l];
            for (i, &value) in self.uv[&corner.vert].iter().enumerate() {
                corner[i].uv = value;
            }
        }
    }
}

pub fn edge_split(m: &mut BMesh, edge: usize, vert: usize, fac: f32) -> Result<(usize, usize)> {
    if !m.edges.contains(edge) || !fac.is_finite() {
        return Err("Invalid edge or factor".into());
    }
    let e = m.edges[edge].clone();
    let end = e.other_vert(vert).ok_or("Vertex not on edge")?;
    let fac = fac.clamp(0., 1.);
    let point = m.verts[vert].co.lerp(m.verts[end].co, fac);
    let split = m.verts.new(point);
    m.verts[split].normal = m.verts[vert]
        .normal
        .lerp(m.verts[end].normal, fac)
        .normalize_or_zero();
    m.replace_edge(edge, e.verts.map(|v| if v == vert { split } else { v }))?;
    let created = m.edges_mut().new([vert, split])?;
    m.edges[created].seam = e.seam;
    m.edges[created].smooth = e.smooth;
    for face in e.link_faces {
        let mut data = FaceData::from_mesh(m, face);
        let midpoint = data.uv[&vert]
            .iter()
            .zip(&data.uv[&end])
            .map(|(&a, &b)| a.lerp(b, fac))
            .collect();
        data.uv.insert(split, midpoint);
        let mut vs = m.faces[face].verts.clone();
        let pos = m.faces[face]
            .edges
            .iter()
            .position(|&id| id == edge)
            .ok_or("Invalid edge adjacency")?;
        vs.insert(pos + 1, split);
        m.replace_face(face, &vs)?;
        data.assign(m, face);
    }
    Ok((created, split))
}

pub struct FaceSplitArgs {
    pub coords: Vec<Vec3>,
    pub use_exist: bool,
    pub source: Option<usize>,
}
impl Default for FaceSplitArgs {
    fn default() -> Self {
        Self {
            coords: vec![],
            use_exist: true,
            source: None,
        }
    }
}

// Walk the half of the polygon from a to b. Preserve its first old loop if
// possible, then Blender's preferred adjacent loop, then the new split loop.
fn half(vs: &[usize], a: usize, b: usize) -> Vec<usize> {
    let n = vs.len();
    let mut out: Vec<_> = vs
        .iter()
        .copied()
        .cycle()
        .skip(a)
        .take((b + n - a) % n + 1)
        .collect();
    if a > b && b == 0 {
        out.rotate_left(n - a - 1);
    } else if a > b {
        out.rotate_left(n - a);
    } else if a > 1 {
        out.rotate_right(1);
    }
    out
}

pub fn face_split(
    m: &mut BMesh,
    face: usize,
    vert_a: usize,
    vert_b: usize,
    args: FaceSplitArgs,
) -> Result<(usize, usize)> {
    if !m.faces.contains(face) || args.source.is_some_and(|id| !m.edges.contains(id)) {
        return Err("Invalid face or source edge".into());
    }
    let vs = &m.faces[face].verts;
    let index = |v| {
        vs.iter()
            .position(|&id| id == v)
            .ok_or("Vertex not in face")
    };
    let (a, b) = (index(vert_a)?, index(vert_b)?);
    let n = vs.len();
    if a == b || a.abs_diff(b) == 1 || a.abs_diff(b) == n - 1 {
        return Err("Expected distinct non-adjacent face vertices".into());
    }
    if args.coords.iter().any(|p| !p.is_finite()) {
        return Err("Invalid intermediate point".into());
    }
    let first = half(vs, a, b);
    let second = half(vs, b, a);
    if m.faces.get(&first).is_some() || m.faces.get(&second).is_some() {
        return Err("Split would duplicate a face".into());
    }
    let mut data = FaceData::from_mesh(m, face);
    let mut path = Vec::new();
    if !args.coords.is_empty() {
        let normal = m.faces[face].calc_normal(m);
        m.faces[face].normal = normal;
        let origin = m.verts[m.faces[face].verts[0]].co;
        for p in &args.coords {
            let projected = *p - normal * normal.dot(*p - origin);
            path.push((*p, super::extrude::interpolate(m, face, projected)));
        }
    }
    let pair = [vert_a, vert_b];
    match m.edges.get(pair) {
        Some(_) if !args.use_exist || !path.is_empty() => {
            return Err("Parallel edges are unsupported".into());
        }
        Some(_) => {}
        None => {
            let edge = m.edges_mut().new(pair)?;
            if let Some(source) = args.source {
                m.edges[edge].seam = m.edges[source].seam;
                m.edges[edge].smooth = m.edges[source].smooth;
            }
        }
    }
    m.replace_face(face, &first)?;
    let other = m.faces_mut().new(&second)?;
    let mut split = m.edges.get(pair).unwrap();
    for (p, uv) in path {
        let (e, v) = edge_split(m, split, vert_b, 0.5)?;
        split = e;
        m.verts[v].co = p;
        data.uv.insert(v, uv);
    }
    data.assign(m, face);
    data.assign(m, other);
    let corner = m.faces[other]
        .loops
        .iter()
        .copied()
        .find(|&id| m.loops[id].vert == vert_a)
        .ok_or("Missing new corner")?;
    Ok((other, corner))
}

pub fn face_flip(m: &mut BMesh, face: usize) -> Result<()> {
    if !m.faces.contains(face) {
        return Err("Invalid face".into());
    }
    m.normal_flip(face);
    Ok(())
}

pub fn face_join(m: &mut BMesh, faces: &[usize], remove: bool) -> Result<Option<usize>> {
    let selection: BTreeSet<_> = faces.iter().copied().collect();
    if faces.len() < 2
        || selection.len() != faces.len()
        || faces.iter().any(|&id| !m.faces.contains(id))
    {
        return Err("Select at least two distinct live faces".into());
    }
    let mut data = FaceData::from_mesh(m, faces[0]);
    let mut next = BTreeMap::new();
    let mut interior = BTreeSet::new();
    let mut first = None;
    for &id in faces {
        for &corner in &m.faces[id].loops {
            let l = &m.loops[corner];
            let edge = &m.edges[l.edge];
            match edge
                .link_faces
                .iter()
                .filter(|f| selection.contains(f))
                .count()
            {
                1 => {
                    first.get_or_insert(l.vert);
                    if next
                        .insert(l.vert, m.loops[l.link_loop_next].vert)
                        .is_some()
                    {
                        return Ok(None);
                    }
                    data.read(m, corner);
                }
                2 if edge.link_faces.len() == 2 => {
                    interior.insert(l.edge);
                }
                _ => return Ok(None),
            }
        }
    }
    let Some(start) = first else { return Ok(None) };
    let mut verts = vec![start];
    let mut v = start;
    while let Some(to) = next.remove(&v) {
        if to == start {
            break;
        }
        verts.push(to);
        v = to;
    }
    if !next.is_empty() || verts.len() < 3 || m.faces.get(&verts).is_some() {
        return Ok(None);
    }
    for &id in faces {
        m.faces_mut().remove(id)?;
    }
    if remove {
        let mut candidates = BTreeSet::new();
        for e in interior {
            candidates.extend(m.edges[e].verts);
            m.edges_mut().remove(e)?;
        }
        for v in candidates {
            if m.verts[v].link_edges.is_empty() {
                m.verts_mut().remove(v)?;
            }
        }
    }
    let joined = m.faces_mut().new(&verts)?;
    data.assign(m, joined);
    Ok(Some(joined))
}

pub fn edge_rotate(m: &mut BMesh, edge: usize, ccw: bool) -> Result<Option<usize>> {
    if !m.edges.contains(edge) {
        return Err("Invalid edge".into());
    }
    let [l, r] = m.edges[edge].link_loops[..] else {
        return Ok(None);
    };
    let corners = if ccw { [l, r] } else { [r, l] };
    let faces = corners.map(|id| m.loops[id].face);
    let endpoints = corners
        .map(|id| {
            if ccw {
                m.loops[m.loops[id].link_loop_next].link_loop_next
            } else {
                m.loops[id].link_loop_prev
            }
        })
        .map(|l| m.loops[l].vert);
    if endpoints[0] == endpoints[1] || m.edges.get(endpoints).is_some() {
        return Ok(None);
    }
    let (seam, smooth) = (m.edges[edge].seam, m.edges[edge].smooth);
    let Some(joined) = face_join(m, &faces, true)? else {
        return Ok(None);
    };
    let new_edge = m.edges_mut().new(endpoints)?;
    m.edges[new_edge].seam = seam;
    m.edges[new_edge].smooth = smooth;
    face_split(m, joined, endpoints[1], endpoints[0], Default::default())?;
    Ok(Some(new_edge))
}

#[derive(Default)]
pub struct BisectEdgesArgs {
    pub edges: Vec<usize>,
    pub cuts: usize,
    pub edge_percents: BTreeMap<usize, f32>,
}
#[derive(Default)]
pub struct BisectEdgesResult {
    pub geom_split: Geometry,
}

pub fn bisect_edges(m: &mut BMesh, args: BisectEdgesArgs) -> Result<BisectEdgesResult> {
    if args.edges.iter().any(|&id| !m.edges.contains(id))
        || args.edge_percents.values().any(|v| !v.is_finite())
    {
        return Err("Invalid bisect edge selection or percentage".into());
    }
    let mut geom_split = Geometry::default();
    if args.cuts == 0 {
        return Ok(BisectEdgesResult { geom_split });
    }
    for edge in args.edges.into_iter().collect::<BTreeSet<_>>() {
        let mut start = m.edges[edge].verts[0];
        geom_split.edges.push(edge);
        for remaining in (1..=args.cuts).rev() {
            let fraction = if args.cuts == 1 {
                *args.edge_percents.get(&edge).unwrap_or(&0.5)
            } else {
                1. / (remaining as f32 + 1.)
            };
            let (e, v) = edge_split(m, edge, start, fraction)?;
            geom_split.edges.push(e);
            geom_split.verts.push(v);
            start = v;
        }
    }
    geom_split.edges.sort_unstable();
    m.normal_update();
    Ok(BisectEdgesResult { geom_split })
}

#[derive(Default)]
pub struct BisectPlaneArgs {
    pub geom: Geometry,
    pub dist: f32,
    pub plane_co: Vec3,
    pub plane_no: Vec3,
    pub use_snap_center: bool,
    pub clear_outer: bool,
    pub clear_inner: bool,
}
#[derive(Default)]
pub struct BisectPlaneResult {
    pub geom_cut: Geometry,
    pub geom: Geometry,
}

/// Bisect only selected edges and faces. Deletion flags apply to the original
/// vertex selection. New boundaries deliberately remain open.
pub fn bisect_plane(m: &mut BMesh, args: BisectPlaneArgs) -> Result<BisectPlaneResult> {
    let mut geom = args.geom;
    if !args.plane_no.is_finite()
        || !args.plane_co.is_finite()
        || !args.dist.is_finite()
        || args.dist < 0.
    {
        return Err("Invalid bisect plane".into());
    }
    if geom.verts.iter().any(|&v| !m.verts.contains(v))
        || geom.edges.iter().any(|&e| !m.edges.contains(e))
        || geom.faces.iter().any(|&f| !m.faces.contains(f))
    {
        return Err("Invalid bisect geometry".into());
    }
    if args.plane_no == Vec3::ZERO {
        return Ok(Default::default());
    }
    for indices in [&mut geom.verts, &mut geom.edges, &mut geom.faces] {
        indices.sort_unstable();
        indices.dedup();
    }
    let mut vertices: BTreeSet<usize> = geom.verts.iter().copied().collect();
    for &e in &geom.edges {
        vertices.extend(m.edges[e].verts);
    }
    let dot = |p: Vec3| (p - args.plane_co).dot(args.plane_no);
    // Blender compares the unnormalized signed dot product against dist.
    // A point exactly on a zero-tolerance plane falls on its negative side.
    let mut center = BTreeSet::new();
    let mut cut_edges = BTreeSet::new();
    for v in vertices {
        let d = dot(m.verts[v].co);
        if d.abs() < args.dist {
            center.insert(v);
            if args.use_snap_center {
                m.verts[v].co -= args.plane_no * (d / args.plane_no.length_squared());
            }
        }
    }
    let original_verts = geom.verts.len();
    for i in 0..geom.edges.len() {
        let edge = geom.edges[i];
        let [a, b] = m.edges[edge].verts;
        match (center.contains(&a), center.contains(&b)) {
            (true, true) => {
                cut_edges.insert(edge);
            }
            (false, false) => {
                let da = dot(m.verts[a].co);
                let db = dot(m.verts[b].co);
                if (da <= 0.) != (db <= 0.) {
                    let (half, new) = edge_split(m, edge, a, da / (da - db))?;
                    center.insert(new);
                    geom.verts.push(new);
                    geom.edges.push(half);
                }
            }
            _ => {}
        }
    }
    for i in 0..geom.faces.len() {
        let face = geom.faces[i];
        let vs = &m.faces[face].verts;
        let mut cuts: Vec<_> = vs.iter().copied().filter(|v| center.contains(v)).collect();
        if cuts.len() < 2 || cuts.len() == vs.len() {
            continue;
        }
        if cuts.len() > 2 {
            // Multiple disjoint spans on a concave polygon are paired along
            // the intersection line, independent of contour traversal order.
            let axis = m.faces[face].calc_normal(m).cross(args.plane_no);
            if axis.length_squared() == 0. {
                continue;
            }
            cuts.retain(|&v| {
                let j = vs.iter().position(|&x| x == v).unwrap();
                let prev = vs[(j + vs.len() - 1) % vs.len()];
                let next = vs[(j + 1) % vs.len()];
                !center.contains(&prev)
                    && !center.contains(&next)
                    && (dot(m.verts[prev].co) <= 0.) != (dot(m.verts[next].co) <= 0.)
            });
            cuts.sort_by(|&a, &b| axis.dot(m.verts[a].co).total_cmp(&axis.dot(m.verts[b].co)));
        }
        let mut pieces = vec![face];
        for pair in cuts.as_chunks::<2>().0 {
            let (a, b) = (pair[0], pair[1]);
            let Some(&part) = pieces
                .iter()
                .find(|&&f| m.faces[f].verts.contains(&a) && m.faces[f].verts.contains(&b))
            else {
                continue;
            };
            if let Some(e) = m.edges.get([a, b])
                && m.faces[part].edges.contains(&e)
            {
                continue;
            }
            let (other, l) = face_split(m, part, a, b, Default::default())?;
            let e = m.loops[l].edge;
            pieces.push(other);
            geom.faces.push(other);
            cut_edges.insert(e);
            geom.edges.push(e);
        }
    }
    if args.clear_outer || args.clear_inner {
        for &v in &geom.verts[..original_verts] {
            let d = dot(m.verts[v].co);
            if (args.clear_outer && d > args.dist) || (args.clear_inner && d < -args.dist) {
                m.verts_mut().remove(v)?;
            }
        }
    }
    geom.edges.sort_unstable();
    geom.edges.dedup();
    geom.verts.retain(|&v| m.verts.contains(v));
    geom.edges.retain(|&e| m.edges.contains(e));
    geom.faces.retain(|&f| m.faces.contains(f));
    let geom_cut = Geometry {
        verts: center
            .into_iter()
            .filter(|&v| m.verts.contains(v))
            .collect(),
        edges: cut_edges
            .into_iter()
            .filter(|&e| m.edges.contains(e))
            .collect(),
        faces: vec![],
    };
    m.normal_update();
    Ok(BisectPlaneResult { geom, geom_cut })
}

#[cfg(test)]
mod tests {
    use super::*;
    // Blender 5.3.1 (6dba84d904e6), counterclockwise two metre by one metre panel.
    fn panel() -> BMesh {
        let mut m = BMesh::default();
        for co in [[0., 0., 0.], [2., 0., 0.], [2., 1., 0.], [0., 1., 0.]] {
            m.verts.new(Vec3::from_array(co));
        }
        let f = m.faces_mut().new(&[0, 1, 2, 3]).unwrap();
        m.faces[f].material_index = 3;
        let uv = m.loops.layers.uv.verify();
        for &i in &m.faces[f].loops {
            let co = m.verts[m.loops[i].vert].co;
            m.loops[i][uv].uv = co.truncate();
        }
        m.normal_update();
        m
    }
    #[test]
    fn connect_pair_through_shared_edge() -> Result<()> {
        let mut m = two_panels()?;
        let out = connect_vert_pair(
            &mut m,
            ConnectVertPairArgs {
                verts: vec![1, 4],
                ..Default::default()
            },
        )?;
        assert_eq!(out.edges.len(), 2);
        assert_eq!(m.faces.len(), 4);
        assert_eq!(m.verts[6].co, Vec3::Y * 0.5);
        assert!(m.edges.get([1, 6]).is_some());
        assert!(m.edges.get([6, 4]).is_some());
        Ok(())
    }
    #[test]
    fn split_polyline_interpolates_uv_in_original_face() -> Result<()> {
        let mut m = panel();
        let (other, l) = face_split(
            &mut m,
            0,
            0,
            2,
            FaceSplitArgs {
                coords: vec![Vec3::new(0.55, 0.4, 0.5), Vec3::new(1.2, 0.75, 0.)],
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[0].verts, [0, 1, 2, 5, 4]);
        assert_eq!(m.faces[other].verts, [3, 0, 4, 5, 2]);
        assert_eq!(m.loops[l].vert, 0);
        for l in m.loops.iter() {
            assert!(l[0].uv.distance(m.verts[l.vert].co.truncate()) < 1e-6);
        }
        Ok(())
    }
    fn two_panels() -> Result<BMesh> {
        let mut m = panel();
        m.verts.new(Vec3::new(-2., 1., 0.));
        m.verts.new(Vec3::new(-2., 0., 0.));
        m.faces_mut().new(&[0, 3, 4, 5])?;
        m.normal_update();
        Ok(m)
    }
    #[test]
    fn split_detaches_region_and_maps_boundary() -> Result<()> {
        let mut m = two_panels()?;
        let seam = m.edges.get([0, 3]).unwrap();
        let result = split(
            &mut m,
            SplitArgs {
                geom: Geometry {
                    faces: vec![0],
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        assert!(!m.faces.contains(0));
        assert_eq!(m.verts.len(), 8);
        assert_eq!(result.geom.verts.len(), 4);
        assert_eq!(result.boundary_map.len(), 4);
        assert_ne!(result.boundary_map[&seam], seam);
        assert_eq!(m.faces.len(), 2);
        Ok(())
    }
    #[test]
    fn split_edges_keeps_faces_and_uvs() -> Result<()> {
        let mut m = two_panels()?;
        let seam = m.edges.get([0, 3]).unwrap();
        let out = split_edges(
            &mut m,
            SplitEdgesArgs {
                edges: vec![seam],
                ..Default::default()
            },
        )?;
        assert_eq!(out.edges.len(), 2);
        assert_eq!(m.edges.len(), 8);
        assert_eq!(m.verts.len(), 8);
        assert_eq!(m.faces[0].verts, [7, 1, 2, 6]);
        assert_eq!(m.faces[1].verts, [0, 3, 4, 5]);
        for &id in &m.faces[0].loops {
            let l = &m.loops[id];
            assert_eq!(l[0].uv, m.verts[l.vert].co.truncate());
        }
        Ok(())
    }
    #[test]
    fn connect_includes_adjacent_edges_and_added_chords() -> Result<()> {
        let mut m = two_panels()?;
        let out = connect_verts(
            &mut m,
            ConnectVertsArgs {
                verts: vec![0, 1, 2],
                ..Default::default()
            },
        )?;
        assert_eq!(out.edges.len(), 3);
        assert_eq!(m.faces.len(), 3);
        assert!(m.edges.get([0, 2]).is_some());
        let out = connect_vert_pair(
            &mut m,
            ConnectVertPairArgs {
                verts: vec![0, 4],
                ..Default::default()
            },
        )?;
        assert_eq!(out.edges.len(), 1);
        assert_eq!(m.faces.len(), 4);
        Ok(())
    }
    #[test]
    fn reflex_corner_splits_l_shape_into_two_quads() -> Result<()> {
        let mut m = BMesh::default();
        for (x, y) in [(0., 0.), (2., 0.), (2., 1.), (1., 1.), (1., 2.), (0., 2.)] {
            m.verts.new(Vec3::new(x, y, 0.));
        }
        m.faces_mut().new(&[0, 1, 2, 3, 4, 5])?;
        let out = connect_verts_concave(&mut m, ConnectVertsConcaveArgs { faces: vec![0] })?;
        assert_eq!(out.faces.len(), 2);
        assert_eq!(out.edges, [m.edges.get([3, 0]).unwrap()]);
        assert!(m.faces.iter().all(|f| f.verts.len() == 4));
        Ok(())
    }
    #[test]
    fn split_nonplanar_uses_angle_limit() -> Result<()> {
        let mut m = panel();
        m.verts[2].co.z = 0.5;
        let invoke = |m: &mut BMesh, angle_limit| {
            connect_verts_nonplanar(
                m,
                ConnectVertsNonplanarArgs {
                    angle_limit,
                    faces: vec![0],
                },
            )
        };
        assert!(invoke(&mut m, 1.0)?.edges.is_empty());
        let out = invoke(&mut m, 0.01)?;
        assert_eq!(out.edges.len(), 1);
        assert_eq!(out.faces, [0, 1]);
        assert_eq!(m.edges[out.edges[0]].verts, [0, 2]);
        Ok(())
    }
    #[test]
    fn insert_from_either_endpoint_preserves_identity_and_uv() -> Result<()> {
        for (start, x) in [(0, 0.5), (1, 1.5)] {
            let mut m = panel();
            let e = m.edges.get([0, 1]).unwrap();
            m.edges[e].seam = true;
            let (new, v) = edge_split(&mut m, e, start, 0.25)?;
            assert_eq!(m.verts[v].co, Vec3::X * x);
            assert!(m.edges[new].seam);
            assert_eq!(m.edges[new].verts, [start, v]);
            assert!(m.edges[e].verts.contains(&(1 - start)));
            assert_eq!(m.faces[0].verts, [0, 4, 1, 2, 3]);
            assert_eq!(m.loops[m.faces[0].loops[1]][0].uv, Vec2::X * x);
        }
        Ok(())
    }
    #[test]
    fn split_join_and_flip() -> Result<()> {
        let mut m = panel();
        assert!(face_split(&mut m, 0, 0, 1, Default::default()).is_err());
        let (f, l) = face_split(&mut m, 0, 0, 2, Default::default())?;
        assert_eq!(m.loops[l].vert, 0);
        assert_eq!(m.faces[0].verts, [0, 1, 2]);
        assert_eq!(m.faces[f].verts, [3, 0, 2]);
        assert_eq!(m.faces[f].material_index, 3);
        let joined = face_join(&mut m, &[0, f], true)?.unwrap();
        assert!(!m.faces.contains(f));
        assert_eq!(m.edges.len(), 4);
        assert_eq!(m.faces[joined].verts, [0, 1, 2, 3]);
        face_flip(&mut m, joined)?;
        assert_eq!(m.faces[joined].verts, [0, 3, 2, 1]);
        Ok(())
    }
    #[test]
    fn rotate_shared_edge() -> Result<()> {
        let mut m = panel();
        face_split(&mut m, 0, 0, 2, Default::default())?;
        let old = m.edges.get([0, 2]).unwrap();
        let rotated = edge_rotate(&mut m, old, true)?.unwrap();
        assert_eq!(m.edges.get([1, 3]), Some(rotated));
        assert!(!m.edges.contains(old));
        assert_eq!(m.faces.len(), 2);
        Ok(())
    }
    #[test]
    fn bisect_respects_cut_count() -> Result<()> {
        let mut m = panel();
        let edge = m.edges.get([3, 0]).unwrap();
        let args = BisectEdgesArgs {
            edges: vec![edge],
            cuts: 2,
            edge_percents: BTreeMap::from([(edge, 0.35)]),
        };
        let split = bisect_edges(&mut m, args)?.geom_split;
        assert_eq!(split.verts, [4, 5]);
        assert_eq!(split.edges, [edge, 4, 5]);
        assert!((m.verts[4].co.y - 2. / 3.).abs() < 1e-6);
        assert!((m.verts[5].co.y - 1. / 3.).abs() < 1e-6);
        assert_eq!(m.faces[0].verts, [0, 1, 2, 3, 4, 5]);
        Ok(())
    }
    #[test]
    fn cut_and_clear_no_cap() -> Result<()> {
        for (inner, outer, faces) in [
            (false, false, 2),
            (true, false, 1),
            (false, true, 1),
            (true, true, 0),
        ] {
            let mut m = panel();
            let geom = Geometry {
                verts: vec![0, 1, 2, 3],
                edges: vec![0, 1, 2, 3],
                faces: vec![0],
            };
            let result = bisect_plane(
                &mut m,
                BisectPlaneArgs {
                    geom,
                    plane_no: Vec3::X,
                    plane_co: Vec3::X,
                    dist: 1e-4,
                    clear_inner: inner,
                    clear_outer: outer,
                    ..Default::default()
                },
            )?;
            assert_eq!(result.geom_cut.verts, [4, 5]);
            assert_eq!(result.geom_cut.edges, [6]);
            assert!(result.geom_cut.faces.is_empty());
            assert_eq!(m.faces.len(), faces);
            assert_eq!(result.geom.faces.len(), faces);
            assert_eq!(m.edges[6].verts, [4, 5]);
            if !inner {
                assert_eq!(m.faces[1].verts, [0, 4, 5, 3]);
            }
            if !outer {
                assert_eq!(m.faces[0].verts, [4, 1, 2, 5]);
            }
            for l in m.loops.iter() {
                assert_eq!(l[0].uv, m.verts[l.vert].co.truncate());
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct SplitArgs<'a> {
    pub geom: Geometry,
    pub dest: Option<&'a mut BMesh>,
    pub use_only_faces: bool,
}
pub struct SplitResult {
    pub geom: Geometry,
    pub boundary_map: BTreeMap<usize, usize>,
    pub isovert_map: BTreeMap<usize, usize>,
}
/// Copy the selected island, then discard the old elements whose users
/// all belonged to it. Boundary edges still used outside the selection stay.
pub fn split(m: &mut BMesh, mut args: SplitArgs<'_>) -> Result<SplitResult> {
    use super::ops::{DuplicateArgs, duplicate};
    if args.dest.is_some() {
        return Err("Splitting into a separate destination mesh is unsupported".into());
    }
    if args.use_only_faces {
        args.geom.verts.clear();
        args.geom.edges.clear();
    }
    let mut selected = args.geom.clone();
    selected.complete(m)?;
    let copy = duplicate(
        m,
        DuplicateArgs {
            geom: args.geom,
            ..Default::default()
        },
    )?;
    for f in selected.faces {
        m.faces_mut().remove(f)?;
    }
    for e in selected.edges {
        if m.edges[e].link_faces.is_empty() {
            m.edges_mut().remove(e)?;
        }
    }
    for v in selected.verts {
        if m.verts[v].link_edges.is_empty() {
            m.verts_mut().remove(v)?;
        }
    }
    let boundary_map = copy
        .boundary_map
        .into_iter()
        .map(|(old, new)| (if m.edges.contains(old) { old } else { new }, new))
        .collect();
    let isovert_map = copy
        .isovert_map
        .into_iter()
        .map(|(old, new)| (if m.verts.contains(old) { old } else { new }, new))
        .collect();
    m.normal_update();
    Ok(SplitResult {
        geom: copy.geom,
        boundary_map,
        isovert_map,
    })
}

#[derive(Default)]
pub struct SplitEdgesArgs {
    pub edges: Vec<usize>,
    pub verts: Vec<usize>,
    pub use_verts: bool,
}
pub struct SplitEdgesResult {
    pub edges: Vec<usize>,
}

/// Identify connected face fans at a vertex, crossing only uncut edges.
fn fans(m: &BMesh, v: usize, cut: &BTreeSet<usize>) -> Vec<Vec<usize>> {
    let mut remaining: BTreeSet<_> = m.verts[v].link_faces.iter().copied().collect();
    let mut groups = Vec::new();
    while let Some(first) = remaining.pop_first() {
        let mut group = vec![first];
        let mut i = 0;
        while i < group.len() {
            let face = &m.faces[group[i]];
            for &id in &face.edges {
                let e = &m.edges[id];
                if cut.contains(&id) || !e.verts.contains(&v) {
                    continue;
                }
                for &other in &e.link_faces {
                    if remaining.remove(&other) {
                        group.push(other);
                    }
                }
            }
            i += 1;
        }
        groups.push(group);
    }
    groups
}

pub fn split_edges(m: &mut BMesh, args: SplitEdgesArgs) -> Result<SplitEdgesResult> {
    let selected: BTreeSet<_> = args.edges.into_iter().collect();
    if selected.iter().any(|&e| !m.edges.contains(e))
        || args.verts.iter().any(|&v| !m.verts.contains(v))
    {
        return Err("Invalid split edge selection".into());
    }
    let mut changed = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut splits = Vec::new();
    for &edge in &selected {
        for v in m.edges[edge].verts {
            if !seen.insert(v)
                || (args.use_verts && !args.verts.is_empty() && !args.verts.contains(&v))
            {
                continue;
            }
            let mut groups = fans(m, v, &selected);
            groups.pop();
            for group in groups {
                let copy = m.verts.capacity_slots() + splits.len();
                splits.push(v);
                for face in group {
                    changed.insert((face, v), copy);
                }
            }
        }
    }
    // Only edge endpoints that belong to distinct fans can be separated in
    // a mesh where parallel edge slots are disallowed.
    let mapped = |face, v| changed.get(&(face, v)).copied().unwrap_or(v);
    for &edge in &selected {
        let e = &m.edges[edge];
        let pairs: BTreeSet<_> = e
            .link_faces
            .iter()
            .map(|&f| e.verts.map(|v| mapped(f, v)))
            .collect();
        if pairs.len() != e.link_faces.len() {
            return Err("Cut would require parallel edges with identical endpoints".into());
        }
    }
    let mut affected = BTreeSet::new();
    let mut data = BTreeMap::new();
    for (&(face, v), &copy) in &changed {
        let (vs, attrs) = data
            .entry(face)
            .or_insert_with(|| (m.faces[face].verts.clone(), FaceData::from_mesh(m, face)));
        for vertex in vs {
            if *vertex == v {
                *vertex = copy;
            }
        }
        attrs.uv.insert(copy, attrs.uv[&v].clone());
        affected.extend(m.faces[face].edges.iter().copied());
    }
    for v in splits {
        let copy = m.verts.new(m.verts[v].co);
        m.verts[copy].normal = m.verts[v].normal;
    }
    let mut edges: Vec<_> = selected.iter().copied().collect();
    for id in affected {
        let e = m.edges[id].clone();
        let mut pairs = BTreeSet::new();
        for &face in &e.link_faces {
            let pair = e.verts.map(|v| mapped(face, v));
            if !pairs.insert(pair) {
                continue;
            }
            if pairs.len() == 1 {
                m.replace_edge(id, pair)?;
            } else {
                let new = m.edges_mut().new(pair)?;
                m.edges[new].seam = e.seam;
                m.edges[new].smooth = e.smooth;
                edges.push(new);
            }
        }
    }
    for (id, (verts, attrs)) in data {
        m.replace_face(id, &verts)?;
        attrs.assign(m, id);
    }
    m.normal_update();
    Ok(SplitEdgesResult { edges })
}

#[derive(Default)]
pub struct ConnectVertsArgs {
    pub verts: Vec<usize>,
    pub faces_exclude: Vec<usize>,
    pub check_degenerate: bool,
}
pub struct ConnectVertsResult {
    pub edges: Vec<usize>,
}

fn chord_inside(m: &BMesh, face: usize, a: usize, b: usize) -> bool {
    let mut f = m.faces[face].clone();
    f.normal = f.calc_normal(m);
    let start = m.verts[a].co;
    let end = m.verts[b].co;
    if !super::geometry::intersect_face_point(m, &f, (start + end) * 0.5) {
        return false;
    }
    let side = |x: Vec3, y: Vec3| x.cross(y).dot(f.normal);
    for &e in &f.edges {
        let [u, v] = m.edges[e].verts;
        if [u, v].iter().any(|&i| i == a || i == b) {
            continue;
        }
        let (p, q) = (m.verts[u].co, m.verts[v].co);
        if side(end - start, p - start) * side(end - start, q - start) <= 0.
            && side(q - p, start - p) * side(q - p, end - p) <= 0.
        {
            return false;
        }
    }
    true
}

pub fn connect_verts(m: &mut BMesh, args: ConnectVertsArgs) -> Result<ConnectVertsResult> {
    let vertices: BTreeSet<_> = args.verts.into_iter().collect();
    let exclude: BTreeSet<_> = args.faces_exclude.into_iter().collect();
    if vertices.iter().any(|&v| !m.verts.contains(v))
        || exclude.iter().any(|&f| !m.faces.contains(f))
    {
        return Err("Invalid connect vertex selection".into());
    }
    let mut edges: BTreeSet<_> = m
        .edges
        .iter()
        .filter(|e| e.verts.iter().all(|v| vertices.contains(v)))
        .map(|e| e.id)
        .collect();
    let targets: Vec<_> = m
        .faces
        .iter()
        .filter(|f| f.verts.len() > 3 && !exclude.contains(&f.id))
        .map(|f| f.id)
        .collect();
    for face in targets {
        let ring: Vec<_> = m.faces[face]
            .verts
            .iter()
            .copied()
            .filter(|v| vertices.contains(v))
            .collect();
        if ring.len() < 2 {
            continue;
        }
        let mut pieces = vec![face];
        for i in 0..ring.len() {
            let (a, b) = if i + 1 < ring.len() {
                (ring[i], ring[i + 1])
            } else {
                (ring[0], ring[i])
            };
            if m.edges.get([a, b]).is_some() {
                continue;
            }
            let Some(&part) = pieces
                .iter()
                .find(|&&id| m.faces[id].verts.contains(&a) && m.faces[id].verts.contains(&b))
            else {
                continue;
            };
            if args.check_degenerate && !chord_inside(m, part, a, b) {
                continue;
            }
            let (next, l) = face_split(m, part, a, b, Default::default())?;
            pieces.push(next);
            edges.insert(m.loops[l].edge);
        }
    }
    m.normal_update();
    Ok(ConnectVertsResult {
        edges: edges.into_iter().collect(),
    })
}

#[derive(Default)]
pub struct ConnectVertPairArgs {
    pub verts: Vec<usize>,
    pub verts_exclude: Vec<usize>,
    pub faces_exclude: Vec<usize>,
}
pub struct ConnectVertPairResult {
    pub edges: Vec<usize>,
}
pub fn connect_vert_pair(
    m: &mut BMesh,
    args: ConnectVertPairArgs,
) -> Result<ConnectVertPairResult> {
    let [a, b] = args.verts[..] else {
        return Err("Expected two vertices".into());
    };
    if a == b || !m.verts.contains(a) || !m.verts.contains(b) {
        return Err("Invalid vertex pair".into());
    }
    if args.verts_exclude.contains(&a) || args.verts_exclude.contains(&b) {
        return Ok(ConnectVertPairResult { edges: vec![] });
    }
    if let Some(edge) = m.edges.get([a, b]) {
        return Ok(ConnectVertPairResult { edges: vec![edge] });
    }
    let allowed = |f: &usize| !args.faces_exclude.contains(f);
    let lhs: Vec<_> = m.verts[a]
        .link_faces
        .iter()
        .copied()
        .filter(allowed)
        .collect();
    let rhs: Vec<_> = m.verts[b]
        .link_faces
        .iter()
        .copied()
        .filter(allowed)
        .collect();
    if lhs.iter().any(|f| rhs.contains(f)) {
        let out = connect_verts(
            m,
            ConnectVertsArgs {
                verts: args.verts,
                faces_exclude: args.faces_exclude,
                check_degenerate: true,
            },
        )?;
        return Ok(ConnectVertPairResult { edges: out.edges });
    }
    if lhs.is_empty() || rhs.is_empty() {
        return Ok(ConnectVertPairResult { edges: vec![] });
    }
    // The cutting plane passes through both endpoints. Project their normals
    // onto the plane perpendicular to the path before averaging, to avoid
    // giving an endpoint that is almost edge-on too much weight.
    let origin = m.verts[a].co;
    let dir = (origin - m.verts[b].co)
        .try_normalize()
        .ok_or("Coincident endpoints")?;
    let [na, nb] = [a, b].map(|v| {
        let mut normal = m.verts[v].normal;
        if normal == Vec3::ZERO {
            normal = m.verts[v]
                .link_faces
                .iter()
                .map(|&f| m.faces[f].calc_normal(m))
                .sum::<Vec3>()
                .normalize_or_zero();
        }
        normal - dir * dir.dot(normal)
    });
    let axis = dir
        .cross(if na.dot(nb) < 0. { na - nb } else { na + nb })
        .try_normalize()
        .ok_or("Ambiguous pair cut plane")?;
    const EPS: f32 = 1e-4;
    #[derive(Clone, Copy, Debug, Ord, PartialOrd, Eq, PartialEq)]
    enum Hit {
        Vertex(usize),
        Edge(usize),
    }
    let mut locations = BTreeMap::new();
    let mut fractions = BTreeMap::new();
    let mut connections: BTreeMap<Hit, Vec<Hit>> = BTreeMap::new();
    let offset = |v: usize| axis.dot(m.verts[v].co - origin);
    for face in m.faces.iter() {
        if !allowed(&face.id) {
            continue;
        }
        let mut crossed = Vec::new();
        for (&v, &id) in face.verts.iter().zip(&face.edges) {
            if !args.verts_exclude.contains(&v) && offset(v).abs() <= EPS {
                locations.insert(Hit::Vertex(v), m.verts[v].co);
                crossed.push(Hit::Vertex(v));
            }
            let [u, w] = m.edges[id].verts;
            let (d0, d1) = (offset(u), offset(w));
            if d0.abs() >= EPS && d1.abs() >= EPS && d0.signum() != d1.signum() {
                let t = d0 / (d0 - d1);
                locations.insert(Hit::Edge(id), m.verts[u].co.lerp(m.verts[w].co, t));
                fractions.insert(id, t);
                crossed.push(Hit::Edge(id));
            }
        }
        if crossed.len() > 2 {
            let along = axis.cross(face.calc_normal(m));
            crossed.sort_by(|a, b| along.dot(locations[a]).total_cmp(&along.dot(locations[b])));
        }
        for pair in crossed.windows(2) {
            let [u, v] = [pair[0], pair[1]];
            connections.entry(u).or_default().push(v);
            connections.entry(v).or_default().push(u);
        }
    }
    // Distances are nonnegative, so their bit patterns sort in numeric order.
    // Recover the winning path before splitting anything.
    let start = Hit::Vertex(a);
    let end = Hit::Vertex(b);
    let mut dist = BTreeMap::from([(start, 0_f32)]);
    let mut prev = BTreeMap::new();
    let mut heap = std::collections::BinaryHeap::from([std::cmp::Reverse((0_u32, start))]);
    while let Some(std::cmp::Reverse((bits, current))) = heap.pop() {
        if current == end {
            break;
        }
        if dist[&current].to_bits() != bits {
            continue;
        }
        for &other in connections.get(&current).into_iter().flatten() {
            let d = dist[&current] + locations[&current].distance(locations[&other]);
            if d < *dist.get(&other).unwrap_or(&f32::MAX) {
                prev.insert(other, current);
                dist.insert(other, d);
                heap.push(std::cmp::Reverse((d.to_bits(), other)));
            }
        }
    }
    if !prev.contains_key(&end) {
        return Ok(ConnectVertPairResult { edges: vec![] });
    }
    let mut path = vec![a, b];
    let mut current = prev[&end];
    while current != start {
        let v = match current {
            Hit::Vertex(v) => v,
            Hit::Edge(e) => edge_split(m, e, m.edges[e].verts[0], fractions[&e])?.1,
        };
        path.push(v);
        current = prev[&current];
    }
    let result = connect_verts(
        m,
        ConnectVertsArgs {
            verts: path,
            faces_exclude: args.faces_exclude,
            check_degenerate: true,
        },
    )?;
    Ok(ConnectVertPairResult {
        edges: result.edges,
    })
}

#[derive(Default)]
pub struct ConnectVertsConcaveArgs {
    pub faces: Vec<usize>,
}
#[derive(Default)]
pub struct ConnectVertsConcaveResult {
    pub edges: Vec<usize>,
    pub faces: Vec<usize>,
}

pub fn connect_verts_concave(
    m: &mut BMesh,
    args: ConnectVertsConcaveArgs,
) -> Result<ConnectVertsConcaveResult> {
    use super::fill::{TriangulateArgs, triangulate};
    if args.faces.iter().any(|&id| !m.faces.contains(id)) {
        return Err("Invalid face".into());
    }
    let mut out = ConnectVertsConcaveResult::default();
    for face in args.faces {
        if m.faces[face].verts.len() <= 3 {
            continue;
        }
        let normal = m.faces[face].calc_normal(m);
        m.faces[face].normal = normal;
        let reflex: BTreeSet<_> = m.faces[face]
            .loops
            .iter()
            .map(|&l| &m.loops[l])
            .filter(|l| !l.is_convex(m))
            .map(|l| l.vert)
            .collect();
        if reflex.is_empty() {
            continue;
        }
        let mut tris = triangulate(
            m,
            TriangulateArgs {
                faces: vec![face],
                ..Default::default()
            },
        )?;
        out.faces.push(face);
        out.faces.extend(tris.faces);
        // Try merging the longest diagonals first. Keep connections between
        // two reflex vertices until the end, since those tend to divide lobes.
        let priority = |id: usize| m.edges[id].verts.iter().all(|v| reflex.contains(v));
        let length = |id: usize| {
            let [a, b] = m.edges[id].verts.map(|v| m.verts[v].co);
            a.distance_squared(b)
        };
        tris.edges.sort_by(|&a, &b| {
            priority(a)
                .cmp(&priority(b))
                .then_with(|| length(b).total_cmp(&length(a)))
        });
        for edge in tris.edges {
            let e = &m.edges[edge];
            let merge = e.is_contiguous(m)
                && e.link_loops.iter().all(|&l| {
                    let corner = &m.loops[l];
                    let other = &m.loops[corner.link_loop_radial_next];
                    let point = |id: usize| m.verts[m.loops[id].vert].co;
                    let next = m.loops[other.link_loop_next].link_loop_next;
                    (point(next) - point(l))
                        .cross(point(corner.link_loop_prev) - point(l))
                        .dot(normal)
                        > f32::EPSILON
                });
            if merge && let Some(joined) = face_join(m, &e.link_faces.clone(), true)? {
                out.faces.push(joined);
            } else {
                out.edges.push(edge);
            }
        }
    }
    out.edges.sort_unstable();
    out.faces.retain(|&f| m.faces.contains(f));
    out.faces.sort_unstable();
    out.faces.dedup();
    for &f in &out.faces {
        m.faces[f].normal = m.faces[f].calc_normal(m);
    }
    m.normal_update();
    Ok(out)
}

#[derive(Default)]
pub struct ConnectVertsNonplanarArgs {
    pub angle_limit: f32,
    pub faces: Vec<usize>,
}
#[derive(Default)]
pub struct ConnectVertsNonplanarResult {
    pub edges: Vec<usize>,
    pub faces: Vec<usize>,
}

fn planar_error(m: &BMesh, vs: &[usize], i: usize, j: usize) -> Option<(Vec3, f32)> {
    let n = vs.len();
    let point = |k: usize| m.verts[vs[k % n]].co;
    let end = if j < i { n + j } else { j };
    let mut previous = point(end);
    let mut normal = Vec3::ZERO;
    for k in i..=end {
        let current = point(k);
        normal.x += (previous.y - current.y) * (previous.z + current.z);
        normal.y += (previous.z - current.z) * (previous.x + current.x);
        normal.z += (previous.x - current.x) * (previous.y + current.y);
        previous = current;
    }
    let normal = normal.try_normalize()?;
    let mut previous = normal.dot(point(end));
    let mut error = 0.;
    for k in i..=end {
        let z = normal.dot(point(k));
        error += (z - previous).abs();
        previous = z;
    }
    Some((normal, error))
}

pub fn connect_verts_nonplanar(
    m: &mut BMesh,
    args: ConnectVertsNonplanarArgs,
) -> Result<ConnectVertsNonplanarResult> {
    if !args.angle_limit.is_finite() || args.faces.iter().any(|&id| !m.faces.contains(id)) {
        return Err("Invalid face or angle".into());
    }
    let mut stack = args.faces;
    let mut out = ConnectVertsNonplanarResult::default();
    let threshold = args.angle_limit.cos();
    while let Some(face) = stack.pop() {
        let vs = &m.faces[face].verts;
        let n = vs.len();
        if n <= 3 {
            continue;
        }
        let mut best = None;
        let mut error = f32::MAX;
        for i in 0..n {
            for j in i + 2..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                let Some((a, ea)) = planar_error(m, vs, i, j) else {
                    continue;
                };
                let Some((b, eb)) = planar_error(m, vs, j, i) else {
                    continue;
                };
                if ea + eb < error && chord_inside(m, face, vs[i], vs[j]) {
                    best = Some((vs[i], vs[j], a.dot(b)));
                    error = ea + eb;
                }
            }
        }
        if let Some((a, b, cos)) = best
            && cos < threshold
        {
            let (other, l) = face_split(
                m,
                face,
                a,
                b,
                FaceSplitArgs {
                    use_exist: false,
                    ..Default::default()
                },
            )?;
            out.edges.push(m.loops[l].edge);
            for f in [face, other] {
                m.faces[f].normal = m.faces[f].calc_normal(m);
                out.faces.push(f);
                if m.faces[f].verts.len() > 3 {
                    stack.push(f);
                }
            }
        }
    }
    out.faces.sort_unstable();
    out.faces.dedup();
    m.normal_update();
    Ok(out)
}
