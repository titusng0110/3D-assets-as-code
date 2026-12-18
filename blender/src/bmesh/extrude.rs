//! Extrusion creates coincident topology. Only solidify and inset move it.
use super::{
    ops::{DuplicateArgs, Geometry, duplicate},
    types::BMesh,
};
use crate::Result;
use glam::{Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct ExtrudeFaceRegionArgs {
    pub geom: Geometry,
    pub edges_exclude: Vec<usize>,
    pub use_keep_orig: bool,
    pub use_normal_flip: bool,
    pub use_normal_from_adjacent: bool,
    pub use_dissolve_ortho_edges: bool,
    pub use_select_history: bool,
    pub skip_input_flip: bool,
}
#[derive(Default)]
pub struct ExtrudeDiscreteFacesArgs {
    pub faces: Vec<usize>,
    pub use_normal_flip: bool,
    pub use_select_history: bool,
}
#[derive(Default)]
pub struct ExtrudeEdgeOnlyArgs {
    pub edges: Vec<usize>,
    pub use_normal_flip: bool,
    pub use_select_history: bool,
}
#[derive(Default)]
pub struct ExtrudeVertIndivArgs {
    pub verts: Vec<usize>,
    pub use_select_history: bool,
}
#[derive(Default)]
pub struct SolidifyArgs {
    pub geom: Geometry,
    pub thickness: f32,
}
#[derive(Default, Debug)]
pub struct ExtrudeVertIndivResult {
    pub verts: Vec<usize>,
    pub edges: Vec<usize>,
}
#[derive(Default, Debug)]
pub struct ExtrudeResult {
    pub geom: Geometry,
}
#[derive(Default, Debug)]
pub struct FaceResult {
    pub faces: Vec<usize>,
}

fn copy_face(m: &mut BMesh, source: usize, target: usize) {
    m.faces[target].material_index = m.faces[source].material_index;
    m.faces[target].smooth = m.faces[source].smooth;
}

fn copy_uv(m: &mut BMesh, source: usize, target: usize) {
    for layer in 0..m.loops.layers.uv.len() {
        m.loops[target][layer].uv = m.loops[source][layer].uv;
    }
}

/// Write a wall between corresponding edges. Carry the two source loop
/// attributes onto both ends of the wall, never averaging across a seam.
fn wall(
    m: &mut BMesh,
    mut verts: [usize; 4],
    source: Option<usize>,
    flip: bool,
    rotate: bool,
) -> Result<usize> {
    if flip {
        verts.swap(0, 1);
        verts.swap(2, 3)
    }
    if rotate {
        verts.rotate_left(1)
    }
    let id = m.faces_mut().new(&verts)?;
    if let Some(l) = source {
        copy_face(m, m.loops[l].face, id);
        let r = m.loops[l].link_loop_next;
        let mut uvs = if flip { [r, l, l, r] } else { [l, r, r, l] };
        if rotate {
            uvs.rotate_left(1)
        }
        for (i, src) in uvs.into_iter().enumerate() {
            let dst = m.faces[id].loops[i];
            copy_uv(m, src, dst);
        }
    }
    Ok(id)
}

pub fn extrude_vert_indiv(
    m: &mut BMesh,
    args: ExtrudeVertIndivArgs,
) -> Result<ExtrudeVertIndivResult> {
    if args.use_select_history {
        return Err("Selection history is unsupported".into());
    }
    if args.verts.iter().any(|&v| !m.verts.contains(v)) {
        return Err("Invalid extrusion vertex".into());
    }
    let mut out = ExtrudeVertIndivResult::default();
    for v in args.verts {
        let id = m.verts.new(m.verts[v].co);
        m.verts[id].normal = m.verts[v].normal;
        out.verts.push(id);
        out.edges.push(m.edges_mut().new([v, id])?);
    }
    Ok(out)
}

pub fn extrude_edge_only(m: &mut BMesh, args: ExtrudeEdgeOnlyArgs) -> Result<ExtrudeResult> {
    if args.use_select_history {
        return Err("Selection history is unsupported".into());
    }
    let mut geom = Geometry {
        edges: args.edges.clone(),
        ..Default::default()
    };
    geom.complete(m)?;
    if geom.edges.len() != args.edges.len() {
        return Err("Repeated edge".into());
    }
    geom.verts.sort_unstable();
    geom.edges.sort_unstable();
    let dup = duplicate(
        m,
        DuplicateArgs {
            geom,
            ..Default::default()
        },
    )?;
    let mut geom = dup.geom;
    for e in args.edges {
        let src = m.edges[e].link_loops.first().copied();
        let [a, b] = src
            .map(|l| [m.loops[l].vert, m.loops[m.loops[l].link_loop_next].vert])
            .unwrap_or(m.edges[e].verts);
        geom.faces.push(wall(
            m,
            [a, b, dup.vert_map[&b], dup.vert_map[&a]],
            src,
            !args.use_normal_flip,
            false,
        )?);
    }
    Ok(ExtrudeResult { geom })
}

pub fn extrude_discrete_faces(m: &mut BMesh, args: ExtrudeDiscreteFacesArgs) -> Result<FaceResult> {
    if args.use_select_history {
        return Err("Selection history is unsupported".into());
    }
    let mut out = FaceResult::default();
    let faces = selection(m, &args.faces)?;
    for f in faces {
        let geom = Geometry {
            faces: vec![f],
            ..Default::default()
        };
        let dup = duplicate(
            m,
            DuplicateArgs {
                geom,
                ..Default::default()
            },
        )?;
        for l in m.faces[f].loops.clone() {
            let a = m.loops[l].vert;
            let b = m.loops[m.loops[l].link_loop_next].vert;
            // Blender's discrete operator keeps each source face's winding.
            wall(
                m,
                [a, b, dup.vert_map[&b], dup.vert_map[&a]],
                Some(l),
                false,
                true,
            )?;
        }
        m.faces_mut().remove(f)?;
        out.faces.push(dup.face_map[&f]);
    }
    Ok(out)
}

fn selection(m: &BMesh, faces: &[usize]) -> Result<BTreeSet<usize>> {
    let selected: BTreeSet<_> = faces.iter().copied().collect();
    if selected.len() != faces.len() || selected.iter().any(|&f| !m.faces.contains(f)) {
        return Err("Invalid or repeated face".into());
    }
    Ok(selected)
}

pub fn extrude_face_region(m: &mut BMesh, args: ExtrudeFaceRegionArgs) -> Result<ExtrudeResult> {
    if args.use_normal_from_adjacent
        || args.use_dissolve_ortho_edges
        || args.use_select_history
        || !args.edges_exclude.is_empty()
    {
        return Err(
            "Extrude only supports the standard region, winding and original-face options".into(),
        );
    }
    let selected = selection(m, &args.geom.faces)?;
    let edges = args.geom.edges.iter().copied().collect::<BTreeSet<_>>();
    let mut closure = args.geom.clone();
    closure.complete(m)?;
    let mut remove = false;
    let mut interior = Vec::new();
    let mut walls = Vec::new();
    for &e in &closure.edges {
        let edge = &m.edges[e];
        if edge.link_faces.len() > 2 {
            return Err("Nonmanifold extrusion region".into());
        }
        let mut links = edge
            .link_loops
            .iter()
            .copied()
            .filter(|&l| selected.contains(&m.loops[l].face));
        let source = links.next();
        if links.next().is_some() {
            interior.push(e);
            continue;
        }
        if source.is_some()
            && edge.link_faces.len() > 1
            && edges.contains(&e)
            && !args.use_keep_orig
        {
            remove = true
        }
        if source.is_none() && !edge.link_loops.is_empty() {
            return Err("Use extrude_edge_only for edges on unselected faces".into());
        }
        walls.push((e, source));
    }
    let dup = duplicate(
        m,
        DuplicateArgs {
            geom: args.geom,
            ..Default::default()
        },
    )?;
    for (e, source) in walls {
        let [a, b] = source
            .map(|l| [m.loops[l].vert, m.loops[m.loops[l].link_loop_next].vert])
            .unwrap_or(m.edges[e].verts);
        wall(
            m,
            [a, b, dup.vert_map[&b], dup.vert_map[&a]],
            source,
            args.use_normal_flip,
            false,
        )?;
    }
    for (&a, &b) in &dup.isovert_map {
        m.edges_mut().new([a, b])?;
    }
    if remove {
        for f in selected {
            m.faces_mut().remove(f)?
        }
        for e in interior {
            if m.edges[e].link_faces.is_empty() {
                m.edges_mut().remove(e)?
            }
        }
        for v in closure.verts {
            if m.verts[v].link_edges.is_empty() {
                m.verts_mut().remove(v)?
            }
        }
    } else if !args.skip_input_flip {
        for f in selected {
            m.normal_flip(f)
        }
    }
    Ok(ExtrudeResult { geom: dup.geom })
}

/// Planar shells offset inward, retaining the original outward cap.
pub fn solidify(m: &mut BMesh, args: SolidifyArgs) -> Result<ExtrudeResult> {
    if !args.thickness.is_finite() {
        return Err("Nonfinite thickness".into());
    }
    let selected = selection(m, &args.geom.faces)?;
    if selected.is_empty() {
        return Err("Solidify expects faces".into());
    }
    let mut closure = Geometry {
        faces: args.geom.faces.clone(),
        ..Default::default()
    };
    closure.complete(m)?;
    if args.geom.verts.iter().any(|v| !closure.verts.contains(v))
        || args.geom.edges.iter().any(|e| !closure.edges.contains(e))
    {
        return Err("Solidify does not support loose elements".into());
    }
    m.normal_update();
    let n = m.faces[args.geom.faces[0]].normal;
    if n == Vec3::ZERO
        || selected
            .iter()
            .any(|&f| n.dot(m.faces[f].normal) < 1. - 1e-6)
        || closure
            .edges
            .iter()
            .any(|&e| m.edges[e].link_faces.len() > 2)
    {
        return Err("Solidify currently requires consistently oriented planar faces".into());
    }
    for &f in &selected {
        m.normal_flip(f)
    }
    let out = extrude_face_region(
        m,
        ExtrudeFaceRegionArgs {
            geom: args.geom,
            use_keep_orig: true,
            ..Default::default()
        },
    )?;
    for &v in &out.geom.verts {
        m.verts[v].co -= n * args.thickness
    }
    m.normal_update();
    Ok(out)
}

#[derive(Default)]
pub struct InsetRegionArgs {
    pub faces: Vec<usize>,
    pub faces_exclude: Vec<usize>,
    pub use_boundary: bool,
    pub use_even_offset: bool,
    pub use_interpolate: bool,
    pub use_relative_offset: bool,
    pub use_edge_rail: bool,
    pub thickness: f32,
    pub depth: f32,
    pub use_outset: bool,
}

#[derive(Default)]
pub struct InsetIndividualArgs {
    pub faces: Vec<usize>,
    pub thickness: f32,
    pub depth: f32,
    pub use_even_offset: bool,
    pub use_interpolate: bool,
    pub use_relative_offset: bool,
}

pub fn inset_individual(m: &mut BMesh, args: InsetIndividualArgs) -> Result<FaceResult> {
    if args.use_relative_offset {
        return Err("Relative inset offset is unsupported".into());
    }
    let faces = selection(m, &args.faces)?;
    let mut output = FaceResult::default();
    m.normal_update();
    for f in faces {
        let options = InsetRegionArgs {
            faces: vec![f],
            thickness: args.thickness,
            depth: args.depth,
            use_boundary: true,
            use_even_offset: args.use_even_offset,
            use_interpolate: args.use_interpolate,
            ..Default::default()
        };
        output.faces.extend(inset(m, &options, true)?.faces);
    }
    m.normal_update();
    Ok(output)
}

pub fn inset_region(m: &mut BMesh, args: InsetRegionArgs) -> Result<FaceResult> {
    if args.use_relative_offset
        || args.use_edge_rail
        || args.use_outset
        || !args.faces_exclude.is_empty()
    {
        return Err(
            "Relative, edge-rail, outset and exclusion inset options are unsupported".into(),
        );
    }
    m.normal_update();
    let out = inset(m, &args, false)?;
    m.normal_update();
    Ok(out)
}

pub(super) type UV = Vec<Vec2>;

pub(super) fn uv(m: &BMesh, l: usize) -> UV {
    (0..m.loops.layers.uv.len())
        .map(|k| m.loops[l][k].uv)
        .collect()
}
pub(super) fn set_uv(m: &mut BMesh, l: usize, values: &UV) {
    for (k, &v) in values.iter().enumerate() {
        m.loops[l][k].uv = v
    }
}

/// Planar mean-value weights. Evaluate each source polygon separately to
/// retain different UV islands at a geometric vertex.
pub(super) fn interpolate(m: &BMesh, f: usize, p: Vec3) -> UV {
    let face = &m.faces[f];
    let n = face.verts.len();
    let offsets = face
        .verts
        .iter()
        .map(|&v| m.verts[v].co - p)
        .collect::<Vec<_>>();
    let mut half = Vec::with_capacity(n);
    for i in 0..n {
        let a = offsets[i];
        let b = offsets[(i + 1) % n];
        if a.length_squared() < 1e-16 {
            return uv(m, face.loops[i]);
        }
        let sin = face.normal.dot(a.cross(b));
        let denom = a.length() * b.length() + a.dot(b);
        if denom.abs() < 1e-7 * a.length() * b.length() || b.length_squared() < 1e-16 {
            let t = a.length() / (a.length() + b.length());
            let mut start = uv(m, face.loops[i]);
            for (value, end) in start.iter_mut().zip(uv(m, face.loops[(i + 1) % n])) {
                *value = value.lerp(end, t);
            }
            return start;
        }
        half.push(sin / denom);
    }
    let mut sum = 0.;
    let mut out = vec![Vec2::ZERO; m.loops.layers.uv.len()];
    for i in 0..n {
        let w = (half[(i + n - 1) % n] + half[i]) / offsets[i].length();
        for (k, dst) in out.iter_mut().enumerate() {
            *dst += m.loops[face.loops[i]][k].uv * w
        }
        sum += w;
    }
    if sum.abs() < 1e-12 {
        return uv(m, face.loops[0]);
    }
    for dst in &mut out {
        *dst /= sum
    }
    out
}

fn inset(m: &mut BMesh, args: &InsetRegionArgs, individual: bool) -> Result<FaceResult> {
    if !args.thickness.is_finite() || !args.depth.is_finite() {
        return Err("Nonfinite inset size".into());
    }
    let selected = selection(m, &args.faces)?;
    if selected.is_empty() {
        return Ok(FaceResult::default());
    }
    let n = m.faces[args.faces[0]].normal;
    if n == Vec3::ZERO
        || selected
            .iter()
            .any(|&f| m.faces[f].normal.dot(n) < 1. - 1e-6)
    {
        return Err("Region inset currently requires planar faces with consistent winding".into());
    }

    let mut rim = Vec::new();
    let mut open = false;
    let mut directions: BTreeMap<usize, Vec<Vec3>> = BTreeMap::new();
    let mut members = BTreeSet::new();
    for &f in &selected {
        let face = &m.faces[f];
        for j in 0..face.loops.len() {
            let i = if individual {
                j
            } else {
                (j + face.loops.len() - 1) % face.loops.len()
            };
            let edge = &m.edges[face.edges[i]];
            if edge.link_faces.len() > 2 && !individual {
                return Err("Nonmanifold inset".into());
            }
            let a = face.verts[i];
            let b = face.verts[(i + 1) % face.verts.len()];
            members.insert(a);
            if edge
                .link_faces
                .iter()
                .filter(|g| selected.contains(g))
                .count()
                != 1
            {
                continue;
            }
            if edge.link_faces.len() == 1 {
                open = true;
                if !args.use_boundary {
                    continue;
                }
            }
            let dir = n
                .cross(m.verts[b].co - m.verts[a].co)
                .try_normalize()
                .ok_or("Degenerate inset edge")?;
            directions.entry(a).or_default().push(dir);
            directions.entry(b).or_default().push(dir);
            rim.push((f, i, a, b));
        }
    }
    if rim.is_empty() {
        return Ok(FaceResult::default());
    }
    if directions.values().any(|dirs| dirs.len() != 2) {
        return Err(
            "Inset requires complete boundary cycles. Enable use_boundary for open borders".into(),
        );
    }
    let mut shift = BTreeMap::new();
    for (&v, dirs) in &directions {
        let axis = (dirs[0] + dirs[1])
            .try_normalize()
            .ok_or("Degenerate rim corner")?;
        let distance = if args.use_even_offset {
            args.thickness / axis.dot(dirs[0])
        } else {
            args.thickness
        };
        if !distance.is_finite() {
            return Err("Nonfinite rim offset".into());
        }
        shift.insert(v, axis * distance);
    }

    let mut old_uv = BTreeMap::new();
    let mut new_uv = BTreeMap::new();
    for &f in &selected {
        let mut attrs = Vec::new();
        let mut moved = Vec::new();
        for &l in &m.faces[f].loops {
            let v = m.loops[l].vert;
            let before = uv(m, l);
            let after = if args.use_interpolate && !before.is_empty() {
                interpolate(
                    m,
                    f,
                    m.verts[v].co + shift.get(&v).copied().unwrap_or_default(),
                )
            } else {
                before.clone()
            };
            attrs.push(before);
            moved.push(after);
        }
        old_uv.insert(f, attrs);
        new_uv.insert(f, moved);
    }

    // Individual insets always split off a new central face loop. A region
    // fully surrounded by unselected faces splits the surrounding ring instead.
    let move_neighbours = !individual && !open;
    let mut split = BTreeMap::new();
    for &(_, _, a, b) in &rim {
        for v in [a, b] {
            split.entry(v).or_insert_with(|| m.verts.new(m.verts[v].co));
        }
    }
    let affected = if move_neighbours {
        directions
            .keys()
            .flat_map(|&v| m.verts[v].link_faces.iter().copied())
            .filter(|f| !selected.contains(f))
            .collect()
    } else {
        selected.clone()
    };
    let mut cleanup = BTreeSet::new();
    for f in affected {
        let face = m.faces[f].clone();
        let saved = face.loops.iter().map(|&l| uv(m, l)).collect::<Vec<_>>();
        let verts = face
            .verts
            .iter()
            .map(|v| *split.get(v).unwrap_or(v))
            .collect::<Vec<_>>();
        if verts == face.verts {
            continue;
        }
        m.replace_face(f, &verts)?;
        for (i, attr) in saved.iter().enumerate() {
            set_uv(m, m.faces[f].loops[i], attr);
            let e = face.edges[i];
            let next = m.faces[f].edges[i];
            m.edges[next].smooth = m.edges[e].smooth;
            m.edges[next].seam = m.edges[e].seam;
            cleanup.insert(e);
        }
    }
    for &f in &selected {
        for (i, value) in new_uv[&f].iter().enumerate() {
            set_uv(m, m.faces[f].loops[i], value)
        }
    }
    for &v in &members {
        let id = if move_neighbours {
            v
        } else {
            *split.get(&v).unwrap_or(&v)
        };
        m.verts[id].co += shift.get(&v).copied().unwrap_or_default() + n * args.depth;
    }
    let mut out = FaceResult::default();
    for (f, i, a, b) in rim {
        let j = (i + 1) % m.faces[f].loops.len();
        let mut vs = [a, b, split[&b], split[&a]];
        let mut attrs = [
            &old_uv[&f][i],
            &old_uv[&f][j],
            &new_uv[&f][j],
            &new_uv[&f][i],
        ];
        if move_neighbours {
            vs = [split[&a], split[&b], b, a]
        }
        if !individual {
            vs.rotate_left(2);
            attrs.rotate_left(2)
        }
        let id = m.faces_mut().new(&vs)?;
        copy_face(m, f, id);
        for (k, attr) in attrs.iter().enumerate() {
            set_uv(m, m.faces[id].loops[k], attr)
        }
        out.faces.push(id);
    }
    for e in cleanup {
        if m.edges[e].link_faces.is_empty() {
            m.edges_mut().remove(e)?
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn strip() -> BMesh {
        let mut m = BMesh::default();
        for y in 0..2 {
            for x in 0..3 {
                m.verts.new(Vec3::new(x as f32, y as f32, 0.));
            }
        }
        let layer = m.loops.layers.uv.verify();
        for i in 0..2 {
            let f = m.faces_mut().new(&[i, i + 1, i + 4, i + 3]).unwrap();
            m.faces[f].material_index = i + 2;
            for &l in &m.faces[f].loops {
                let co = m.verts[m.loops[l].vert].co;
                m.loops[l][layer].uv = co.truncate();
            }
        }
        m.normal_update();
        m
    }

    // Reference cases from Blender 5.3.1 (6dba84d904e6). Blender traverses
    // the region boundary via a pointer hash, so compare wall topology as a set.
    #[test]
    fn region_extrudes_connected_faces_without_motion() -> Result<()> {
        let mut m = strip();
        let old = m.verts.iter().map(|v| v.co).collect::<Vec<_>>();
        let out = extrude_face_region(
            &mut m,
            ExtrudeFaceRegionArgs {
                geom: Geometry {
                    faces: vec![0, 1],
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        assert_eq!(out.geom.verts.len(), 6);
        assert_eq!(out.geom.edges.len(), 7);
        assert_eq!(out.geom.faces, vec![2, 3]);
        assert_eq!(m.faces.len(), 10);
        assert_eq!(m.faces[0].verts, [0, 3, 4, 1]);
        assert_eq!(m.faces[2].verts, [6, 7, 8, 9]);
        assert_eq!(m.faces[3].verts, [7, 10, 11, 8]);
        for &v in &out.geom.verts {
            assert!(old.contains(&m.verts[v].co))
        }
        for f in m.faces.iter() {
            for &l in &f.loops {
                assert_eq!(m.loops[l][0].uv, m.verts[m.loops[l].vert].co.truncate())
            }
        }
        let shift = Vec3::Z;
        for v in out.geom.verts {
            m.verts[v].co += shift
        }
        m.normal_update();
        assert_eq!(m.faces[2].normal, Vec3::Z);
        assert!(m.edges.iter().all(|e| e.link_faces.len() == 2));
        Ok(())
    }

    #[test]
    fn separate_faces_delete_originals_and_keep_materials() -> Result<()> {
        let mut m = strip();
        let out = extrude_discrete_faces(
            &mut m,
            ExtrudeDiscreteFacesArgs {
                faces: vec![0, 1],
                ..Default::default()
            },
        )?;
        assert_eq!(m.verts.len(), 14);
        assert_eq!(m.faces.len(), 10);
        assert_eq!(out.faces.len(), 2);
        assert!(!m.faces.contains(0) && !m.faces.contains(1));
        assert_eq!(m.faces[out.faces[0]].material_index, 2);
        assert_eq!(m.faces[out.faces[1]].material_index, 3);
        assert_eq!(m.faces[out.faces[0] + 1].verts, [1, 7, 6, 0]);
        Ok(())
    }

    #[test]
    fn default_region_ignores_open_edges_but_individual_insets_each_face() -> Result<()> {
        let mut m = strip();
        let out = inset_region(
            &mut m,
            InsetRegionArgs {
                faces: vec![0, 1],
                thickness: 0.2,
                ..Default::default()
            },
        )?;
        assert!(out.faces.is_empty());
        let out = inset_individual(
            &mut m,
            InsetIndividualArgs {
                faces: vec![0, 1],
                thickness: 0.2,
                ..Default::default()
            },
        )?;
        assert_eq!(out.faces.len(), 8);
        assert_eq!(m.faces[0].verts, [6, 7, 8, 9]);
        assert_eq!(m.faces[1].verts, [10, 11, 12, 13]);
        assert_eq!(m.faces[out.faces[0]].verts, [0, 1, 7, 6]);
        assert!((m.verts[6].co - Vec3::new(0.14142136, 0.14142136, 0.)).length() < 1e-6);
        Ok(())
    }

    #[test]
    fn region_interpolates_uvs_and_only_builds_a_perimeter() -> Result<()> {
        let mut m = strip();
        let out = inset_region(
            &mut m,
            InsetRegionArgs {
                faces: vec![0, 1],
                thickness: 0.1,
                depth: 0.2,
                use_interpolate: true,
                use_boundary: true,
                ..Default::default()
            },
        )?;
        assert_eq!(out.faces.len(), 6);
        assert_eq!(m.faces[0].verts, [7, 8, 9, 6]);
        assert_eq!(m.faces[1].verts, [8, 10, 11, 9]);
        assert_eq!(m.edges.len(), 19);
        assert_eq!(m.verts[8].co, Vec3::new(1., 0.1, 0.2));
        for l in m.loops.iter() {
            assert!((m.verts[l.vert].co.truncate() - l[0].uv).length() < 1e-5)
        }
        Ok(())
    }

    #[test]
    fn edge_and_point_extrusion_only_return_their_output_elements() -> Result<()> {
        let mut m = strip();
        let edge = m.faces[0].edges[0];
        let out = extrude_edge_only(
            &mut m,
            ExtrudeEdgeOnlyArgs {
                edges: vec![edge],
                ..Default::default()
            },
        )?;
        assert_eq!(out.geom.edges.len(), 1);
        assert_eq!(out.geom.verts, [6, 7]);
        assert_eq!(m.faces[out.geom.faces[0]].verts, [1, 0, 6, 7]);
        let out = extrude_vert_indiv(
            &mut m,
            ExtrudeVertIndivArgs {
                verts: vec![0],
                ..Default::default()
            },
        )?;
        assert_eq!(out.verts, [8]);
        assert_eq!(m.edges[out.edges[0]].verts, [0, 8]);
        Ok(())
    }

    #[test]
    fn solidify_offsets_inward_and_keeps_outward_winding() -> Result<()> {
        let mut m = strip();
        let out = solidify(
            &mut m,
            SolidifyArgs {
                geom: Geometry {
                    faces: vec![0, 1],
                    ..Default::default()
                },
                thickness: 0.2,
            },
        )?;
        assert_eq!(m.faces[0].normal, Vec3::Z);
        assert_eq!(m.faces[out.geom.faces[0]].normal, Vec3::NEG_Z);
        assert_eq!(m.verts[6].co, Vec3::new(0., 0., -0.2));
        assert_eq!(m.verts[7].co, Vec3::new(0., 1., -0.2));
        Ok(())
    }
}
