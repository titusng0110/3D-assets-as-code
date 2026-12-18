// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Static mesh filling and triangulation. Based on Blender 6dba84d904e6
//! bmo_poke.cc, bmesh_polygon.cc and polyfill_2d_beautify.cc.
use super::{
    extrude::{FaceResult, interpolate, set_uv, uv},
    ops::Geometry,
    types::BMesh,
};
use crate::{Result, mathutils::geometry::triangulate_polygon};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Default)]
pub struct BridgeLoopsArgs {
    pub edges: Vec<usize>,
    pub use_pairs: bool,
    pub use_cyclic: bool,
    pub use_merge: bool,
    pub merge_factor: f32,
    pub twist_offset: i32,
}
#[derive(Default, Debug)]
pub struct BridgeLoopsResult {
    pub faces: Vec<usize>,
    pub edges: Vec<usize>,
}
#[derive(Default)]
pub struct EdgeloopFillArgs {
    pub edges: Vec<usize>,
    pub mat_nr: usize,
    pub use_smooth: bool,
}
#[derive(Default)]
pub struct HolesFillArgs {
    pub edges: Vec<usize>,
    pub sides: usize,
}
#[derive(Default)]
pub struct TriangleFillArgs {
    pub use_beauty: bool,
    pub use_dissolve: bool,
    pub edges: Vec<usize>,
    pub normal: Vec3,
}
#[derive(Default, Debug)]
pub struct FillResult {
    pub geom: Geometry,
}
#[derive(Default)]
pub struct GridFillArgs {
    pub edges: Vec<usize>,
    pub mat_nr: usize,
    pub use_smooth: bool,
    pub use_interp_simple: bool,
}
pub struct TriangulateArgs<'a> {
    pub faces: Vec<usize>,
    pub quad_method: &'a str,
    pub ngon_method: &'a str,
}
impl Default for TriangulateArgs<'_> {
    fn default() -> Self {
        Self {
            faces: vec![],
            quad_method: "BEAUTY",
            ngon_method: "BEAUTY",
        }
    }
}
#[derive(Default, Debug)]
pub struct TriangulateResult {
    pub edges: Vec<usize>,
    pub faces: Vec<usize>,
    pub face_map: BTreeMap<usize, usize>,
    pub face_map_double: BTreeMap<usize, usize>,
}
pub struct PokeArgs<'a> {
    pub faces: Vec<usize>,
    pub offset: f32,
    pub center_mode: &'a str,
    pub use_relative_offset: bool,
}
impl Default for PokeArgs<'_> {
    fn default() -> Self {
        Self {
            faces: vec![],
            offset: 0.,
            center_mode: "MEAN_WEIGHTED",
            use_relative_offset: false,
        }
    }
}
#[derive(Default, Debug)]
pub struct PokeResult {
    pub verts: Vec<usize>,
    pub faces: Vec<usize>,
}
pub struct BeautifyFillArgs<'a> {
    pub faces: Vec<usize>,
    pub edges: Vec<usize>,
    pub use_restrict_tag: bool,
    pub method: &'a str,
}
impl Default for BeautifyFillArgs<'_> {
    fn default() -> Self {
        Self {
            faces: vec![],
            edges: vec![],
            use_restrict_tag: false,
            method: "AREA",
        }
    }
}

fn faces(m: &BMesh, input: &[usize]) -> Result<()> {
    if input.iter().any(|&f| !m.faces.contains(f))
        || input.iter().collect::<BTreeSet<_>>().len() != input.len()
    {
        return Err("Invalid or duplicate face".into());
    }
    Ok(())
}

pub fn poke(m: &mut BMesh, args: PokeArgs<'_>) -> Result<PokeResult> {
    faces(m, &args.faces)?;
    if !args.offset.is_finite() {
        return Err("Nonfinite poke offset".into());
    }
    m.normal_update();
    let mut out = PokeResult::default();
    for f in args.faces {
        let source = m.faces[f].clone();
        let center = match args.center_mode {
            "BOUNDS" => source.calc_center_bounds(m),
            "MEAN" => source.calc_center_median(m),
            "MEAN_WEIGHTED" => source.calc_center_median_weighted(m),
            _ => return Err("Invalid poke center mode".into()),
        };
        let n = source.verts.len();
        let factor = if args.use_relative_offset {
            source
                .verts
                .iter()
                .map(|&v| m.verts[v].co.distance(center))
                .sum::<f32>()
                / n as f32
        } else {
            1.
        };
        let center_uv = interpolate(m, f, center);
        let mid = m.verts.new(center + source.normal * args.offset * factor);
        m.verts[mid].normal = source.normal;
        out.verts.push(mid);
        for i in 0..n {
            let j = (i + 1) % n;
            let id = m
                .faces_mut()
                .new(&[source.verts[i], source.verts[j], mid])?;
            m.faces[id].material_index = source.material_index;
            m.faces[id].smooth = source.smooth;
            let a = uv(m, source.loops[i]);
            let b = uv(m, source.loops[j]);
            for (k, value) in [&a, &b, &center_uv].into_iter().enumerate() {
                set_uv(m, m.faces[id].loops[k], value)
            }
            out.faces.push(id);
        }
        m.faces_mut().remove(f)?;
    }
    Ok(out)
}

// Sum of doubled triangle area divided by perimeter. Invalid flips score
// below all valid ones, including candidates on the other side of a reflex tip.
fn quality([a, b, c, d]: [Vec3; 4]) -> f32 {
    let one = (b - a).cross(c - a);
    let two = (c - a).cross(d - a);
    if one.dot(two) <= 0. {
        return f32::NEG_INFINITY;
    }
    one.length() / (a.distance(b) + b.distance(c) + c.distance(a))
        + two.length() / (a.distance(c) + c.distance(d) + d.distance(a))
}
fn improvement([a, b, c, d]: [Vec3; 4]) -> f32 {
    quality([b, c, d, a]) - quality([a, b, c, d])
}

fn beauty(poly: &[Vec3], tris: &mut [[usize; 3]]) {
    // A flip strictly raises total quality. Rebuild the diagonal adjacency
    // only for small authored n-gons, never during derived triangulation.
    loop {
        let mut directed = BTreeMap::new();
        let mut best = None;
        let mut gain = 1e-6;
        for (i, &t) in tris.iter().enumerate() {
            for k in 0..3 {
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                if let Some(&(j, d)) = directed.get(&(a, c)) {
                    let delta = improvement([a, b, c, d].map(|v| poly[v]));
                    if delta > gain {
                        best = Some((i, j, [b, c, d], [d, a, b]));
                        gain = delta;
                    }
                }
                directed.insert((c, a), (i, b));
            }
        }
        let Some((i, j, a, b)) = best else { break };
        tris[i] = a;
        tris[j] = b;
    }
}

fn triangles(p: &[Vec3], quad: &str, ngon: &str) -> Result<Vec<[usize; 3]>> {
    if p.len() == 4 {
        let [a, b, c, d] = [p[0], p[1], p[2], p[3]];
        let first = match quad {
            "FIXED" => true,
            "ALTERNATE" => false,
            "SHORT_EDGE" => a.distance_squared(c) < b.distance_squared(d),
            "LONG_EDGE" => a.distance_squared(c) > b.distance_squared(d),
            "BEAUTY" => quality([a, b, c, d]) > quality([b, c, d, a]),
            _ => return Err("Unknown quad triangulation method".into()),
        };
        return Ok(if first {
            vec![[0, 1, 2], [0, 2, 3]]
        } else {
            vec![[1, 2, 3], [1, 3, 0]]
        });
    }
    let mut tris = triangulate_polygon(p)?;
    if ngon == "BEAUTY" {
        beauty(p, &mut tris)
    }
    Ok(tris)
}

pub fn triangulate(m: &mut BMesh, args: TriangulateArgs<'_>) -> Result<TriangulateResult> {
    faces(m, &args.faces)?;
    if !matches!(
        args.quad_method,
        "FIXED" | "ALTERNATE" | "SHORT_EDGE" | "LONG_EDGE" | "BEAUTY"
    ) || !matches!(args.ngon_method, "EAR_CLIP" | "BEAUTY")
    {
        return Err("Unknown triangulation method".into());
    }
    let mut out = TriangulateResult::default();
    let first_edge = m.edges.capacity_slots();
    for f in args.faces {
        let source = m.faces[f].clone();
        if source.verts.len() == 3 {
            out.faces.push(f);
            continue;
        }
        let points = source
            .verts
            .iter()
            .map(|&v| m.verts[v].co)
            .collect::<Vec<_>>();
        let tris = triangles(&points, args.quad_method, args.ngon_method)?;
        let attrs = source.loops.iter().map(|&l| uv(m, l)).collect::<Vec<_>>();
        if tris
            .iter()
            .any(|t| m.faces.get(&t.map(|i| source.verts[i])).is_some())
        {
            return Err("Triangulation into an existing duplicate face is unsupported".into());
        }
        for (j, &tri) in tris.iter().enumerate() {
            let verts = tri.map(|i| source.verts[i]);
            // Blender swaps the final triangle back into the original face.
            let id = if j + 1 == tris.len() {
                m.replace_face(f, &verts)?;
                f
            } else {
                m.faces_mut().new(&verts)?
            };
            m.faces[id].material_index = source.material_index;
            m.faces[id].smooth = source.smooth;
            for (k, i) in tri.into_iter().enumerate() {
                set_uv(m, m.faces[id].loops[k], &attrs[i])
            }
            out.faces.push(id);
            out.face_map.insert(id, f);
        }
    }
    out.edges.extend(first_edge..m.edges.capacity_slots());
    out.faces.sort_unstable();
    m.normal_update();
    Ok(out)
}

pub fn beautify_fill(m: &mut BMesh, args: BeautifyFillArgs<'_>) -> Result<FillResult> {
    faces(m, &args.faces)?;
    if args.method != "AREA" || args.use_restrict_tag {
        return Err("Only unrestricted AREA beautification is supported".into());
    }
    let mut output = FillResult::default();
    let mut selected = args.faces.iter().copied().collect::<BTreeSet<_>>();
    let mut edges = args.edges;
    if edges.iter().any(|&e| !m.edges.contains(e)) {
        return Err("Invalid edge".into());
    }
    let mut changed = BTreeSet::new();
    loop {
        let mut best = None;
        let mut gain = 1e-6;
        for (idx, &edge) in edges.iter().enumerate() {
            let [a, b] = m.edges[edge].link_faces[..] else {
                continue;
            };
            if !selected.contains(&a)
                || !selected.contains(&b)
                || m.faces[a].verts.len() != 3
                || m.faces[b].verts.len() != 3
            {
                continue;
            }
            let [i, j] = m.edges[edge].verts;
            let other = |f: usize| {
                *m.faces[f]
                    .verts
                    .iter()
                    .find(|&&v| v != i && v != j)
                    .unwrap()
            };
            let (k, l) = (other(a), other(b));
            if m.edges.get([k, l]).is_some() {
                continue;
            }
            let delta = improvement([i, k, j, l].map(|v| m.verts[v].co));
            if delta > gain {
                best = Some((idx, edge, a, b));
                gain = delta
            }
        }
        let Some((idx, edge, a, b)) = best else { break };
        let Some(replacement) = super::utils::edge_rotate(m, edge, false)? else {
            break;
        };
        edges[idx] = replacement;
        changed.remove(&edge);
        changed.insert(replacement);
        selected.remove(&a);
        selected.remove(&b);
        selected.extend(m.edges[replacement].link_faces.iter().copied());
    }
    output.geom.faces = changed
        .iter()
        .flat_map(|&e| m.edges[e].link_faces.iter().copied())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    output.geom.edges = changed.into_iter().collect();
    Ok(output)
}

struct Path {
    verts: Vec<usize>,
    closed: bool,
}

/// Collect non-branching paths and cycles from a selected edge graph.
fn paths(m: &BMesh, edges: &[usize]) -> Result<Vec<Path>> {
    let mut adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut pending = edges.iter().copied().collect::<BTreeSet<_>>();
    for &e in &pending {
        if !m.edges.contains(e) {
            return Err("Invalid fill edge".into());
        }
        for v in m.edges[e].verts {
            adj.entry(v).or_default().push(e)
        }
    }
    if adj.values().any(|es| es.len() > 2) {
        return Err("Branching edge loops are unsupported".into());
    }
    let mut result = Vec::new();
    while let Some(&first) = pending.first() {
        let start = adj
            .iter()
            .find(|(_, es)| es.len() == 1 && pending.contains(&es[0]))
            .map(|(&v, _)| v)
            .unwrap_or(m.edges[first].verts[0]);
        let mut verts = vec![start];
        let mut v = start;
        while let Some(&e) = adj[&v].iter().find(|e| pending.contains(e)) {
            pending.remove(&e);
            v = m.edges[e].other_vert(v).unwrap();
            if v == start {
                break;
            }
            verts.push(v);
        }
        result.push(Path {
            verts,
            closed: v == start,
        });
    }
    Ok(result)
}

fn boundary_orientation(m: &BMesh, verts: &[usize]) -> Option<bool> {
    for i in 0..verts.len() {
        let a = verts[i];
        let b = verts[(i + 1) % verts.len()];
        let e = m.edges.get([a, b])?;
        if let [l] = m.edges[e].link_loops[..] {
            return Some(m.loops[l].vert == a);
        }
    }
    None
}

pub fn edgeloop_fill(m: &mut BMesh, args: EdgeloopFillArgs) -> Result<FaceResult> {
    let mut out = FaceResult::default();
    for mut path in paths(m, &args.edges)? {
        if !path.closed || m.faces.get(&path.verts).is_some() {
            continue;
        }
        if boundary_orientation(m, &path.verts) == Some(true) {
            path.verts[1..].reverse()
        }
        path.verts.rotate_right(1);
        let f = m.faces_mut().new(&path.verts)?;
        m.faces[f].material_index = args.mat_nr;
        m.faces[f].smooth = args.use_smooth;
        out.faces.push(f);
    }
    Ok(out)
}

pub fn holes_fill(m: &mut BMesh, args: HolesFillArgs) -> Result<FaceResult> {
    let mut out = FaceResult::default();
    for mut path in paths(m, &args.edges)? {
        if !path.closed
            || args.sides != 0 && path.verts.len() > args.sides
            || m.faces.get(&path.verts).is_some()
        {
            continue;
        }
        if boundary_orientation(m, &path.verts).unwrap_or(true) {
            path.verts[1..].reverse()
        }
        let reference = path
            .verts
            .iter()
            .find_map(|&v| m.verts[v].link_faces.first().copied());
        let attrs = path
            .verts
            .iter()
            .map(|&v| m.verts[v].link_loops.first().map(|&l| uv(m, l)))
            .collect::<Vec<_>>();
        let f = m.faces_mut().new(&path.verts)?;
        if let Some(src) = reference {
            m.faces[f].material_index = m.faces[src].material_index;
            m.faces[f].smooth = m.faces[src].smooth;
            for (i, attr) in attrs.iter().enumerate() {
                if let Some(values) = attr {
                    set_uv(m, m.faces[f].loops[i], values)
                }
            }
        }
        out.faces.push(f);
    }
    m.normal_update();
    Ok(out)
}

pub fn triangle_fill(m: &mut BMesh, args: TriangleFillArgs) -> Result<FillResult> {
    let mut output = FillResult::default();
    if !args.normal.is_finite() {
        return Err("Invalid fill normal".into());
    }
    let mut rings = paths(m, &args.edges)?;
    rings.retain(|p| p.closed);
    if rings.is_empty() {
        return Ok(output);
    }
    if rings.len() > 1 || rings[0].verts.len() > 4 {
        return Err("Scan fill currently supports a single triangle or quad loop".into());
    }
    let mut vs = rings.pop().unwrap().verts;
    let old = m.edges.capacity_slots();
    let normal = |v: &[usize]| {
        (m.verts[v[1]].co - m.verts[v[0]].co).cross(m.verts[v[2]].co - m.verts[v[0]].co)
    };
    let n = normal(&vs);
    if n == Vec3::ZERO {
        return Err("Degenerate scan fill".into());
    }
    if args.normal == Vec3::ZERO && boundary_orientation(m, &vs) == Some(true)
        || args.normal.dot(n) < 0.
    {
        vs[1..].reverse()
    }
    let start = vs
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            let (a, b) = (m.verts[**a].co, m.verts[**b].co);
            a.x.total_cmp(&b.x).then_with(|| b.y.total_cmp(&a.y))
        })
        .unwrap()
        .0;
    vs.rotate_left(start);
    if args.use_dissolve && vs.len() == 4 {
        vs.rotate_left(2);
        let id = m.faces_mut().new(&vs)?;
        output.geom.faces.push(id);
    } else {
        let points = vs.iter().map(|&v| m.verts[v].co).collect::<Vec<_>>();
        let mut tris = triangulate_polygon(&points)?;
        if args.use_beauty {
            beauty(&points, &mut tris)
        }
        for tri in tris {
            let id = m.faces_mut().new(&tri.map(|k| vs[k]))?;
            output.geom.faces.push(id);
        }
    }
    output.geom.edges.extend(old..m.edges.capacity_slots());
    m.normal_update();
    Ok(output)
}

fn match_path(m: &BMesh, a: &Path, b: &Path) -> Result<Vec<usize>> {
    let n = a.verts.len();
    if b.verts.len() != n || a.closed != b.closed {
        return Err("Expected two paths of equal length and closure".into());
    }
    let mut best = vec![];
    let mut score = f32::INFINITY;
    for reverse in [false, true] {
        let mut vs = b.verts.clone();
        if reverse {
            vs.reverse()
        }
        for _ in 0..if a.closed { n } else { 1 } {
            let cost = a
                .verts
                .iter()
                .zip(&vs)
                .map(|(&i, &j)| m.verts[i].co.distance_squared(m.verts[j].co))
                .sum::<f32>();
            if cost < score {
                score = cost;
                best = vs.clone();
            }
            vs.rotate_left(1);
        }
    }
    if best.is_empty() {
        return Err("Invalid path positions".into());
    }
    Ok(best)
}

pub fn bridge_loops(m: &mut BMesh, args: BridgeLoopsArgs) -> Result<BridgeLoopsResult> {
    if args.use_merge || args.use_cyclic || args.twist_offset != 0 {
        return Err("Bridge merge, cyclic and twist options are unsupported".into());
    }
    let paths = paths(m, &args.edges)?;
    if paths.len() < 2 {
        return Ok(BridgeLoopsResult::default());
    }
    if paths.len() != 2 && (!args.use_pairs || paths.len() % 2 != 0) {
        return Err("Expected a pair of edge paths".into());
    }
    let mut output = BridgeLoopsResult::default();
    let mut links = BTreeSet::new();
    for pair in paths.as_chunks::<2>().0 {
        let a = &pair[0].verts;
        let b = match_path(m, &pair[0], &pair[1])?;
        let n = a.len();
        let end = if pair[0].closed { n } else { n - 1 };
        let reverse = boundary_orientation(m, a) == Some(true);
        for step in (0..end).rev() {
            let (i, j) = ((step + 1) % n, step);
            let mut vs = [b[i], b[j], a[j], a[i]];
            if reverse {
                vs.reverse()
            }
            let attrs = vs.map(|v| m.verts[v].link_loops.first().map(|&l| uv(m, l)));
            let source = vs
                .iter()
                .find_map(|&v| m.verts[v].link_faces.first().copied());
            let f = m.faces_mut().new(&vs)?;
            if let Some(src) = source {
                m.faces[f].material_index = m.faces[src].material_index;
                m.faces[f].smooth = m.faces[src].smooth;
                for (k, attr) in attrs.iter().enumerate() {
                    if let Some(values) = attr {
                        set_uv(m, m.faces[f].loops[k], values)
                    }
                }
            }
            output.faces.push(f);
            for k in [i, j] {
                links.insert(m.edges.get([a[k], b[k]]).unwrap());
            }
        }
    }
    output.edges = links.into_iter().collect();
    m.normal_update();
    Ok(output)
}

fn rail(m: &BMesh, start: usize, end: usize, blocked: &BTreeSet<usize>) -> Option<Vec<usize>> {
    let mut queue = VecDeque::from([start]);
    let mut prev = BTreeMap::from([(start, start)]);
    while let Some(v) = queue.pop_front() {
        if v == end {
            let mut path = vec![end];
            let mut p = v;
            while p != start {
                p = prev[&p];
                path.push(p)
            }
            path.reverse();
            return Some(path);
        }
        for &e in &m.verts[v].link_edges {
            let next = m.edges[e].other_vert(v)?;
            if !prev.contains_key(&next) && (!blocked.contains(&next) || next == end) {
                prev.insert(next, v);
                queue.push_back(next);
            }
        }
    }
    None
}

pub fn grid_fill(m: &mut BMesh, args: GridFillArgs) -> Result<FaceResult> {
    let mut result = FaceResult::default();
    let paths = paths(m, &args.edges)?;
    if paths.len() != 2 || paths.iter().any(|p| p.closed) {
        return Ok(result);
    }
    let a = &paths[0].verts;
    let mut b = match_path(m, &paths[0], &paths[1])?;
    let blocked = a.iter().chain(&b).copied().collect::<BTreeSet<_>>();
    let n = a.len() - 1;
    let Some((left, right)) = (0..2).find_map(|k| {
        if k == 1 {
            b.reverse()
        }
        Some((
            rail(m, a[0], b[0], &blocked)?,
            rail(m, a[n], b[n], &blocked)?,
        ))
    }) else {
        return Ok(result);
    };
    if left.len() != right.len() {
        return Err("Grid rails must have equal lengths".into());
    }
    let h = left.len() - 1;
    let co = |v| m.verts[v].co;
    if !args.use_interp_simple {
        for line in [a, &b, &left, &right] {
            let start = co(line[0]);
            let end = co(*line.last().unwrap());
            if line.iter().enumerate().any(|(i, &v)| {
                co(v).distance(start.lerp(end, i as f32 / (line.len() - 1) as f32)) > 1e-5
            }) {
                return Err("Curved grid boundaries require use_interp_simple".into());
            }
        }
    }
    let mut grid = vec![vec![0; h + 1]; n + 1];
    grid[0].copy_from_slice(&left);
    grid[n].copy_from_slice(&right);
    for x in (1..n).rev() {
        grid[x][0] = a[x];
        grid[x][h] = b[x];
        let u = x as f32 / n as f32;
        let bottom = m.verts[a[0]].co.lerp(m.verts[a[n]].co, u);
        let top = m.verts[b[0]].co.lerp(m.verts[b[n]].co, u);
        for y in 1..h {
            let v = y as f32 / h as f32;
            let p = m.verts[a[x]].co.lerp(m.verts[b[x]].co, v);
            let q = m.verts[left[y]].co.lerp(m.verts[right[y]].co, u);
            grid[x][y] = m.verts.new(p + q - bottom.lerp(top, v));
        }
    }
    for x in (0..n).rev() {
        for y in 0..h {
            let id = m.faces_mut().new(&[
                grid[x][y],
                grid[x][y + 1],
                grid[x + 1][y + 1],
                grid[x + 1][y],
            ])?;
            m.faces[id].material_index = args.mat_nr;
            m.faces[id].smooth = args.use_smooth;
            result.faces.push(id);
        }
    }
    m.normal_update();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ring(m: &mut BMesh, z: f32) -> Vec<usize> {
        let vs =
            [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y].map(|p| m.verts.new(p + z * Vec3::Z));
        (0..4)
            .map(|i| m.edges_mut().new([vs[i], vs[(i + 1) % 4]]).unwrap())
            .collect()
    }
    fn square() -> BMesh {
        let mut m = BMesh::default();
        ring(&mut m, 0.);
        let f = m.faces_mut().new(&[0, 1, 2, 3]).unwrap();
        m.faces[f].material_index = 4;
        let layer = m.loops.layers.uv.verify();
        for i in 0..4 {
            m.loops[i][layer].uv = m.verts[i].co.truncate()
        }
        m.normal_update();
        m
    }
    #[test]
    fn projected_vs_destructive_triangulation() -> Result<()> {
        let mut m = square();
        assert_eq!(m.calc_loop_triangles()?.len(), 2);
        assert_eq!(m.faces.len(), 1);
        let out = triangulate(
            &mut m,
            TriangulateArgs {
                faces: vec![0],
                ..Default::default()
            },
        )?;
        assert_eq!(out.faces, [0, 1]);
        assert_eq!(out.edges, [4]);
        assert_eq!(out.face_map, BTreeMap::from([(0, 0), (1, 0)]));
        assert_eq!(m.faces[0].verts, [1, 3, 0]);
        assert_eq!(m.faces[1].verts, [1, 2, 3]);
        assert!(m.faces.iter().all(|f| f.material_index == 4));
        for l in m.loops.iter() {
            assert_eq!(l[0].uv, m.verts[l.vert].co.truncate())
        }
        Ok(())
    }
    #[test]
    fn beauty_and_ear_clip_preserve_polygon_area() -> Result<()> {
        for method in ["BEAUTY", "EAR_CLIP"] {
            let mut m = BMesh::default();
            ring(&mut m, 0.);
            m.edges_mut().remove(3)?;
            m.verts.new(Vec3::new(-1., 0.5, 0.));
            m.faces_mut().new(&[0, 1, 2, 3, 4])?;
            let out = triangulate(
                &mut m,
                TriangulateArgs {
                    faces: vec![0],
                    ngon_method: method,
                    ..Default::default()
                },
            )?;
            assert_eq!(out.faces, [0, 1, 2]);
            assert_eq!(out.edges.len(), 2);
            assert!((m.faces.iter().map(|f| f.calc_area(&m)).sum::<f32>() - 1.5).abs() < 1e-6);
            if method == "BEAUTY" {
                assert!(m.edges.get([0, 3]).is_some())
            } else {
                assert_eq!(m.faces[0].verts, [1, 3, 4])
            }
        }
        Ok(())
    }
    #[test]
    fn poke_replaces_face_and_interpolates_center_uv() -> Result<()> {
        let mut m = square();
        let out = poke(
            &mut m,
            PokeArgs {
                faces: vec![0],
                offset: 0.25,
                ..Default::default()
            },
        )?;
        assert!(!m.faces.contains(0));
        assert_eq!(out.faces.len(), 4);
        assert_eq!(out.verts, [4]);
        assert_eq!(m.verts[4].co, Vec3::new(0.5, 0.5, 0.25));
        for f in m.faces.iter() {
            assert_eq!(m.loops[f.loops[2]][0].uv, glam::Vec2::splat(0.5));
            assert_eq!(f.material_index, 4)
        }
        Ok(())
    }
    #[test]
    fn fill_modes_match_blender_wire_square() -> Result<()> {
        let mut m = BMesh::default();
        let edges = ring(&mut m, 0.);
        let mut a = m.copy();
        let mut b = m.copy();
        let out = edgeloop_fill(
            &mut m,
            EdgeloopFillArgs {
                edges: edges.clone(),
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[out.faces[0]].verts, [3, 0, 1, 2]);
        let out = holes_fill(
            &mut a,
            HolesFillArgs {
                edges: edges.clone(),
                ..Default::default()
            },
        )?;
        assert_eq!(a.faces[out.faces[0]].verts, [0, 3, 2, 1]);
        let out = triangle_fill(
            &mut b,
            TriangleFillArgs {
                edges,
                ..Default::default()
            },
        )?;
        assert_eq!(out.geom.edges, [4]);
        assert_eq!(b.faces[0].verts, [1, 2, 3]);
        assert_eq!(b.faces[1].verts, [1, 3, 0]);
        Ok(())
    }
    #[test]
    fn bridge_two_square_loops() -> Result<()> {
        let mut m = BMesh::default();
        let mut edges = ring(&mut m, 0.);
        edges.extend(ring(&mut m, 1.));
        let out = bridge_loops(
            &mut m,
            BridgeLoopsArgs {
                edges,
                ..Default::default()
            },
        )?;
        assert_eq!(out.faces.len(), 4);
        assert_eq!(out.edges.len(), 4);
        assert_eq!(m.faces[0].verts, [4, 7, 3, 0]);
        assert_eq!(m.faces[3].verts, [5, 4, 0, 1]);
        Ok(())
    }
    #[test]
    fn grid_uses_existing_rails() -> Result<()> {
        let mut m = BMesh::default();
        for j in 0..3 {
            for i in 0..3 {
                m.verts.new(Vec3::new(i as f32, j as f32, 0.));
            }
        }
        for pair in [
            [0, 1],
            [1, 2],
            [6, 7],
            [7, 8],
            [0, 3],
            [2, 5],
            [3, 6],
            [5, 8],
        ] {
            m.edges_mut().new(pair)?;
        }
        let out = grid_fill(
            &mut m,
            GridFillArgs {
                edges: vec![0, 1, 2, 3],
                ..Default::default()
            },
        )?;
        assert_eq!(m.verts[9].co, Vec3::new(1., 1., 0.));
        assert_eq!(out.faces.len(), 4);
        assert_eq!(m.faces[0].verts, [1, 9, 5, 2]);
        assert_eq!(m.faces[3].verts, [3, 6, 7, 9]);
        Ok(())
    }
}
