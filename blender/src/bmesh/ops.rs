// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Deterministic static modelling operators. Geometry elements are stable BMesh IDs.
pub use super::extended::*;
use crate::{Result, bmesh::types::BMesh};
use glam::{Mat4, Vec2, Vec3};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Default, Debug)]
pub struct Geometry {
    pub verts: Vec<usize>,
    pub edges: Vec<usize>,
    pub faces: Vec<usize>,
}
impl Geometry {
    /// Expand selected elements to their closure in first occurrence order.
    pub fn complete(&mut self, m: &BMesh) -> Result<()> {
        let mut seen = HashSet::new();
        self.faces.retain(|x| seen.insert(*x));
        for &f in &self.faces {
            if !m.faces.contains(f) {
                return Err("invalid face".into());
            }
            self.edges.extend_from_slice(&m.faces[f].edges);
        }
        seen.clear();
        self.edges.retain(|x| seen.insert(*x));
        for &e in &self.edges {
            if !m.edges.contains(e) {
                return Err("invalid edge".into());
            }
            self.verts.extend_from_slice(&m.edges[e].verts);
        }
        seen.clear();
        self.verts.retain(|x| seen.insert(*x));
        if self.verts.iter().any(|&x| !m.verts.contains(x)) {
            return Err("invalid vertex".into());
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct DuplicateArgs {
    pub geom: Geometry,
    pub use_select_history: bool,
    pub use_edge_flip_from_face: bool,
}
#[derive(Default)]
pub struct DuplicateResult {
    pub geom_orig: Geometry,
    pub geom: Geometry,
    pub vert_map: BTreeMap<usize, usize>,
    pub edge_map: BTreeMap<usize, usize>,
    pub face_map: BTreeMap<usize, usize>,
    pub boundary_map: BTreeMap<usize, usize>,
    pub isovert_map: BTreeMap<usize, usize>,
}
fn copy_edge(m: &mut BMesh, src: usize, dst: usize) {
    m.edges[dst].smooth = m.edges[src].smooth;
    m.edges[dst].seam = m.edges[src].seam;
}
fn copy_face(m: &mut BMesh, src: usize, dst: usize) {
    m.faces[dst].normal = m.faces[src].normal;
    m.faces[dst].smooth = m.faces[src].smooth;
    m.faces[dst].material_index = m.faces[src].material_index;
}
pub fn duplicate(m: &mut BMesh, args: DuplicateArgs) -> Result<DuplicateResult> {
    if args.use_select_history || args.use_edge_flip_from_face {
        return Err("unsupported duplicate flags".into());
    }
    let mut r = DuplicateResult {
        geom_orig: args.geom,
        ..Default::default()
    };

    // Duplicate explicit elements in BMesh order. The implicit closure of an
    // edge or face follows the endpoint or loop order of that element.
    let mut source = r.geom_orig.clone();
    source.verts.sort_unstable();
    source.edges.sort_unstable();
    source.faces.sort_unstable();
    for &e in &source.edges {
        if !m.edges.contains(e) {
            return Err("invalid edge".into());
        }
        source.verts.extend(m.edges[e].verts);
    }
    for &f in &source.faces {
        if !m.faces.contains(f) {
            return Err("invalid face".into());
        }
        source.verts.extend_from_slice(&m.faces[f].verts);
    }
    source.complete(m)?;
    let edges: HashSet<_> = source.edges.iter().copied().collect();
    let faces: HashSet<_> = source.faces.iter().copied().collect();
    for &v in &source.verts {
        let id = m.verts.new(m.verts[v].co);
        m.verts[id].normal = m.verts[v].normal;
        r.geom.verts.push(id);
        r.vert_map.insert(v, id);
        r.vert_map.insert(id, v);
        if m.verts[v].link_edges.iter().all(|e| !edges.contains(e)) {
            r.isovert_map.insert(v, id);
        }
    }
    for &e in &source.edges {
        let verts = m.edges[e].verts.map(|v| r.vert_map[&v]);
        let id = m.edges_mut().new(verts)?;
        copy_edge(m, e, id);
        r.geom.edges.push(id);
        r.edge_map.insert(e, id);
        r.edge_map.insert(id, e);
        if m.edges[e]
            .link_faces
            .iter()
            .filter(|f| faces.contains(f))
            .count()
            <= 1
        {
            r.boundary_map.insert(e, id);
        }
    }
    for &f in &source.faces {
        let vertices: Vec<_> = m.faces[f].verts.iter().map(|v| r.vert_map[v]).collect();
        let id = m.faces_mut().new(&vertices)?;
        copy_face(m, f, id);
        for (&a, &b) in m.faces[f].loops.iter().zip(&m.faces[id].loops) {
            for layer in 0..m.loops.layers.uv.len() {
                m.loops[b][layer].uv = m.loops[a][layer].uv;
            }
        }
        r.geom.faces.push(id);
        r.face_map.insert(f, id);
        r.face_map.insert(id, f);
    }
    Ok(r)
}

// Blender bmo_normals.cc, recalc_face_normals_find_index (6dba84d904e6).
// For open surfaces signed volume is ambiguous. Find the outermost corner,
// breaking ties by edge direction, then alignment of the corner normal.
fn outward_seed(m: &BMesh, group: &[usize]) -> (usize, bool) {
    let mut center = Vec3::ZERO;
    let mut area = 0.;
    let scale = 1. / group.len() as f32;
    for &id in group {
        let f = &m.faces[id];
        let weight = f.calc_area(m);
        center += f.calc_center_median_weighted(m) * (scale * weight);
        area += weight;
    }
    if area != 0. {
        center *= area.recip();
    }
    let mut best = (f32::EPSILON, f32::MIN, f32::MIN);
    let mut seed = (group[0], false);
    for &id in group {
        let f = &m.faces[id];
        for &l in &f.loops {
            let corner = &m.loops[l];
            let p = m.verts[corner.vert].co;
            let offset = p - center;
            let d2 = offset.length_squared();
            if d2 < best.0 {
                continue;
            }
            let dir = offset * d2.sqrt().recip();
            let [a, b] = [corner.link_loop_next, corner.link_loop_prev]
                .map(|n| m.verts[m.loops[n].vert].co - p);
            if a.length() <= f32::EPSILON || b.length() <= f32::EPSILON {
                continue;
            }
            let (a, b) = (a.normalize(), b.normalize());
            let edge = dir.dot(a).max(dir.dot(b));
            let mut normal = a.cross(b);
            if normal.length() <= f32::EPSILON {
                continue;
            }
            normal = normal.normalize();
            if normal.dot(f.normal) < 0. {
                normal = -normal;
            }
            let alignment = dir.dot(normal);
            let score = (d2, edge, alignment.abs());
            if score > best {
                best = score;
                seed = (id, alignment < 0.);
            }
        }
    }
    seed
}

/// Orient entire manifold components in mesh order, flipping only selected faces.
pub fn recalc_face_normals(m: &mut BMesh, faces: &[usize]) -> Result<()> {
    let size = m.faces.capacity_slots();
    let mut selected = vec![false; size];
    for &f in faces {
        if !m.faces.contains(f) {
            return Err("invalid face".into());
        }
        selected[f] = true;
    }
    let mut flips = vec![None; size];
    let mut stack = Vec::new();
    let mut group = Vec::new();
    for start in 0..size {
        if !m.faces.contains(start) || flips[start].is_some() {
            continue;
        }
        stack.push(start);
        group.clear();
        flips[start] = Some(false);
        while let Some(f) = stack.pop() {
            group.push(f);
            for &l in &m.faces[f].loops {
                let a = &m.loops[l];
                if m.edges[a.edge].link_faces.len() != 2 {
                    continue;
                }
                let b = &m.loops[a.link_loop_radial_next];
                if flips[b.face].is_none() {
                    flips[b.face] = Some(flips[f].unwrap() ^ (a.vert == b.vert));
                    stack.push(b.face);
                }
            }
        }
        if !group.iter().any(|&f| selected[f]) {
            continue;
        }
        // Parity was propagated relative to start. Rebase it on Blender's seed.
        let (seed, inward) = outward_seed(m, &group);
        let reverse = flips[seed].unwrap() ^ inward;
        for &f in &group {
            if selected[f] && (flips[f].unwrap() ^ reverse) {
                m.normal_flip(f);
            }
        }
    }
    m.normal_update();
    Ok(())
}

#[derive(Default)]
pub struct CreateIcosphereArgs {
    pub subdivisions: usize,
    pub radius: f32,
    pub matrix: Mat4,
    pub calc_uvs: bool,
}
pub struct CreateIcosphereResult {
    pub verts: Vec<usize>,
}

pub fn create_icosphere(m: &mut BMesh, args: CreateIcosphereArgs) -> Result<CreateIcosphereResult> {
    let CreateIcosphereArgs {
        subdivisions,
        radius,
        matrix,
        calc_uvs,
    } = args;
    if subdivisions > 9 || !matrix.is_finite() || !radius.is_finite() || radius < 0. {
        return Err("supported icosphere: subdivisions 0..9, finite nonnegative radius".into());
    }
    // The reference uses rounded seed coordinates. Subdivision places
    // normalized linear interpolants on edges before filling interior rows.
    let seed = [
        [0., 0., -1.],
        [0.72360, -0.52572, -0.447215],
        [-0.276385, -0.85064, -0.447215],
        [-0.894425, 0., -0.447215],
        [-0.276385, 0.85064, -0.447215],
        [0.72360, 0.52572, -0.447215],
        [0.276385, -0.85064, 0.447215],
        [-0.72360, -0.52572, 0.447215],
        [-0.72360, 0.52572, 0.447215],
        [0.276385, 0.85064, 0.447215],
        [0.894425, 0., 0.447215],
        [0., 0., 1.],
    ]
    .map(Vec3::from_array);
    let triangles = [
        [0, 1, 2],
        [1, 0, 5],
        [0, 2, 3],
        [0, 3, 4],
        [0, 4, 5],
        [1, 5, 10],
        [2, 1, 6],
        [3, 2, 7],
        [4, 3, 8],
        [5, 4, 9],
        [1, 10, 6],
        [2, 6, 7],
        [3, 7, 8],
        [4, 8, 9],
        [5, 9, 10],
        [6, 10, 11],
        [7, 6, 11],
        [8, 7, 11],
        [9, 8, 11],
        [10, 9, 11],
    ];
    // Corner coordinates of Blender's triangular atlas. The same geometric
    // vertex has different texture coordinates on opposite sides of a seam.
    let uv_layer = m.loops.layers.uv.active.filter(|_| calc_uvs);
    let mut uv = HashMap::new();
    let n = 1usize << subdivisions.saturating_sub(1);
    let mut points = Vec::with_capacity(10 * n * n + 2);
    points.extend(seed);
    let mut chains = HashMap::new();
    let mut edges = Vec::new();
    for [a, b, c] in triangles {
        for [x, y] in [[c, a], [a, b], [b, c]] {
            if chains.contains_key(&(x, y)) {
                continue;
            }
            let mut chain = vec![x];
            for k in 1..n {
                chain.push(points.len());
                points.push(seed[x].lerp(seed[y], k as f32 / n as f32));
            }
            chain.push(y);
            edges.push([x, y]);
            chains.insert((y, x), chain.iter().rev().copied().collect::<Vec<usize>>());
            chains.insert((x, y), chain);
        }
    }
    if n > 1 {
        for p in &mut points {
            *p = p.normalize();
        }
    }
    let mut faces: Vec<_> = triangles
        .iter()
        .map(|&[a, b, c]| [a, chains[&(a, b)][1], chains[&(a, c)][1]])
        .collect();
    let mut edge_order: Vec<_> = edges
        .iter()
        .map(|e| [chains[&(e[0], e[1])][n - 1], e[1]])
        .collect();
    for [x, y] in edges {
        for w in chains[&(x, y)][..n].windows(2) {
            edge_order.push([w[0], w[1]])
        }
    }
    for (patch, [a, b, c]) in triangles.into_iter().enumerate().rev() {
        let uv_at = |i: usize, k: usize| {
            let xs = [
                [2, 3, 1],
                [3, 4, 5],
                [10, 11, 9],
                [8, 9, 7],
                [6, 7, 5],
                [3, 5, 4],
                [1, 3, 2],
                [9, 11, 10],
                [7, 9, 8],
                [5, 7, 6],
                [3, 4, 2],
                [1, 2, 0],
                [9, 10, 8],
                [7, 8, 6],
                [5, 6, 4],
                [2, 4, 3],
                [0, 2, 1],
                [8, 10, 9],
                [6, 8, 7],
                [4, 6, 5],
            ][patch];
            let ys = match patch {
                0..=4 => [0, 1, 1],
                5..=9 => [1, 1, 2],
                10..=14 => [1, 2, 2],
                _ => [2, 2, 3],
            };
            let endpoint = |j: usize| {
                Vec2::new(
                    if xs[j] == 0 {
                        0.
                    } else {
                        1. - (11 - xs[j]) as f32 * 0.090909
                    },
                    [0., 0.157461, 0.314921, 0.472382][ys[j]],
                )
            };
            (endpoint(0) * (i - k) as f32 + endpoint(1) * k as f32 + endpoint(2) * (n - i) as f32)
                / n as f32
        };
        if uv_layer.is_some() {
            uv.insert((patch, c), uv_at(0, 0));
            for (k, &v) in chains[&(a, b)].iter().enumerate() {
                uv.insert((patch, v), uv_at(n, k));
            }
        }
        if n == 1 {
            continue;
        }
        let left = &chains[&(c, a)];
        let right = &chains[&(c, b)];
        let mut prev = vec![c];
        let mut grid = vec![];
        for i in 1..n {
            let mut row = vec![left[i]];
            for k in 1..i {
                row.push(points.len());
                points.push(
                    points[left[i]]
                        .lerp(points[right[i]], k as f32 / i as f32)
                        .normalize(),
                );
            }
            row.push(right[i]);
            if uv_layer.is_some() {
                for (k, &v) in row.iter().enumerate() {
                    uv.insert((patch, v), uv_at(i, k));
                }
            }
            edge_order.push([row[i - 1], row[i]]);
            for pair in row[..i].windows(2) {
                edge_order.push([pair[0], pair[1]])
            }
            faces.push([row[0], row[1], prev[0]]);
            prev = row.clone();
            grid.push(row);
        }
        grid.push(chains[&(a, b)].clone());
        for w in grid.windows(2) {
            let (upper, lower) = (&w[0], &w[1]);
            for k in 1..upper.len() {
                edge_order.push([upper[k - 1], lower[k]]);
                edge_order.push([upper[k], lower[k]]);
                faces.push([upper[k - 1], lower[k], upper[k]]);
                faces.push([lower[k], lower[k + 1], upper[k]]);
            }
        }
    }
    let verts: Vec<_> = points
        .iter()
        .map(|&p| m.verts.new(matrix.transform_point3(p * radius)))
        .collect();
    for e in edge_order {
        m.edges_mut().new(e.map(|v| verts[v]))?;
    }
    for (index, f) in faces.into_iter().enumerate() {
        let face = m.faces_mut().new(&f.map(|v| verts[v]))?;
        m.faces[face].normal = m.faces[face].calc_normal(m);
        if let Some(layer) = uv_layer {
            let patch = if index < 20 {
                index
            } else {
                19 - (index - 20) / (n * n - 1)
            };
            for (&l, v) in m.faces[face].loops.iter().zip(f) {
                m.loops[l][layer].uv = uv[&(patch, v)];
            }
        }
    }
    for &v in &verts {
        m.verts[v].normal = m.verts[v].calc_normal(m);
    }
    Ok(CreateIcosphereResult { verts })
}

/// Blender's edge bevel for simple rail and isolated-edge selections.
pub struct BevelArgs {
    pub geom: Vec<usize>,
    pub offset: f32,
    pub offset_type: &'static str,
    pub segments: usize,
    pub profile: f32,
    pub affect: &'static str,
    pub clamp_overlap: bool,
    pub material: i32,
}
impl Default for BevelArgs {
    fn default() -> Self {
        Self {
            geom: vec![],
            offset: 0.,
            offset_type: "OFFSET",
            segments: 0,
            profile: 0.,
            affect: "VERTICES",
            clamp_overlap: false,
            material: 0,
        }
    }
}
#[derive(Default)]
pub struct BevelResult {
    pub verts: Vec<usize>,
    pub edges: Vec<usize>,
    pub faces: Vec<usize>,
}

struct Cut {
    // Preflight every local profile before mutating the BMesh.
    offsets: Vec<Vec3>,
    ends: HashMap<usize, usize>,
    patches: Vec<(usize, Vec<usize>)>,
    vertices: Vec<usize>,
}
impl Cut {
    fn sample(&self, f: usize, g: usize, i: usize, n: usize) -> usize {
        let (start, end) = (self.ends[&f], self.ends[&g]);
        let slot = if i == 0 {
            start
        } else if i == n {
            end
        } else if self.patches.is_empty() {
            if start == 0 { i } else { n - i }
        } else {
            // The half-segment sample shared by two patches.
            3 + if (start + 1) % 3 == end { start } else { end }
        };
        self.vertices[slot]
    }
}

// At an orthogonal three-way junction the bevel is an octant centered
// one offset in from each face. Build the patch in radial winding order.
fn corner_cut(m: &BMesh, v: usize, n: usize, limit: &mut f32) -> Result<Cut> {
    if n > 2 {
        return Err("three-way corner supports one or two segments".into());
    }
    let vertex = &m.verts[v];
    let mut center = Vec3::ZERO;
    for &e in &vertex.link_edges {
        let axis = direction(m, v, e)?;
        if vertex.link_edges.iter().any(|&other| {
            other != e && direction(m, v, other).unwrap_or(Vec3::ZERO).dot(axis).abs() > 1e-5
        }) {
            return Err("three-way bevel requires perpendicular edges".into());
        }
        *limit = limit.min(m.edges[e].calc_length(m) * 0.5);
        center += axis;
    }
    let mut f = vertex.link_faces[0];
    let mut faces = Vec::new();
    let mut offsets = Vec::new();
    for _ in 0..3 {
        let face = &m.faces[f];
        let i = face
            .verts
            .iter()
            .position(|&x| x == v)
            .ok_or("invalid corner")?;
        let e = face.edges[(i + face.edges.len() - 1) % face.edges.len()];
        let u = direction(m, v, e)?;
        let w = direction(m, v, face.edges[i])?;
        faces.push(f);
        offsets.push(u + w);
        f = *m.edges[e]
            .link_faces
            .iter()
            .find(|&&x| x != f)
            .ok_or("invalid corner adjacency")?;
    }
    if f != faces[0] {
        return Err("invalid radial cycle".into());
    }
    let mut patches = vec![];
    if n == 1 {
        patches.push((f, vec![0, 1, 2]));
    } else {
        for i in 0..3 {
            offsets.push(center + (offsets[i] + offsets[(i + 1) % 3] - 2. * center).normalize());
            patches.push((faces[i], vec![i, 3 + i, 6, 3 + (i + 2) % 3]));
        }
        offsets.push(center - center.normalize());
    }
    Ok(Cut {
        offsets,
        ends: faces.into_iter().enumerate().map(|(i, f)| (f, i)).collect(),
        patches,
        vertices: vec![],
    })
}

fn direction(m: &BMesh, v: usize, e: usize) -> Result<Vec3> {
    let other = m.edges[e].other_vert(v).ok_or("invalid edge")?;
    (m.verts[other].co - m.verts[v].co)
        .try_normalize()
        .ok_or_else(|| "zero length edge".into())
}

fn cut_at(
    m: &BMesh,
    v: usize,
    selected: &HashSet<usize>,
    n: usize,
    limit: &mut f32,
) -> Result<Cut> {
    let vertex = &m.verts[v];
    let chosen: Vec<_> = vertex
        .link_edges
        .iter()
        .copied()
        .filter(|e| selected.contains(e))
        .collect();
    if !matches!((vertex.link_edges.len(), chosen.len()), (3, 1..=3) | (4, 2))
        || vertex
            .link_edges
            .iter()
            .any(|&e| m.edges[e].link_faces.len() != 2)
    {
        return Err(
            "unsupported bevel junction: need a simple closed rail or trivalent terminus".into(),
        );
    }
    if chosen.len() == 3 {
        return corner_cut(m, v, n, limit);
    }
    let mut displacements = BTreeMap::<Option<usize>, (Vec3, Vec<usize>)>::new();
    for &f in &vertex.link_faces {
        let edges: Vec<_> = m.faces[f]
            .edges
            .iter()
            .copied()
            .filter(|&e| m.edges[e].verts.contains(&v))
            .collect();
        let [mut a, mut b] = edges[..] else {
            return Err("invalid corner".into());
        };
        if !selected.contains(&a) {
            std::mem::swap(&mut a, &mut b)
        }
        if !selected.contains(&a) {
            continue;
        }
        let u = direction(m, v, a)?;
        let w = direction(m, v, b)?;
        let sin = u.cross(w).length();
        if sin < 1e-6 {
            return Err("collinear bevel corner".into());
        }
        let (key, disp) = if selected.contains(&b) {
            (None, (u + w) / sin)
        } else {
            (Some(b), w / sin)
        };
        let (d, faces) = displacements.entry(key).or_insert((disp, vec![]));
        if !d.abs_diff_eq(disp, 1e-4) {
            return Err("unsupported asymmetric bevel rail".into());
        }
        faces.push(f);
        for e in [a, b] {
            let scale = if selected.contains(&e) { 0.5 } else { 1. };
            *limit = limit.min(scale * m.edges[e].calc_length(m) / disp.length());
        }
    }
    if displacements.len() != 2 {
        return Err("unsupported non-simple bevel rail".into());
    }
    let mut sides = displacements.into_values();
    let (from, f) = sides.next().unwrap();
    let (to, g) = sides.next().unwrap();
    Ok(Cut {
        offsets: (0..=n)
            .map(|i| {
                if i == 0 {
                    return from;
                }
                if i == n {
                    return to;
                }
                let (sin, cos) = (std::f32::consts::FRAC_PI_2 * i as f32 / n as f32).sin_cos();
                (1. - sin) * from + (1. - cos) * to
            })
            .collect(),
        patches: vec![],
        ends: f
            .into_iter()
            .map(|i| (i, 0))
            .chain(g.into_iter().map(|i| (i, n)))
            .collect(),
        vertices: vec![],
    })
}

fn corner_uv(m: &BMesh, f: usize, orig: usize, new: usize, layer: usize) -> Vec2 {
    let face = &m.faces[f];
    let i = face.verts.iter().position(|&v| v == orig).unwrap();
    let a = (i + face.verts.len() - 1) % face.verts.len();
    let b = (i + 1) % face.verts.len();
    let origin = m.verts[orig].co;
    let u = m.verts[face.verts[a]].co - origin;
    let v = m.verts[face.verts[b]].co - origin;
    let d = m.verts[new].co - origin;
    let n = u.cross(v);
    let area = n.length_squared();
    let uv = |j: usize| m.loops[face.loops[j]][layer].uv;
    if area == 0. {
        return uv(i);
    }
    uv(i) + (uv(a) - uv(i)) * d.cross(v).dot(n) / area + (uv(b) - uv(i)) * u.cross(d).dot(n) / area
}
fn bevel_face(
    m: &mut BMesh,
    source: usize,
    corners: &[(usize, usize)],
    material: i32,
) -> Result<usize> {
    let verts: Vec<_> = corners.iter().map(|c| c.1).collect();
    let f = m.faces_mut().new(&verts)?;
    copy_face(m, source, f);
    if material >= 0 {
        m.faces[f].material_index = material as usize
    }
    for layer in 0..m.loops.layers.uv.len() {
        for (&l, &(old, new)) in m.faces[f].loops.iter().zip(corners) {
            let uv = corner_uv(m, source, old, new, layer);
            m.loops[l][layer].uv = uv;
        }
    }
    Ok(f)
}

pub fn bevel(m: &mut BMesh, args: BevelArgs) -> Result<BevelResult> {
    let mut result = BevelResult::default();
    if args.geom.is_empty() || args.offset == 0. {
        return Ok(result);
    }
    if args.affect != "EDGES"
        || args.offset_type != "OFFSET"
        || args.segments == 0
        || args.segments > 1000
        || args.profile != 0.5
        || !args.offset.is_finite()
        || args.offset < 0.
        || args.material < -1
    {
        return Err(
            "supported bevel uses EDGES, OFFSET, circular profile, and 1..1000 segments".into(),
        );
    }
    let selection: HashSet<_> = args.geom.iter().copied().collect();
    if selection.len() != args.geom.len() {
        return Err("duplicate bevel edge".into());
    }
    let mut cuts = BTreeMap::<usize, Cut>::new();
    let mut affected = std::collections::BTreeSet::new();
    let mut limit = f32::INFINITY;
    for &e in &args.geom {
        if !m.edges.contains(e) || !m.edges[e].is_contiguous(m) {
            return Err("bevel requires contiguous manifold edges".into());
        }
        for v in m.edges[e].verts {
            if cuts.contains_key(&v) {
                continue;
            }
            cuts.insert(v, cut_at(m, v, &selection, args.segments, &mut limit)?);
            affected.extend(m.verts[v].link_faces.iter().copied());
        }
    }
    if args.offset >= limit {
        return Err("unsupported intersecting bevel or overlap clamp".into());
    }
    let n = args.segments;
    for (&v, cut) in &mut cuts {
        let origin = m.verts[v].co;
        for &offset in &cut.offsets {
            let p = origin + args.offset * offset;
            let id = m.verts.new(p);
            cut.vertices.push(id);
            result.verts.push(id);
        }
    }
    for (&v, cut) in &cuts {
        for (source, patch) in &cut.patches {
            let corners: Vec<_> = patch.iter().map(|&i| (v, cut.vertices[i])).collect();
            result
                .faces
                .push(bevel_face(m, *source, &corners, args.material)?);
        }
    }
    for &e in &args.geom {
        let [a, b] = m.edges[e].verts;
        let f = m.edges[e].link_faces[0];
        let g = m.edges[e].link_faces[1];
        let i = m.faces[f].edges.iter().position(|&id| id == e).unwrap();
        let (a, b) = if m.faces[f].verts[i] == a {
            (a, b)
        } else {
            (b, a)
        };
        let side = |v: usize, j: usize| {
            let cut = &cuts[&v];
            (v, cut.sample(f, g, j, n))
        };
        for j in 0..n {
            let corners = [side(b, j), side(a, j), side(a, j + 1), side(b, j + 1)];
            let source = if 2 * j + 1 < n { f } else { g };
            let id = bevel_face(m, source, &corners, args.material)?;
            result.faces.push(id);
        }
    }
    let mut created_edges = std::collections::BTreeSet::new();
    for &f in &result.faces {
        created_edges.extend(m.faces[f].edges.iter().copied());
    }
    result.edges = created_edges.into_iter().collect();
    for &f in &affected {
        let old = &m.faces[f].verts;
        let mut corners = Vec::new();
        for (i, &v) in old.iter().enumerate() {
            if let Some(cut) = cuts.get(&v) {
                if let Some(&side) = cut.ends.get(&f) {
                    corners.push((v, cut.vertices[side]));
                } else {
                    let prev = m.faces[f].edges[(i + old.len() - 1) % old.len()];
                    let neighbor = m.edges[prev]
                        .link_faces
                        .iter()
                        .copied()
                        .find(|&k| k != f)
                        .unwrap();
                    let reverse = cut.ends[&neighbor] != 0;
                    corners.extend(
                        (0..=n).map(|k| (v, cut.vertices[if reverse { n - k } else { k }])),
                    );
                }
            } else {
                corners.push((v, v))
            }
        }
        let id = bevel_face(m, f, &corners, -1)?;
        for (j, &(v, _)) in corners.iter().enumerate() {
            let next = corners[(j + 1) % corners.len()].0;
            if v != next {
                let e = m.edges.get([v, next]).unwrap();
                let replacement = m.faces[id].edges[j];
                copy_edge(m, e, replacement);
            }
        }
    }
    for &v in cuts.keys() {
        m.verts_mut().remove(v)?;
    }
    m.normal_update();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    // Blender 5.3.1 (6dba84d904e6). FNV-1a of every endpoint and corner ID
    // after verts.index_update(). Ordering and winding both affect these.
    #[test]
    fn ico_topology_and_uv_oracle() -> Result<()> {
        fn digest(input: impl Iterator<Item = usize>) -> u64 {
            input.fold(14695981039346656037, |h, v| {
                (h ^ v as u64).wrapping_mul(1099511628211)
            })
        }
        for (subdivisions, edges, faces, weighted_uv) in [
            (
                1,
                5099818174624040483,
                4773320461304104711,
                193.6365417689085,
            ),
            (
                2,
                9537637850646560223,
                10533275588696674153,
                2670.2751311957836,
            ),
            (
                3,
                7717502505788557843,
                14630715552740236521,
                39618.17192198336,
            ),
            (
                4,
                8229979800936568027,
                16596513364445518709,
                621336.9834947959,
            ),
        ] {
            let mut m = BMesh::default();
            let layer = m.loops.layers.uv.verify();
            create_icosphere(
                &mut m,
                CreateIcosphereArgs {
                    subdivisions,
                    radius: 1.,
                    calc_uvs: true,
                    ..Default::default()
                },
            )?;
            assert_eq!(digest(m.edges.iter().flat_map(|e| e.verts)), edges);
            assert_eq!(
                digest(m.faces.iter().flat_map(|f| f.verts.iter().copied())),
                faces
            );
            let sum: f64 = m
                .loops
                .iter()
                .map(|l| (l.vert + 1) as f64 * l[layer].uv.x as f64)
                .sum();
            assert!((sum / weighted_uv - 1.).abs() < 1e-6);
        }
        Ok(())
    }

    #[test]
    fn duplicate_expands_only_returned_geometry() -> Result<()> {
        let mut m = BMesh::default();
        let uv = m.loops.layers.uv.verify();
        for p in [
            Vec3::ZERO,
            Vec3::X,
            Vec3::X + Vec3::Y,
            Vec3::Y,
            3. * (Vec3::X + Vec3::Y),
        ] {
            m.verts.new(p);
        }
        let f = m.faces_mut().new(&[0, 1, 2])?;
        m.faces_mut().new(&[0, 2, 3])?;
        m.faces[f].material_index = 7;
        m.loops[1][uv].uv = Vec2::Y;
        let r = duplicate(
            &mut m,
            DuplicateArgs {
                geom: Geometry {
                    faces: vec![f],
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        assert!(r.geom_orig.verts.is_empty());
        assert_eq!(r.geom.verts, [5, 6, 7]);
        assert_eq!(r.boundary_map.len(), 3);
        assert_eq!(r.face_map[&r.face_map[&f]], f);
        assert_eq!(m.faces[2].material_index, 7);
        assert_eq!(m.loops[m.faces[2].loops[1]][uv].uv, Vec2::Y);
        Ok(())
    }
}
