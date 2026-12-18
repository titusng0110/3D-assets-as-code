//! Linear edge cuts with per-corner attributes. Grid filling interpolates
//! independently on each parent polygon, preserving seams at shared vertices.
use super::{
    ops::Geometry,
    types::BMesh,
    utils::{self, BisectEdgesArgs, FaceSplitArgs},
};
use crate::Result;
use glam::Vec2;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub struct SubdivideEdgesArgs {
    pub edges: Vec<usize>,
    pub cuts: usize,
    pub smooth: f32,
    pub fractal: f32,
    pub along_normal: f32,
    pub edge_percents: BTreeMap<usize, f32>,
    pub quad_corner_type: &'static str,
    pub use_grid_fill: bool,
    pub use_only_quads: bool,
    pub use_single_edge: bool,
    pub use_sphere: bool,
    pub use_smooth_even: bool,
}
impl Default for SubdivideEdgesArgs {
    fn default() -> Self {
        Self {
            edges: vec![],
            cuts: 0,
            smooth: 0.,
            fractal: 0.,
            along_normal: 0.,
            edge_percents: BTreeMap::new(),
            quad_corner_type: "STRAIGHT_CUT",
            use_grid_fill: false,
            use_only_quads: false,
            use_single_edge: false,
            use_sphere: false,
            use_smooth_even: false,
        }
    }
}
#[derive(Default)]
pub struct SubdivideEdgesResult {
    pub geom_inner: Geometry,
    pub geom_split: Geometry,
    pub geom: Geometry,
}

type UV = HashMap<usize, Vec<Vec2>>;
fn corner_uv(m: &BMesh, f: usize) -> UV {
    m.faces[f]
        .loops
        .iter()
        .map(|&l| {
            let lp = &m.loops[l];
            (
                lp.vert,
                (0..m.loops.layers.uv.len()).map(|i| lp[i].uv).collect(),
            )
        })
        .collect()
}
fn interpolate(m: &mut BMesh, uv: &mut UV, a: usize, b: usize, k: usize, n: usize) -> usize {
    let t = k as f32 / n as f32;
    let v = m.verts.new(m.verts[a].co.lerp(m.verts[b].co, t));
    uv.insert(
        v,
        uv[&a]
            .iter()
            .zip(&uv[&b])
            .map(|(&u, &v)| u.lerp(v, t))
            .collect(),
    );
    v
}
fn replace_grid(m: &mut BMesh, f: usize, uv: &UV, cells: &[Vec<usize>]) -> Result<Vec<usize>> {
    let mut created = vec![];
    for (i, corners) in cells.iter().enumerate() {
        let id = if i == 0 {
            m.replace_face(f, corners)?;
            f
        } else {
            let id = m.faces_mut().new(corners)?;
            m.faces[id].material_index = m.faces[f].material_index;
            m.faces[id].smooth = m.faces[f].smooth;
            created.push(id);
            id
        };
        for &l in &m.faces[id].loops {
            let lp = &mut m.loops[l];
            for (layer, &coord) in uv[&lp.vert].iter().enumerate() {
                lp[layer].uv = coord;
            }
        }
    }
    Ok(created)
}
fn quad_grid(m: &mut BMesh, f: usize, n: usize) -> Result<Vec<usize>> {
    let mut uv = corner_uv(m, f);
    let outline = m.faces[f].verts.clone();
    let mut cols = vec![];
    for x in 0..=n {
        let bottom = outline[x];
        let top = outline[3 * n - x];
        let mut col = vec![bottom];
        for y in 1..n {
            col.push(if x == 0 {
                outline[4 * n - y]
            } else if x == n {
                outline[n + y]
            } else {
                interpolate(m, &mut uv, bottom, top, y, n)
            });
        }
        col.push(top);
        if x != 0 && x != n {
            m.edges_mut().new([col[n - 1], col[n]])?;
            for w in col[..n].windows(2) {
                m.edges_mut().new([w[0], w[1]])?;
            }
        }
        cols.push(col);
    }
    let mut cells = vec![];
    for pair in cols.windows(2) {
        for y in 1..n {
            m.edges_mut().new([pair[1][y], pair[0][y]])?;
        }
        for y in 0..n {
            cells.push(vec![pair[0][y], pair[1][y], pair[1][y + 1], pair[0][y + 1]]);
        }
    }
    // Blender retains the upper-right cell on the existing polygon and
    // allocates the other top cells before cutting cross edges.
    let mut ordered = vec![cells.pop().unwrap()];
    for x in 0..n - 1 {
        ordered.push(cells[x * n + n - 1].clone());
    }
    ordered.extend(
        cells
            .into_iter()
            .enumerate()
            .filter_map(|(i, c)| (i % n != n - 1).then_some(c)),
    );
    replace_grid(m, f, &uv, &ordered)
}
fn tri_grid(m: &mut BMesh, f: usize, n: usize) -> Result<Vec<usize>> {
    let mut uv = corner_uv(m, f);
    let outline = m.faces[f].verts.clone();
    let mut rows = vec![];
    let mut cells = vec![vec![outline[0], outline[1], outline[3 * n - 1]]];
    for i in 1..n {
        let left = outline[2 * n + i];
        let right = outline[2 * n - i];
        let mut row = vec![left];
        for j in 1..i {
            row.push(interpolate(m, &mut uv, left, right, j, i));
        }
        row.push(right);
        m.edges_mut().new([row[i - 1], row[i]])?;
        for w in row[..i].windows(2) {
            m.edges_mut().new([w[0], w[1]])?;
        }
        cells.push(vec![left, row[1], outline[2 * n + i - 1]]);
        rows.push(row);
    }
    rows.push(outline[..=n].to_vec());
    for pair in rows.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        for k in 1..a.len() {
            m.edges_mut().new([a[k - 1], b[k]])?;
            m.edges_mut().new([a[k], b[k]])?;
            cells.push(vec![a[k - 1], b[k], a[k]]);
            cells.push(vec![b[k], b[k + 1], a[k]]);
        }
    }
    replace_grid(m, f, &uv, &cells)
}
pub fn subdivide_edges(m: &mut BMesh, args: SubdivideEdgesArgs) -> Result<SubdivideEdgesResult> {
    if args.smooth != 0.
        || args.fractal != 0.
        || args.along_normal != 0.
        || args.use_single_edge
        || args.use_sphere
        || args.use_smooth_even
        || args.quad_corner_type != "STRAIGHT_CUT"
    {
        return Err("only linear subdivision with straight corners is supported".into());
    }
    let selected: BTreeSet<_> = args.edges.iter().copied().collect();
    if selected.iter().any(|&e| !m.edges.contains(e)) {
        return Err("invalid subdivision edge".into());
    }
    let mut patterns = vec![];
    for f in m.faces.iter() {
        let sides = f.verts.len();
        let mut marked: Vec<_> = f
            .edges
            .iter()
            .enumerate()
            .filter_map(|(i, e)| selected.contains(e).then_some(i))
            .collect();
        if marked.is_empty() {
            continue;
        }
        if args.cuts > 0 && marked.len() == 3 && sides == 4 {
            return Err("three-edge quad corner subdivision is unsupported".into());
        }
        if marked.len() == 2 && marked == [0, sides - 1] {
            marked.reverse();
        }
        patterns.push((f.id, sides, marked));
    }
    let mut result = SubdivideEdgesResult::default();
    result.geom.faces = patterns.iter().map(|a| a.0).collect();
    if args.cuts == 0 {
        result.geom.edges = selected.into_iter().collect();
        return Ok(result);
    }
    result.geom_split = utils::bisect_edges(
        m,
        BisectEdgesArgs {
            edges: args.edges,
            cuts: args.cuts,
            edge_percents: args.edge_percents,
        },
    )?
    .geom_split;
    let n = args.cuts + 1;
    let start_v = m.verts.capacity_slots();
    let start_e = m.edges.capacity_slots();
    for (f, sides, marked) in patterns.into_iter().rev() {
        if marked.len() == 2 {
            let outline = m.faces[f].verts.clone();
            let (a, b) = (marked[0], marked[1]);
            let start = |i: usize| i + if i > a.min(b) { args.cuts } else { 0 };
            for k in 1..n {
                let x = outline[start(a) + k];
                let y = outline[start(b) + n - k];
                utils::face_split(m, f, x, y, FaceSplitArgs::default())?;
            }
        } else if args.use_grid_fill && marked.len() == sides {
            let faces = match sides {
                4 => quad_grid(m, f, n)?,
                3 if !args.use_only_quads => tri_grid(m, f, n)?,
                _ => continue,
            };
            result.geom_inner.faces.extend(faces);
        }
    }
    result.geom_inner.verts = result.geom_split.verts.clone();
    result
        .geom_inner
        .verts
        .extend(start_v..m.verts.capacity_slots());
    result
        .geom_inner
        .edges
        .extend(start_e..m.edges.capacity_slots());
    result.geom.verts = result.geom_inner.verts.clone();
    result.geom.edges = result.geom_split.edges.clone();
    result
        .geom
        .edges
        .extend_from_slice(&result.geom_inner.edges);
    result
        .geom
        .faces
        .extend_from_slice(&result.geom_inner.faces);
    m.normal_update();
    Ok(result)
}

pub struct SubdivideEdgeringArgs {
    pub edges: Vec<usize>,
    pub cuts: usize,
    pub interp_mode: &'static str,
    pub smooth: f32,
    pub profile_shape: &'static str,
    pub profile_shape_factor: f32,
}
impl Default for SubdivideEdgeringArgs {
    fn default() -> Self {
        Self {
            edges: vec![],
            cuts: 0,
            interp_mode: "LINEAR",
            smooth: 0.,
            profile_shape: "SMOOTH",
            profile_shape_factor: 0.,
        }
    }
}
#[derive(Default)]
pub struct SubdivideEdgeringResult {
    pub faces: Vec<usize>,
}

pub fn subdivide_edgering(
    m: &mut BMesh,
    args: SubdivideEdgeringArgs,
) -> Result<SubdivideEdgeringResult> {
    if args.interp_mode != "LINEAR"
        || args.smooth != 0.
        || args.profile_shape_factor != 0.
        || args.profile_shape != "SMOOTH"
    {
        return Err("only a linear edgering without smoothing or profile is supported".into());
    }
    let edges: BTreeSet<_> = args.edges.iter().copied().collect();
    if edges.iter().any(|&e| !m.edges.contains(e)) {
        return Err("invalid ring edge".into());
    }
    if args.cuts == 0 {
        return Ok(Default::default());
    }
    let mut strips = vec![];
    let mut split = vec![];
    let mut seen = BTreeSet::new();
    for f in m.faces.iter() {
        if f.edges.len() != 4 {
            continue;
        }
        let mark = f
            .edges
            .iter()
            .map(|e| edges.contains(e))
            .collect::<Vec<_>>();
        let offset = match mark[..] {
            [true, false, true, false] => 0,
            [false, true, false, true] => 1,
            _ => continue,
        };
        strips.push((f.id, offset));
        for i in [offset + 2, offset] {
            let e = f.edges[i];
            if seen.insert(e) {
                split.push(e)
            }
        }
    }
    for e in split {
        let mut start = m.edges[e].verts[1];
        for remaining in (1..=args.cuts).rev() {
            let (_, v) = utils::edge_split(m, e, start, 1. / (remaining as f32 + 1.))?;
            start = v;
        }
    }
    let n = args.cuts + 1;
    let mut faces = vec![];
    for (f, i) in strips {
        let vs = m.faces[f].verts.clone();
        let uv = corner_uv(m, f);
        let cells: Vec<Vec<_>> = (0..n)
            .map(|k| {
                let a = if i == 1 { k } else { n - k - 1 };
                let b = 2 * n + 1 - a;
                if i == 1 {
                    vec![vs[(b + 1) % vs.len()], vs[a + 1], vs[a + 2], vs[b]]
                } else {
                    let mut cell = vec![vs[a], vs[a + 1], vs[b - 1], vs[b]];
                    if a > 0 && a + 2 < n {
                        cell.rotate_right(1)
                    }
                    cell
                }
            })
            .collect();
        faces.push(f);
        faces.extend(replace_grid(m, f, &uv, &cells)?);
    }
    faces.sort_unstable();
    m.normal_update();
    Ok(SubdivideEdgeringResult { faces })
}

#[derive(Default)]
pub struct UnsubdivideArgs {
    pub verts: Vec<usize>,
    pub iterations: usize,
}

/// A single checkerboard step on a regular, manifold all-quad patch.
/// Reject irregular fans and seams before any of the original faces change.
pub fn unsubdivide(m: &mut BMesh, args: UnsubdivideArgs) -> Result<()> {
    if args.iterations == 0 || args.verts.is_empty() {
        return Ok(());
    }
    if args.iterations != 1 {
        return Err("unsubdivide supports a single quad-grid iteration".into());
    }
    let vertices: BTreeSet<_> = args.verts.into_iter().collect();
    if vertices.iter().any(|&v| !m.verts.contains(v)) {
        return Err("invalid unsubdivide vertex".into());
    }
    let mut choices = HashMap::new();
    for &v in &vertices {
        let vertex = &m.verts[v];
        if vertex.link_edges.len() <= 2 {
            continue;
        }
        if !vertex.is_manifold(m)
            || vertex.link_edges.len() != if vertex.is_boundary(m) { 3 } else { 4 }
            || vertex
                .link_faces
                .iter()
                .any(|&f| m.faces[f].verts.len() != 4)
        {
            return Err("unsubdivide requires regular quad grids".into());
        }
        if choices.contains_key(&v) {
            continue;
        }
        choices.insert(v, false);
        let mut queue = vec![v];
        while let Some(i) = queue.pop() {
            for &e in &m.verts[i].link_edges {
                let adjacent = m.edges[e].other_vert(i).unwrap();
                if !vertices.contains(&adjacent) || m.verts[adjacent].link_edges.len() <= 2 {
                    continue;
                }
                let remove = !choices[&i];
                if let Some(&old) = choices.get(&adjacent) {
                    if old != remove {
                        return Err("grid must be bipartite".into());
                    }
                } else {
                    choices.insert(adjacent, remove);
                    queue.push(adjacent)
                }
            }
        }
    }
    let remove: BTreeSet<_> = choices
        .into_iter()
        .filter_map(|(v, cut)| cut.then_some(v))
        .collect();
    let mut cells = vec![];
    let mut attrs = HashMap::new();
    let mut affected = BTreeSet::new();
    for &v in &remove {
        let vertex = &m.verts[v];
        let mut next = BTreeMap::new();
        let source = vertex.link_faces[0];
        for &f in &vertex.link_faces {
            let face = &m.faces[f];
            affected.insert(f);
            if face.material_index != m.faces[source].material_index
                || face.smooth != m.faces[source].smooth
            {
                return Err(
                    "unsubdivide across different materials or smoothing is unsupported".into(),
                );
            }
            for (id, uv) in corner_uv(m, f) {
                if attrs.get(&id).is_some_and(|old| old != &uv) {
                    return Err("unsubdivide across UV seams is unsupported".into());
                }
                attrs.insert(id, uv);
            }
            let i = face.verts.iter().position(|&x| x == v).unwrap();
            next.insert(face.verts[(i + 1) % 4], face.verts[(i + 3) % 4]);
        }
        let first = *next
            .keys()
            .find(|&k| !next.values().any(|a| a == k))
            .unwrap_or_else(|| next.keys().next().unwrap());
        let mut cycle = vec![first];
        while let Some(&id) = next.get(cycle.last().unwrap()) {
            if id == first {
                break;
            }
            if cycle.contains(&id) {
                return Err("non-simple fan".into());
            }
            cycle.push(id);
        }
        cells.push((source, cycle));
    }
    for &f in &affected {
        let remaining = m.faces[f]
            .verts
            .iter()
            .copied()
            .filter(|v| !remove.contains(v))
            .collect::<Vec<_>>();
        if remaining.len() == 3 {
            cells.push((f, remaining))
        }
    }
    for v in remove {
        m.verts_mut().remove(v)?;
    }
    for (source, verts) in cells {
        let id = m.faces_mut().new(&verts)?;
        m.faces[id].material_index = m.faces[source].material_index;
        m.faces[id].smooth = m.faces[source].smooth;
        for &l in &m.faces[id].loops {
            let lp = &mut m.loops[l];
            for (layer, &coord) in attrs[&lp.vert].iter().enumerate() {
                lp[layer].uv = coord;
            }
        }
    }
    m.normal_update();
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> BMesh {
        let mut m = BMesh::default();
        let uv = m.loops.layers.uv.verify();
        for p in [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y] {
            m.verts.new(p.extend(0.));
        }
        let f = m.faces_mut().new(&[0, 1, 2, 3]).unwrap();
        m.faces[f].material_index = 4;
        for &l in &m.faces[f].loops {
            m.loops[l][uv].uv = m.verts[m.loops[l].vert].co.truncate();
        }
        m
    }
    #[test]
    fn grid_subdivision_matches_blender_indices_and_uv() -> Result<()> {
        let mut m = square();
        let edges = m.faces[0].edges.clone();
        let result = subdivide_edges(
            &mut m,
            SubdivideEdgesArgs {
                edges,
                cuts: 2,
                use_grid_fill: true,
                ..Default::default()
            },
        )?;
        assert_eq!(result.geom_inner.verts.len(), 12);
        assert_eq!(result.geom_split.verts.len(), 8);
        assert_eq!(result.geom_inner.edges.len(), 12);
        assert_eq!(result.geom_inner.faces.len(), 8);
        let reference = [
            [15, 9, 2, 10],
            [4, 13, 11, 3],
            [13, 15, 10, 11],
            [0, 6, 12, 5],
            [5, 12, 13, 4],
            [6, 7, 14, 12],
            [12, 14, 15, 13],
            [7, 1, 8, 14],
            [14, 8, 9, 15],
        ];
        for (f, expected) in m.faces.iter().zip(reference) {
            assert_eq!(f.verts, expected);
            assert_eq!(f.material_index, 4);
            for &l in &f.loops {
                let p = &m.loops[l];
                assert!(p[0].uv.abs_diff_eq(m.verts[p.vert].co.truncate(), 1e-6))
            }
        }
        Ok(())
    }
    #[test]
    fn tri_grid_matches_blender() -> Result<()> {
        let mut m = BMesh::default();
        for p in [Vec2::ZERO, Vec2::X, Vec2::ONE] {
            m.verts.new(p.extend(0.));
        }
        m.faces_mut().new(&[0, 1, 2])?;
        let edges = m.faces[0].edges.clone();
        subdivide_edges(
            &mut m,
            SubdivideEdgesArgs {
                edges,
                cuts: 2,
                use_grid_fill: true,
                ..Default::default()
            },
        )?;
        assert_eq!((m.verts.len(), m.edges.len(), m.faces.len()), (10, 18, 9));
        let reference = [
            [0, 5, 4],
            [3, 8, 2],
            [4, 9, 3],
            [3, 9, 8],
            [9, 7, 8],
            [4, 5, 9],
            [5, 6, 9],
            [9, 6, 7],
            [6, 1, 7],
        ];
        for (f, expected) in m.faces.iter().zip(reference) {
            assert_eq!(f.verts, expected)
        }
        Ok(())
    }
    #[test]
    fn linear_edge_ring_and_reverse_grid_step() -> Result<()> {
        let mut m = square();
        let edges = vec![m.faces[0].edges[1], m.faces[0].edges[3]];
        let result = subdivide_edgering(
            &mut m,
            SubdivideEdgeringArgs {
                edges,
                cuts: 2,
                ..Default::default()
            },
        )?;
        assert_eq!(result.faces, [0, 1, 2]);
        assert_eq!(m.faces[0].verts, [0, 1, 7, 4]);
        assert_eq!(m.faces[1].verts, [4, 7, 6, 5]);
        assert_eq!(m.faces[2].verts, [5, 6, 2, 3]);
        let mut m = BMesh::default();
        for i in 0..9 {
            m.verts
                .new(glam::Vec3::new((i % 3) as f32, (i / 3) as f32, 0.));
        }
        for i in [0, 1, 3, 4] {
            m.faces_mut().new(&[i, i + 1, i + 4, i + 3])?;
        }
        unsubdivide(
            &mut m,
            UnsubdivideArgs {
                verts: (0..9).collect(),
                iterations: 1,
            },
        )?;
        assert_eq!((m.verts.len(), m.faces.len()), (8, 5));
        assert!(m.faces.get(&[7, 3, 1, 5]).is_some());
        assert!(m.faces.iter().all(|f| f.normal.z > 0.99));
        Ok(())
    }
}
