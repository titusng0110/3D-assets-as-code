// SPDX-FileCopyrightText: 2007, 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust adaptation of bmo_removedoubles.cc, BLI_kdtree.hh,
//! bmo_dissolve.cc, bmo_join_triangles.cc, bmesh_walkers_impl.cc and
//! bmesh_delete.cc from Blender 6dba84d904e6.

use super::{ops::Geometry, types::BMesh};
use crate::Result;
use glam::{Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Default)]
pub struct FindDoublesArgs {
    pub verts: Vec<usize>,
    pub keep_verts: Vec<usize>,
    pub use_connected: bool,
    pub dist: f32,
}
#[derive(Default, Debug)]
pub struct FindDoublesResult {
    pub targetmap: BTreeMap<usize, usize>,
}
#[derive(Default)]
pub struct RemoveDoublesArgs {
    pub verts: Vec<usize>,
    pub use_connected: bool,
    pub dist: f32,
}
#[derive(Default)]
pub struct WeldVertsArgs {
    pub targetmap: BTreeMap<usize, usize>,
    pub use_centroid: bool,
    pub average_vert_data: bool,
}
#[derive(Default)]
pub struct PointmergeArgs {
    pub verts: Vec<usize>,
    pub merge_co: Vec3,
    pub vert_target: Option<usize>,
}
#[derive(Default)]
pub struct CollapseArgs {
    pub edges: Vec<usize>,
    pub uvs: bool,
}
pub struct DeleteArgs<'a> {
    pub geom: Geometry,
    pub context: &'a str,
}
impl Default for DeleteArgs<'_> {
    fn default() -> Self {
        Self {
            geom: Geometry::default(),
            context: "VERTS",
        }
    }
}

// Duplicate clusters depend on the physical node order, including ties.
// This in-place KD partition mirrors the pivot and axis order in BLI_kdtree.
fn partition(nodes: &mut [usize], coords: &[Vec3], axis: usize) {
    if nodes.len() < 2 {
        return;
    }
    let mid = nodes.len() / 2;
    let (mut lo, mut hi) = (0, nodes.len() - 1);
    while hi > lo {
        let pivot = coords[nodes[hi]][axis];
        let (mut i, mut j) = (lo, hi - 1);
        loop {
            while coords[nodes[i]][axis] < pivot {
                i += 1;
            }
            while j > lo && coords[nodes[j]][axis] > pivot {
                j -= 1;
            }
            if i >= j {
                break;
            }
            nodes.swap(i, j);
            i += 1;
            j -= 1;
        }
        nodes.swap(i, hi);
        if i == mid {
            break;
        }
        if i > mid {
            hi = i - 1;
        } else {
            lo = i + 1;
        }
    }
    partition(&mut nodes[..mid], coords, (axis + 1) % 3);
    partition(&mut nodes[mid + 1..], coords, (axis + 1) % 3);
}

fn nearby(
    nodes: &[usize],
    coords: &[Vec3],
    axis: usize,
    p: Vec3,
    dist: f32,
    visit: &mut impl FnMut(usize, f32),
) {
    if nodes.is_empty() {
        return;
    }
    let mid = nodes.len() / 2;
    let id = nodes[mid];
    let q = coords[id];
    let left = p[axis] - dist <= q[axis];
    let right = p[axis] + dist >= q[axis];
    if left && right {
        let d = q.distance_squared(p);
        if d <= dist * dist {
            visit(id, d);
        }
    }
    if right {
        nearby(&nodes[mid + 1..], coords, (axis + 1) % 3, p, dist, visit);
    }
    if left {
        nearby(&nodes[..mid], coords, (axis + 1) % 3, p, dist, visit);
    }
}

pub fn find_doubles(m: &BMesh, a: FindDoublesArgs) -> Result<FindDoublesResult> {
    let vertices = a.verts;
    if !a.dist.is_finite()
        || vertices
            .iter()
            .chain(&a.keep_verts)
            .any(|&v| !m.verts.contains(v) || !m.verts[v].co.is_finite())
    {
        return Err("invalid doubles input".into());
    }
    let indices: HashMap<_, _> = vertices.iter().enumerate().map(|(i, &v)| (v, i)).collect();
    if indices.len() != vertices.len() {
        return Err("expected distinct vertices".into());
    }
    let mut targets = vec![None; vertices.len()];
    for v in a.keep_verts {
        if let Some(&i) = indices.get(&v) {
            targets[i] = Some(i);
        }
    }
    let coords: Vec<_> = vertices.iter().map(|&v| m.verts[v].co).collect();
    if a.use_connected {
        // Always measure from the first point. Walk across a face as well as along edges.
        for (i, &v) in vertices.iter().enumerate() {
            if targets[i].is_some_and(|target| target != i) {
                continue;
            }
            let mut stack = vec![v];
            while let Some(current) = stack.pop() {
                let edges = m.verts[current]
                    .link_edges
                    .iter()
                    .flat_map(|&e| m.edges[e].verts);
                let faces = m.verts[current]
                    .link_faces
                    .iter()
                    .flat_map(|&f| m.faces[f].verts.iter().copied());
                for neighbor in edges.chain(faces) {
                    if neighbor == current {
                        continue;
                    }
                    if let Some(&j) = indices.get(&neighbor)
                        && targets[j].is_none()
                        && coords[j].distance_squared(coords[i]) < a.dist * a.dist
                    {
                        targets[j] = Some(i);
                        stack.push(neighbor);
                    }
                }
            }
        }
    } else if a.dist >= 0. {
        let mut nodes: Vec<_> = (0..vertices.len()).collect();
        partition(&mut nodes, &coords, 0);
        // Reserved vertices take precedence, with the lower input index breaking ties.
        let mut best = vec![(f32::INFINITY, usize::MAX); vertices.len()];
        for &i in &nodes {
            if targets[i] != Some(i) {
                continue;
            }
            nearby(&nodes, &coords, 0, coords[i], a.dist, &mut |j, d| {
                if targets[j] != Some(j) && (d, i) < best[j] {
                    targets[j] = Some(i);
                    best[j] = (d, i);
                }
            });
        }
        let mut group = Vec::new();
        for &i in &nodes {
            if targets[i].is_some() {
                continue;
            }
            group.clear();
            nearby(&nodes, &coords, 0, coords[i], a.dist, &mut |j, _| {
                if targets[j].is_none() {
                    group.push(j);
                }
            });
            if group.is_empty() {
                continue;
            }
            // Blender includes the query point once in the radius search and
            // again as the originating point, weighting the cluster centroid.
            group.push(i);
            let center = group.iter().map(|&j| coords[j]).sum::<Vec3>() / group.len() as f32;
            let mut chosen = i;
            for &j in &group {
                if (coords[j].distance_squared(center), j)
                    < (coords[chosen].distance_squared(center), chosen)
                {
                    chosen = j;
                }
            }
            for &j in &group {
                targets[j] = Some(chosen);
            }
        }
    }
    let targetmap = targets
        .into_iter()
        .enumerate()
        .filter_map(|(i, j)| j.filter(|&j| i != j).map(|j| (vertices[i], vertices[j])))
        .collect();
    Ok(FindDoublesResult { targetmap })
}

pub fn remove_doubles(m: &mut BMesh, a: RemoveDoublesArgs) -> Result<()> {
    let map = find_doubles(
        m,
        FindDoublesArgs {
            verts: a.verts,
            use_connected: a.use_connected,
            dist: a.dist,
            ..Default::default()
        },
    )?;
    weld_verts(
        m,
        WeldVertsArgs {
            targetmap: map.targetmap,
            ..Default::default()
        },
    )
}

pub fn pointmerge(m: &mut BMesh, a: PointmergeArgs) -> Result<()> {
    let Some(target) = a.vert_target.or_else(|| a.verts.first().copied()) else {
        return Ok(());
    };
    if !a.merge_co.is_finite()
        || !m.verts.contains(target)
        || a.verts.iter().any(|&v| !m.verts.contains(v))
    {
        return Err("invalid point merge".into());
    }
    if a.vert_target.is_none() {
        m.verts[target].co = a.merge_co;
    }
    let targetmap = a
        .verts
        .into_iter()
        .filter(|&v| v != target)
        .map(|v| (v, target))
        .collect();
    weld_verts(
        m,
        WeldVertsArgs {
            targetmap,
            average_vert_data: a.vert_target.is_none(),
            ..Default::default()
        },
    )
}

// A corner owns the attributes of its outgoing edge. Discarding collapsed
// edges therefore retains the UV of the last corner of each merged run.
#[derive(Clone)]
struct Corner {
    v: usize,
    uv: Vec<Vec2>,
}
fn corners(m: &BMesh, f: usize) -> Vec<Corner> {
    m.faces[f]
        .loops
        .iter()
        .map(|&l| {
            let c = &m.loops[l];
            Corner {
                v: c.vert,
                uv: (0..m.loops.layers.uv.len()).map(|i| c[i].uv).collect(),
            }
        })
        .collect()
}

fn put_corners(m: &mut BMesh, f: usize, data: &[Corner]) {
    for (&l, c) in m.faces[f].loops.iter().zip(data) {
        for (i, &uv) in c.uv.iter().enumerate() {
            m.loops[l][i].uv = uv;
        }
    }
}

fn split_pinches(mut ring: Vec<Corner>, parts: &mut Vec<Vec<Corner>>) {
    // Welding non-neighbouring corners splits an n-gon into two regions.
    let mut seen = HashMap::new();
    for (i, c) in ring.iter().enumerate() {
        if let Some(j) = seen.insert(c.v, i) {
            let second = ring.drain(j..i).collect();
            split_pinches(ring, parts);
            split_pinches(second, parts);
            return;
        }
    }
    if ring.len() >= 3 {
        parts.push(ring);
    }
}

pub fn weld_verts(m: &mut BMesh, a: WeldVertsArgs) -> Result<()> {
    let map = a.targetmap;
    if map.is_empty() {
        return Ok(());
    }
    if map
        .iter()
        .any(|(&s, &t)| !m.verts.contains(s) || !m.verts.contains(t) || map.contains_key(&t))
    {
        return Err("weld requires disjoint valid sources and targets".into());
    }
    // Vertex-domain custom data is absent in this subset. Never average the
    // corner-domain UV channels, even when average_vert_data is true.
    if a.use_centroid {
        let mut sums = BTreeMap::new();
        for (&s, &t) in &map {
            let (sum, n) = sums.entry(t).or_insert((m.verts[t].co, 1usize));
            *sum += m.verts[s].co;
            *n += 1;
        }
        for (t, (sum, n)) in sums {
            m.verts[t].co = sum / n as f32;
        }
    }
    let remap = |v| map.get(&v).copied().unwrap_or(v);
    let mut edges = BTreeSet::new();
    let mut faces = BTreeSet::new();
    for &v in map.keys() {
        edges.extend(m.verts[v].link_edges.iter().copied());
        faces.extend(m.verts[v].link_faces.iter().copied());
    }
    for e in edges {
        let pair = m.edges[e].verts.map(remap);
        if pair[0] == pair[1] {
            continue;
        }
        let (seam, smooth) = (m.edges[e].seam, m.edges[e].smooth);
        if let Some(id) = m.edges.get(pair) {
            m.edges[id].seam |= seam;
            m.edges[id].smooth |= smooth;
        } else {
            let id = m.edges_mut().new(pair)?;
            m.edges[id].seam = seam;
            m.edges[id].smooth = smooth;
        }
    }
    for f in faces {
        let mut old = corners(m, f);
        for c in &mut old {
            c.v = remap(c.v);
        }
        let ring = old
            .iter()
            .enumerate()
            .filter(|&(i, c)| c.v != old[(i + 1) % old.len()].v)
            .map(|(_, c)| c.clone())
            .collect();
        let mut parts = Vec::new();
        split_pinches(ring, &mut parts);
        let (mat, smooth) = (m.faces[f].material_index, m.faces[f].smooth);
        let mut reused = false;
        for part in parts {
            let vs: Vec<_> = part.iter().map(|c| c.v).collect();
            if let Some(id) = m.faces.get(&vs) {
                m.faces[id].smooth |= smooth;
                continue;
            }
            let id = if reused {
                m.faces_mut().new(&vs)?
            } else {
                m.replace_face(f, &vs)?;
                reused = true;
                f
            };
            m.faces[id].material_index = mat;
            m.faces[id].smooth = smooth;
            put_corners(m, id, &part);
        }
        if !reused {
            m.faces_mut().remove(f)?;
        }
    }
    for &s in map.keys() {
        m.verts_mut().remove(s)?;
    }
    Ok(())
}

pub fn delete(m: &mut BMesh, a: DeleteArgs) -> Result<()> {
    let Geometry {
        verts,
        edges,
        faces,
    } = a.geom;
    if verts.iter().any(|&v| !m.verts.contains(v))
        || edges.iter().any(|&e| !m.edges.contains(e))
        || faces.iter().any(|&f| !m.faces.contains(f))
    {
        return Err("invalid delete selection".into());
    }
    let mut verts: BTreeSet<_> = verts.into_iter().collect();
    let mut edges: BTreeSet<_> = edges.into_iter().collect();
    let mut faces: BTreeSet<_> = faces.into_iter().collect();
    match a.context {
        "VERTS" => {
            edges.clear();
            faces.clear();
        }
        "EDGES" | "EDGES_FACES" => {
            faces.clear();
            if a.context == "EDGES" {
                for &e in &edges {
                    verts.extend(m.edges[e].verts);
                }
                verts.retain(|&v| m.verts[v].link_edges.iter().all(|e| edges.contains(e)));
            } else {
                verts.clear();
            }
        }
        "FACES_ONLY" => {
            verts.clear();
            edges.clear();
        }
        "FACES" | "FACES_KEEP_BOUNDARY" => {
            for &f in &faces {
                verts.extend(&m.faces[f].verts);
                edges.extend(&m.faces[f].edges);
            }
            edges.retain(|&e| {
                (a.context == "FACES" || m.edges[e].link_faces.len() != 1)
                    && m.edges[e].link_faces.iter().all(|f| faces.contains(f))
            });
            verts.retain(|&v| m.verts[v].link_edges.iter().all(|e| edges.contains(e)));
        }
        "TAGGED_ONLY" => (),
        _ => return Err("unknown delete context".into()),
    }
    for f in faces {
        m.faces_mut().remove(f)?;
    }
    for e in edges {
        m.edges_mut().remove(e)?;
    }
    for v in verts {
        m.verts_mut().remove(v)?;
    }
    Ok(())
}

// Walk selected UV edges per island. Different loop coordinates on opposite
// sides of an edge keep a seam intact when its endpoints are merged.
fn collapse_uvs(m: &mut BMesh, selected: &BTreeSet<usize>) {
    if m.loops.layers.uv.is_empty() {
        return;
    }
    let roots: Vec<_> = m
        .faces
        .iter()
        .flat_map(|f| f.loops.iter().copied())
        .filter(|&l| selected.contains(&m.loops[l].edge))
        .collect();
    for layer in 0..m.loops.layers.uv.len() {
        let mut visited = HashSet::new();
        for &root in &roots {
            if !visited.insert(root) {
                continue;
            }
            let mut stack = vec![root];
            let mut island = Vec::new();
            let mut low = m.loops[root][layer].uv;
            let mut high = low;
            while let Some(id) = stack.pop() {
                let l = &m.loops[id];
                let uv = l[layer].uv;
                low = low.min(uv);
                high = high.max(uv);
                island.push(id);
                if !selected.contains(&l.edge) {
                    continue;
                }
                for pivot in [l, &m.loops[l.link_loop_next]] {
                    for &corner in &m.verts[pivot.vert].link_loops {
                        let current = &m.loops[corner];
                        for &radial in &m.edges[current.edge].link_loops {
                            let r = &m.loops[radial];
                            if r.vert != pivot.vert && !selected.contains(&r.edge) {
                                continue;
                            }
                            let other = if r.vert == pivot.vert {
                                r
                            } else {
                                &m.loops[r.link_loop_next]
                            };
                            if other[layer].uv == pivot[layer].uv && visited.insert(radial) {
                                stack.push(radial);
                            }
                        }
                        let prev = &m.loops[current.link_loop_prev];
                        if m.edges[prev.edge].is_boundary()
                            && selected.contains(&prev.edge)
                            && visited.insert(prev.id)
                        {
                            stack.push(prev.id);
                        }
                    }
                }
            }
            let center = low * 0.5 + high * 0.5;
            for l in island {
                m.loops[l][layer].uv = center;
            }
        }
    }
}

pub fn collapse(m: &mut BMesh, a: CollapseArgs) -> Result<()> {
    if a.edges.iter().any(|&e| !m.edges.contains(e)) {
        return Err("invalid collapse selection".into());
    }
    let mut remaining: BTreeSet<_> = a.edges.into_iter().collect();
    if a.uvs {
        collapse_uvs(m, &remaining);
    }
    let mut targetmap = BTreeMap::new();
    while let Some(&e) = remaining.first() {
        let mut queue = std::collections::VecDeque::new();
        for &id in &m.verts[m.edges[e].verts[0]].link_edges {
            if remaining.remove(&id) {
                queue.push_back(id);
            }
        }
        let mut target = 0;
        let mut sum = Vec3::ZERO;
        let mut count = 0;
        let mut verts = HashSet::new();
        while let Some(edge) = queue.pop_front() {
            target = m.edges[edge].verts[0];
            for v in m.edges[edge].verts {
                sum += m.verts[v].co;
                count += 1;
                if verts.insert(v) {
                    for &next in &m.verts[v].link_edges {
                        if remaining.remove(&next) {
                            queue.push_back(next);
                        }
                    }
                }
            }
        }
        m.verts[target].co = sum / count as f32;
        targetmap.extend(
            verts
                .into_iter()
                .filter(|&v| v != target)
                .map(|v| (v, target)),
        );
    }
    weld_verts(
        m,
        WeldVertsArgs {
            targetmap,
            ..Default::default()
        },
    )
}

// Dissolve preserves the ending vertices and their independent corner data,
// unlike collapse which moves a cluster to the average of edge midpoints.
#[derive(Default)]
pub struct DissolveDegenerateArgs {
    pub dist: f32,
    pub edges: Vec<usize>,
}
#[derive(Default)]
pub struct DissolveFacesArgs {
    pub faces: Vec<usize>,
    pub use_verts: bool,
}
pub struct DissolveEdgesArgs {
    pub edges: Vec<usize>,
    pub use_verts: bool,
    pub use_face_split: bool,
    pub angle_threshold: f32,
    pub use_preserve_quads: bool,
}
impl Default for DissolveEdgesArgs {
    fn default() -> Self {
        Self {
            edges: vec![],
            use_verts: false,
            use_face_split: false,
            angle_threshold: std::f32::consts::PI,
            use_preserve_quads: false,
        }
    }
}
#[derive(Default)]
pub struct DissolveVertsArgs {
    pub verts: Vec<usize>,
    pub use_face_split: bool,
    pub use_boundary_tear: bool,
}
#[derive(Default)]
pub struct DissolveLimitArgs<'a> {
    pub angle_limit: f32,
    pub use_dissolve_boundaries: bool,
    pub verts: Vec<usize>,
    pub edges: Vec<usize>,
    pub delimit: Vec<&'a str>,
}
#[derive(Default)]
pub struct DissolveResult {
    pub region: Vec<usize>,
}
#[derive(Default)]
pub struct JoinTrianglesArgs {
    pub faces: Vec<usize>,
    pub cmp_seam: bool,
    pub cmp_sharp: bool,
    pub cmp_uvs: bool,
    pub cmp_vcols: bool,
    pub cmp_materials: bool,
    pub angle_face_threshold: f32,
    pub angle_shape_threshold: f32,
    pub topology_influence: f32,
    pub deselect_joined: bool,
}
#[derive(Default)]
pub struct JoinTrianglesResult {
    pub faces: Vec<usize>,
}

pub fn dissolve_degenerate(m: &mut BMesh, a: DissolveDegenerateArgs) -> Result<()> {
    if !a.dist.is_finite() || a.edges.iter().any(|&e| !m.edges.contains(e)) {
        return Err("invalid degenerate dissolve".into());
    }
    let mut edges = Vec::new();
    let selected: HashSet<_> = a.edges.into_iter().collect();
    for &id in &selected {
        let edge = &m.edges[id];
        if edge.calc_length(m) < a.dist.abs() {
            edges.push(id);
            continue;
        }
        for &l in &edge.link_loops {
            let corner = &m.loops[l];
            let prev = &m.loops[corner.link_loop_prev];
            if !selected.contains(&prev.edge) {
                continue;
            }
            let p = m.verts[corner.vert].co;
            let v0 = m.verts[prev.vert].co - p;
            let v1 = m.verts[m.loops[corner.link_loop_next].vert].co - p;
            let len = v0.length().min(v1.length());
            if len >= a.dist.abs()
                && v0.normalize_or_zero().distance(v1.normalize_or_zero()) * len <= a.dist
            {
                return Err("dissolve_degenerate cannot split folded ears".into());
            }
        }
    }
    collapse(m, CollapseArgs { edges, uvs: false })
}

fn remove_pair(m: &mut BMesh, v: usize) -> Result<()> {
    let [e0, e1] = m.verts[v].link_edges[..] else {
        return Ok(());
    };
    let pair = [e0, e1].map(|e| m.edges[e].other_vert(v).unwrap());
    if m.edges.get(pair).is_none() {
        let edge = m.edges_mut().new(pair)?;
        m.edges[edge].seam = m.edges[e0].seam;
        m.edges[edge].smooth = m.edges[e0].smooth;
    }
    for f in m.verts[v].link_faces.clone() {
        let mut vs = m.faces[f].verts.clone();
        let first = vs[0] == v;
        vs.retain(|&x| x != v);
        if vs.len() < 3 || m.faces.get(&vs).is_some() {
            m.faces_mut().remove(f)?;
        } else {
            if first {
                vs.rotate_right(1);
            }
            m.replace_face(f, &vs)?;
        }
    }
    m.verts_mut().remove(v)
}

pub fn dissolve_faces(m: &mut BMesh, a: DissolveFacesArgs) -> Result<DissolveResult> {
    if a.faces.iter().any(|&f| !m.faces.contains(f)) {
        return Err("invalid face".into());
    }
    let mut result = DissolveResult::default();
    let mut pending: HashSet<_> = a.faces.iter().copied().collect();
    let mut candidates = BTreeSet::new();
    for f in a.faces {
        if !pending.remove(&f) {
            continue;
        }
        let mut region = vec![f];
        let mut cursor = 0;
        while cursor < region.len() {
            let face = &m.faces[region[cursor]];
            if a.use_verts {
                candidates.extend(
                    face.verts
                        .iter()
                        .copied()
                        .filter(|&v| m.verts[v].link_edges.len() != 2),
                );
            }
            for &edge in &face.edges {
                if m.edges[edge].is_manifold() {
                    for &neighbor in &m.edges[edge].link_faces {
                        if pending.remove(&neighbor) {
                            region.push(neighbor);
                        }
                    }
                }
            }
            cursor += 1;
        }
        if region.len() > 1
            && let Some(id) = super::utils::face_join(m, &region, true)?
        {
            result.region.push(id);
        }
    }
    for v in candidates {
        if m.verts.contains(v) {
            remove_pair(m, v)?;
        }
    }
    result.region.retain(|&f| m.faces.contains(f));
    Ok(result)
}

pub fn dissolve_edges(m: &mut BMesh, a: DissolveEdgesArgs) -> Result<DissolveResult> {
    if a.use_face_split || a.use_preserve_quads {
        return Err("dissolve_edges split and quad preservation are unsupported".into());
    }
    if a.edges.iter().any(|&e| !m.edges.contains(e)) || !a.angle_threshold.is_finite() {
        return Err("invalid edge dissolve".into());
    }
    if a.use_verts && a.angle_threshold > 0. && a.angle_threshold < std::f32::consts::PI {
        return Err("partial edge chain angle filtering is unsupported".into());
    }
    let mut candidates = BTreeSet::new();
    for id in a.edges {
        if !m.edges.contains(id) {
            continue;
        }
        let edge = &m.edges[id];
        let [left, right] = edge.link_faces[..] else {
            continue;
        };
        if a.use_verts && a.angle_threshold > 0. {
            candidates.extend(edge.verts);
        }
        super::utils::face_join(m, &[right, left], true)?;
    }
    for v in candidates {
        if m.verts.contains(v) {
            remove_pair(m, v)?;
        }
    }
    // The edge operator leaves region.out empty, unlike dissolve_faces.
    Ok(DissolveResult::default())
}

pub fn dissolve_verts(m: &mut BMesh, a: DissolveVertsArgs) -> Result<()> {
    if a.use_face_split || a.use_boundary_tear {
        return Err("dissolve_verts splitting or tearing is unsupported".into());
    }
    if a.verts.iter().any(|&v| !m.verts.contains(v)) {
        return Err("invalid vertex".into());
    }
    for &v in &a.verts {
        if !m.verts.contains(v) || m.verts[v].link_edges.len() == 2 {
            continue;
        }
        let faces = m.verts[v].link_faces.clone();
        if faces.len() > 1 {
            super::utils::face_join(m, &faces, true)?;
        }
    }
    for v in a.verts {
        if m.verts.contains(v) {
            remove_pair(m, v)?;
        }
    }
    Ok(())
}

fn uv_boundary(m: &BMesh, edge: usize) -> bool {
    let [a, b] = m.edges[edge].link_loops[..] else {
        return false;
    };
    let (a, b) = (&m.loops[a], &m.loops[b]);
    (0..m.loops.layers.uv.len()).any(|layer| {
        a[layer].uv != m.loops[b.link_loop_next][layer].uv
            || b[layer].uv != m.loops[a.link_loop_next][layer].uv
    })
}

pub fn dissolve_limit(m: &mut BMesh, a: DissolveLimitArgs) -> Result<DissolveResult> {
    if !a.angle_limit.is_finite()
        || a.verts.iter().any(|&v| !m.verts.contains(v))
        || a.edges.iter().any(|&e| !m.edges.contains(e))
    {
        return Err("invalid limited dissolve".into());
    }
    if a.delimit
        .iter()
        .any(|d| !matches!(*d, "NORMAL" | "UV" | "SEAM" | "SHARP" | "MATERIAL"))
    {
        return Err("unknown dissolve delimiter".into());
    }
    let limit = a.angle_limit.min(std::f32::consts::FRAC_PI_2);
    let mut result = DissolveResult::default();
    let mut selected = Vec::new();
    for id in a.edges {
        let e = &m.edges[id];
        let [left, right] = e.link_faces[..] else {
            continue;
        };
        let blocked = a.delimit.iter().any(|d| match *d {
            "NORMAL" => !e.is_contiguous(m),
            "UV" => uv_boundary(m, id),
            "SEAM" => e.seam,
            "SHARP" => !e.smooth,
            "MATERIAL" => m.faces[left].material_index != m.faces[right].material_index,
            _ => false,
        });
        if !blocked && e.calc_face_angle(m)? < limit {
            if !e.is_contiguous(m) || e.calc_face_angle(m)? > 1e-5 {
                return Err("limited dissolve currently requires coplanar contiguous faces".into());
            }
            selected.push(id);
        }
    }
    for id in selected {
        if !m.edges.contains(id) {
            continue;
        }
        let [left, right] = m.edges[id].link_faces[..] else {
            continue;
        };
        if let Some(face) = super::utils::face_join(m, &[left, right], true)? {
            result.region.push(face);
        }
    }
    for v in a.verts {
        if m.verts.contains(v)
            && m.verts[v].link_edges.len() == 2
            && (a.use_dissolve_boundaries || m.verts[v].calc_edge_angle(m)? < limit)
        {
            remove_pair(m, v)?;
        }
    }
    result.region.retain(|&f| m.faces.contains(f));
    Ok(result)
}

pub fn join_triangles(m: &mut BMesh, a: JoinTrianglesArgs) -> Result<JoinTrianglesResult> {
    if a.topology_influence != 0. || a.deselect_joined {
        return Err("triangle topology scoring and selection flags are unsupported".into());
    }
    if !a.angle_shape_threshold.is_finite()
        || !a.angle_face_threshold.is_finite()
        || a.faces.iter().any(|&f| !m.faces.contains(f))
    {
        return Err("invalid triangle join".into());
    }
    let selected: HashSet<_> = a
        .faces
        .into_iter()
        .filter(|&id| m.faces[id].verts.len() == 3)
        .collect();
    let mut used = HashSet::new();
    let mut pairs = Vec::new();
    for edge in m.edges.iter() {
        let [left, right] = edge.link_faces[..] else {
            continue;
        };
        if !selected.contains(&left) || !selected.contains(&right) {
            continue;
        }
        let (f, g) = (&m.faces[left], &m.faces[right]);
        if (a.cmp_seam && edge.seam)
            || (a.cmp_sharp && !edge.smooth)
            || (a.cmp_materials && f.material_index != g.material_index)
            || (a.cmp_uvs && uv_boundary(m, edge.id))
        {
            continue;
        }
        if !edge.is_contiguous(m) {
            return Err("inconsistent triangle winding".into());
        }
        if a.angle_face_threshold < std::f32::consts::PI
            && f.normal.dot(g.normal) < a.angle_face_threshold.cos()
        {
            continue;
        }
        if a.angle_shape_threshold < std::f32::consts::PI {
            let [p, q] = edge.verts;
            let outer = |id: usize| {
                *m.faces[id]
                    .verts
                    .iter()
                    .find(|&&v| v != p && v != q)
                    .unwrap()
            };
            let coords = [p, outer(left), q, outer(right)].map(|v| m.verts[v].co);
            let delta: [Vec3; 4] =
                std::array::from_fn(|i| (coords[i] - coords[(i + 1) % 4]).normalize_or_zero());
            let cross = delta[0].cross(delta[1]);
            let mut skip = false;
            for i in 0..4 {
                let (u, v) = (delta[i], delta[(i + 1) % 4]);
                // Blender uses half the chord to compute the angle between unit vectors.
                let theta = 2. * (u.distance(v) * 0.5).min(1.).asin();
                if (theta - std::f32::consts::FRAC_PI_2).abs() > a.angle_shape_threshold
                    || u.cross(v).dot(cross) < 0.
                {
                    skip = true;
                }
            }
            if skip {
                continue;
            }
        }
        if !used.insert(left) || !used.insert(right) {
            return Err("competing triangle pair scores are unsupported".into());
        }
        pairs.push([right, left]);
    }
    let mut result = JoinTrianglesResult::default();
    for pair in pairs {
        if let Some(face) = super::utils::face_join(m, &pair, true)? {
            result.faces.push(face);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair() -> BMesh {
        let mut m = BMesh::default();
        for p in [[0., 0.], [1., 0.], [1., 1.], [0., 1.], [2., 0.], [2., 1.]] {
            m.verts.new(Vec2::from(p).extend(0.));
        }
        m.faces_mut().new(&[0, 1, 2, 3]).unwrap();
        m.faces_mut().new(&[1, 4, 5, 2]).unwrap();
        m.normal_update();
        m
    }
    #[test]
    fn clusters_match_blender_kd_order() {
        let mut m = BMesh::default();
        for x in [0., 0.09, 0.18, 0.27] {
            m.verts.new(Vec3::X * x);
        }
        let matches = |keep_verts| {
            find_doubles(
                &m,
                FindDoublesArgs {
                    verts: vec![0, 1, 2, 3],
                    keep_verts,
                    dist: 0.1,
                    ..Default::default()
                },
            )
            .unwrap()
            .targetmap
        };
        assert_eq!(matches(vec![]), BTreeMap::from([(0, 1), (2, 1)]));
        assert_eq!(matches(vec![0]), BTreeMap::from([(1, 0), (3, 2)]));
        assert_eq!(matches(vec![1, 2]), BTreeMap::from([(0, 1), (3, 2)]));
    }
    #[test]
    fn connected_only_excludes_disconnected_points() {
        let mut m = pair();
        let isolated = m.verts.new(Vec3::X);
        m.verts[0].co = Vec3::X;
        remove_doubles(
            &mut m,
            RemoveDoublesArgs {
                verts: vec![0, 1, isolated],
                dist: 0.001,
                use_connected: true,
            },
        )
        .unwrap();
        assert!(!m.verts[1].is_valid);
        assert!(m.verts[isolated].is_valid);
    }
    #[test]
    fn weld_preserves_loop_uv_and_face_identity() {
        let mut m = pair();
        let uv = m.loops.layers.uv.verify();
        for l in m.loops.iter_mut() {
            l[uv].uv = Vec2::X * l.vert as f32;
        }
        m.faces[0].material_index = 7;
        weld_verts(
            &mut m,
            WeldVertsArgs {
                targetmap: BTreeMap::from([(1, 0)]),
                use_centroid: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(m.verts[0].co, Vec3::X * 0.5);
        assert!(!m.verts[1].is_valid);
        assert_eq!(m.faces[0].verts, [0, 2, 3]);
        assert_eq!(m.faces[0].material_index, 7);
        assert_eq!(m.loops[m.faces[0].loops[0]][uv].uv, Vec2::X);
        assert_eq!(m.faces[1].verts, [0, 4, 5, 2]);
        assert_eq!(m.edges.len(), 6);
        assert_eq!(m.faces.len(), 2);
        assert_eq!(m.loops.len(), 7);
    }
    #[test]
    fn deletion_contexts_keep_their_distinct_boundaries() {
        for (context, counts) in [
            ("FACES", (4, 4, 1)),
            ("FACES_ONLY", (6, 7, 1)),
            ("VERTS", (6, 7, 2)),
            ("FACES_KEEP_BOUNDARY", (6, 7, 1)),
        ] {
            let mut m = pair();
            delete(
                &mut m,
                DeleteArgs {
                    geom: Geometry {
                        faces: vec![0],
                        ..Default::default()
                    },
                    context,
                },
            )
            .unwrap();
            assert_eq!((m.verts.len(), m.edges.len(), m.faces.len()), counts);
        }
    }

    #[test]
    fn dissolve_preserves_outer_boundary() -> Result<()> {
        let mut m = pair();
        let result = dissolve_faces(
            &mut m,
            DissolveFacesArgs {
                faces: vec![0, 1],
                use_verts: true,
            },
        )?;
        assert_eq!(result.region.len(), 1);
        assert_eq!(m.faces[result.region[0]].verts, [0, 4, 5, 3]);
        assert!(!m.faces[0].is_valid);
        assert!(!m.verts[1].is_valid);
        let mut m = pair();
        let edge = m.edges.get([1, 2]).unwrap();
        let result = dissolve_edges(
            &mut m,
            DissolveEdgesArgs {
                edges: vec![edge],
                ..Default::default()
            },
        )?;
        assert!(result.region.is_empty());
        assert_eq!(m.faces.iter().next().unwrap().verts, [1, 4, 5, 2, 3, 0]);
        let mut m = pair();
        dissolve_verts(
            &mut m,
            DissolveVertsArgs {
                verts: vec![0],
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[0].verts, [3, 1, 2]);
        Ok(())
    }

    #[test]
    fn limited_dissolve_obeys_seams() -> Result<()> {
        let mut m = pair();
        let edge = m.edges.get([1, 2]).unwrap();
        m.edges[edge].seam = true;
        let args = || DissolveLimitArgs {
            angle_limit: 0.1,
            edges: vec![edge],
            verts: (0..6).collect(),
            delimit: vec!["SEAM"],
            ..Default::default()
        };
        assert!(dissolve_limit(&mut m, args())?.region.is_empty());
        assert_eq!(m.faces.len(), 2);
        m.edges[edge].seam = false;
        let result = dissolve_limit(&mut m, args())?;
        assert_eq!(m.faces[result.region[0]].verts, [0, 4, 5, 3]);
        Ok(())
    }

    #[test]
    fn join_triangle_pair_obeys_material_boundaries() -> Result<()> {
        let mut m = pair();
        m.faces_mut().remove(0)?;
        let a = m.faces_mut().new(&[0, 1, 2])?;
        let b = m.faces_mut().new(&[2, 3, 0])?;
        m.faces[a].material_index = 4;
        m.normal_update();
        let args = || JoinTrianglesArgs {
            faces: vec![a, b],
            cmp_materials: true,
            angle_shape_threshold: 0.1,
            ..Default::default()
        };
        assert!(join_triangles(&mut m, args())?.faces.is_empty());
        m.faces[b].material_index = 4;
        let result = join_triangles(&mut m, args())?;
        assert_eq!(result.faces.len(), 1);
        assert_eq!(m.faces[result.faces[0]].verts, [2, 3, 0, 1]);
        assert_eq!(m.faces[result.faces[0]].material_index, 4);
        Ok(())
    }

    #[test]
    fn degenerate_wire_uses_edge_weighted_center() -> Result<()> {
        let mut m = BMesh::default();
        for x in [0., 0.005, 0.009] {
            m.verts.new(Vec3::X * x);
        }
        m.edges_mut().new([0, 1])?;
        m.edges_mut().new([1, 2])?;
        dissolve_degenerate(
            &mut m,
            DissolveDegenerateArgs {
                edges: vec![0, 1],
                dist: 0.01,
            },
        )?;
        assert_eq!(m.verts.len(), 1);
        assert_eq!(m.verts[1].co, Vec3::X * 0.00475);
        Ok(())
    }

    #[test]
    fn explicit_point_target_ignores_merge_location() -> Result<()> {
        let mut m = pair();
        pointmerge(
            &mut m,
            PointmergeArgs {
                verts: vec![0],
                vert_target: Some(1),
                merge_co: Vec3::Z,
            },
        )?;
        assert_eq!(m.verts[1].co, Vec3::X);
        assert_eq!(m.faces[0].verts, [1, 2, 3]);
        Ok(())
    }

    #[test]
    fn collapse_separates_uv_islands() -> Result<()> {
        let mut m = pair();
        let layer = m.loops.layers.uv.verify();
        for l in m.loops.iter_mut() {
            l[layer].uv = m.verts[l.vert].co.truncate() + Vec2::X * 3. * l.face as f32;
        }
        let edge = m.edges.get([1, 2]).unwrap();
        collapse(
            &mut m,
            CollapseArgs {
                edges: vec![edge],
                uvs: true,
            },
        )?;
        assert_eq!(m.faces[0].verts, [0, 1, 3]);
        assert_eq!(m.faces[1].verts, [1, 4, 5]);
        assert_eq!(m.loops[m.faces[0].loops[1]][layer].uv, Vec2::new(1., 0.5));
        assert_eq!(m.loops[m.faces[1].loops[0]][layer].uv, Vec2::new(4., 0.5));
        Ok(())
    }
}
