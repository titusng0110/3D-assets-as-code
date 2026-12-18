pub use super::cleanup::*;
pub use super::extrude::*;
pub use super::primitives::*;
pub use super::subdivision::*;
pub use super::utils::{
    BisectEdgesArgs, BisectEdgesResult, BisectPlaneArgs, BisectPlaneResult, bisect_edges,
    bisect_plane,
};
pub use super::{fill::*, organic::*};

use super::{
    ops::{DuplicateArgs, Geometry, duplicate},
    types::BMesh,
};
use crate::Result;
use glam::{Mat4, Quat, Vec3};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct SpinArgs {
    pub geom: Geometry,
    pub cent: Vec3,
    pub axis: Vec3,
    pub dvec: Vec3,
    pub angle: f32,
    pub space: Mat4,
    pub steps: usize,
    pub use_merge: bool,
    pub use_normal_flip: bool,
    pub use_duplicate: bool,
}
pub struct SpinResult {
    pub geom_last: Geometry,
}
pub fn spin(m: &mut BMesh, a: SpinArgs) -> Result<SpinResult> {
    let mut g = a.geom;
    g.complete(m)?;
    if a.steps == 0 {
        return Ok(SpinResult {
            geom_last: Geometry::default(),
        });
    }
    if !a.use_duplicate && !g.faces.is_empty() {
        return Err("spin extrusion supports vertex and edge profiles".into());
    }
    if a.space.determinant() == 0. || !a.angle.is_finite() || a.axis.length_squared() == 0. {
        return Err("spin requires an axis and invertible space".into());
    }
    if a.use_merge && (a.steps < 3 || a.use_duplicate) {
        return Err("spin merge requires a closed extrusion of at least three steps".into());
    }
    g.verts.sort_unstable();
    g.edges.sort_unstable();
    let initial = g.clone();
    let mut delta = a.dvec;
    let step = Quat::from_axis_angle(a.axis.normalize(), a.angle / a.steps as f32);
    let inv = a.space.inverse();
    for i in 1..=a.steps {
        let closing = a.use_merge && i == a.steps;
        let (next, map) = if closing {
            (
                initial.clone(),
                g.verts
                    .iter()
                    .copied()
                    .zip(initial.verts.iter().copied())
                    .collect::<BTreeMap<_, _>>(),
            )
        } else {
            let result = duplicate(
                m,
                DuplicateArgs {
                    geom: g.clone(),
                    ..Default::default()
                },
            )?;
            for &v in &result.geom.verts {
                let p = a.space.transform_point3(m.verts[v].co);
                m.verts[v].co = inv.transform_point3(step * (p - a.cent) + a.cent + delta);
            }
            delta = step * delta;
            (result.geom, result.vert_map)
        };
        if !a.use_duplicate {
            for &e in &g.edges {
                let edge = &m.edges[e];
                let [p, q] = if let Some(&l) = edge.link_loops.first() {
                    [m.loops[m.loops[l].link_loop_next].vert, m.loops[l].vert]
                } else {
                    edge.verts
                };
                let mut vs = [p, q, map[&q], map[&p]];
                if a.use_normal_flip {
                    vs.reverse()
                }
                let src = edge.link_faces.first().copied();
                let f = m.faces_mut().new(&vs)?;
                if let Some(s) = src {
                    m.faces[f].material_index = m.faces[s].material_index;
                    m.faces[f].smooth = m.faces[s].smooth;
                }
            }
            for &v in &g.verts {
                if !g.edges.iter().any(|&id| m.edges[id].verts.contains(&v)) {
                    m.edges_mut().new([v, map[&v]])?;
                }
            }
        }
        g = next;
    }
    Ok(SpinResult { geom_last: g })
}
#[derive(Default)]
pub struct RegionExtendArgs {
    pub geom: Geometry,
    pub use_contract: bool,
    pub use_faces: bool,
    pub use_face_step: bool,
}
pub struct RegionExtendResult {
    pub geom: Geometry,
}
pub fn region_extend(m: &BMesh, a: RegionExtendArgs) -> Result<RegionExtendResult> {
    let mut faces = BTreeSet::new();
    let mut edges = BTreeSet::new();
    let mut verts = BTreeSet::new();
    let g = a.geom;
    let mut validate = g.clone();
    validate.complete(m)?;
    let selected = g.faces.iter().copied().collect::<BTreeSet<_>>();
    if a.use_faces {
        for &f in &g.faces {
            let face = &m.faces[f];
            let mut visit = |other: usize| {
                if !selected.contains(&other) {
                    faces.insert(if a.use_contract { f } else { other });
                }
            };
            if a.use_face_step {
                for &v in &face.verts {
                    for &p in &m.verts[v].link_faces {
                        visit(p)
                    }
                }
            } else {
                for &e in &face.edges {
                    for &p in &m.edges[e].link_faces {
                        visit(p)
                    }
                }
            }
        }
    } else {
        let sel = g.edges.iter().copied().collect::<BTreeSet<_>>();
        for &v in &g.verts {
            if !m.verts[v].link_edges.iter().any(|e| !sel.contains(e)) {
                continue;
            }
            if a.use_contract {
                verts.insert(v);
                edges.extend(m.verts[v].link_edges.iter().copied());
            } else if a.use_face_step {
                for &f in &m.verts[v].link_faces {
                    if !selected.contains(&f) {
                        faces.insert(f);
                        edges.extend(m.faces[f].edges.iter().copied());
                        verts.extend(m.faces[f].verts.iter().copied());
                    }
                }
            } else {
                for &e in &m.verts[v].link_edges {
                    if !sel.contains(&e) {
                        edges.insert(e);
                        verts.insert(m.edges[e].other_vert(v).unwrap());
                    }
                }
            }
        }
    }
    Ok(RegionExtendResult {
        geom: Geometry {
            verts: verts.into_iter().collect(),
            edges: edges.into_iter().collect(),
            faces: faces.into_iter().collect(),
        },
    })
}

#[derive(Default)]
pub struct ConvexHullArgs {
    pub input: Geometry,
    pub use_existing_faces: bool,
}
#[derive(Default)]
pub struct ConvexHullResult {
    pub geom: Geometry,
    pub geom_interior: Geometry,
    pub geom_unused: Geometry,
    pub geom_holes: Geometry,
}
/// Incremental oriented hull of a point cloud. Existing surface classification
/// is deliberately excluded until it can reproduce Blender's hole semantics.
pub fn convex_hull(m: &mut BMesh, mut a: ConvexHullArgs) -> Result<ConvexHullResult> {
    if a.use_existing_faces || !a.input.faces.is_empty() || !a.input.edges.is_empty() {
        return Err("convex_hull requires point cloud input".into());
    }
    a.input.complete(m)?;
    let ids = &a.input.verts;
    if ids.len() < 4 || ids.iter().any(|&i| !m.verts[i].link_edges.is_empty()) {
        return Err("need four or more loose vertices".into());
    }
    let p = |i: usize| m.verts[i].co.as_dvec3();
    let farthest = |score: &dyn Fn(usize) -> f64| {
        *ids.iter()
            .max_by(|&&i, &&j| score(i).total_cmp(&score(j)))
            .unwrap()
    };
    let x = ids[0];
    let y = farthest(&|i| p(i).distance_squared(p(x)));
    let z = farthest(&|i| (p(i) - p(x)).cross(p(y) - p(x)).length_squared());
    let normal = |[a, b, c]: [usize; 3]| (p(b) - p(a)).cross(p(c) - p(a)).normalize_or_zero();
    let w = farthest(&|i| normal([x, y, z]).dot(p(i) - p(x)).abs());
    let center = (p(x) + p(y) + p(z) + p(w)) * 0.25;
    let eps = p(x).distance(p(y)) * 1e-8;
    if normal([x, y, z]).dot(p(w) - p(x)).abs() <= eps {
        return Err("coplanar hull unsupported".into());
    }
    let orient = |mut t: [usize; 3]| {
        if normal(t).dot(center - p(t[0])) > 0. {
            t.swap(1, 2)
        }
        t
    };
    let mut triangles = vec![[x, y, z], [x, y, w], [x, z, w], [y, z, w]]
        .into_iter()
        .map(orient)
        .collect::<Vec<_>>();
    for &v in ids {
        let mut horizon = BTreeSet::new();
        triangles.retain(|&t| {
            if normal(t).dot(p(v) - p(t[0])) <= eps {
                return true;
            }
            for j in 0..3 {
                let (a, b) = (t[j], t[(j + 1) % 3]);
                if !horizon.remove(&(b, a)) {
                    horizon.insert((a, b));
                }
            }
            false
        });
        triangles.extend(horizon.into_iter().map(|(a, b)| orient([a, b, v])));
    }
    let mut r = ConvexHullResult::default();
    for t in triangles {
        r.geom.faces.push(m.faces_mut().new(&t)?);
    }
    r.geom.complete(m)?;
    r.geom.verts.sort_unstable();
    r.geom.edges.sort_unstable();
    r.geom_interior.verts = ids
        .iter()
        .filter(|&&v| m.verts[v].link_edges.is_empty())
        .copied()
        .collect();
    r.geom_unused = r.geom_interior.clone();
    m.normal_update();
    Ok(r)
}
pub use super::utils::{
    ConnectVertPairArgs, ConnectVertPairResult, ConnectVertsArgs, ConnectVertsResult, SplitArgs,
    SplitEdgesArgs, SplitEdgesResult, SplitResult, connect_vert_pair, connect_verts, split,
    split_edges,
};

#[derive(Default)]
pub struct WireframeArgs {
    pub faces: Vec<usize>,
    pub thickness: f32,
    pub offset: f32,
    pub use_replace: bool,
    pub use_boundary: bool,
    pub use_even_offset: bool,
    pub use_crease: bool,
    pub crease_weight: f32,
    pub use_relative_offset: bool,
    pub material_offset: i32,
}
pub fn wireframe(m: &mut BMesh, a: WireframeArgs) -> Result<FaceResult> {
    if a.use_crease
        || a.use_relative_offset
        || a.material_offset != 0
        || !m.loops.layers.uv.is_empty()
    {
        return Err(
            "wireframe does not support creases, relative width, material offsets or UVs".into(),
        );
    }
    let mut g = Geometry {
        faces: a.faces,
        ..Default::default()
    };
    g.complete(m)?;
    m.normal_update();
    if g.faces
        .iter()
        .any(|&f| m.faces[f].loops.iter().any(|&l| !m.loops[l].is_convex(m)))
    {
        return Err("wireframe requires convex polygons".into());
    }
    let selected = g.faces.iter().copied().collect::<BTreeSet<_>>();
    let outside = |e: usize| {
        m.edges[e]
            .link_faces
            .iter()
            .filter(|f| selected.contains(f))
            .count()
            == 1
    };
    let boundary = g
        .edges
        .iter()
        .copied()
        .filter(|&e| outside(e))
        .collect::<BTreeSet<_>>();
    if a.use_boundary
        && g.verts.iter().any(|&v| {
            m.verts[v]
                .link_edges
                .iter()
                .filter(|e| boundary.contains(e))
                .count()
                > 2
        })
    {
        return Err("wireframe boundary has branches".into());
    }
    let mut rails = BTreeMap::new();
    let mut outer = BTreeMap::new();
    let half = a.thickness * 0.5;
    g.verts.sort_unstable();
    for &v in &g.verts {
        let pos = m.verts[v].co;
        let normal = m.verts[v].normal;
        let pair = [-1., 1.].map(|k| m.verts.new(pos + normal * (k + a.offset) * half));
        rails.insert(v, pair);
    }
    let mut faces = vec![];
    for &f in &g.faces {
        let poly = m.faces[f].clone();
        let mut inner = vec![];
        for (j, &l) in poly.loops.iter().enumerate() {
            let v = poly.verts[j];
            let pos = m.verts[v].co;
            let dir = m.loops[l].calc_tangent(m);
            let dist = if a.use_even_offset {
                half / (0.5 * m.loops[l].calc_angle(m)).sin().max(1e-6)
            } else {
                half
            };
            inner.push(m.verts.new(pos + dir * dist));
            if a.use_boundary {
                for u in [v, poly.verts[(j + 1) % poly.verts.len()]] {
                    if !boundary.contains(&poly.edges[j]) || outer.contains_key(&u) {
                        continue;
                    }
                    let base = m.verts[u].co;
                    let mut delta = Vec3::ZERO;
                    for &e in &m.verts[u].link_edges {
                        if boundary.contains(&e) {
                            let corner = m.edges[e]
                                .link_loops
                                .iter()
                                .find(|&&k| selected.contains(&m.loops[k].face))
                                .unwrap();
                            delta -= m.edges[e].calc_tangent(m, *corner)?;
                        }
                    }
                    let scale = if a.use_even_offset {
                        2. * half / delta.length_squared().max(1e-8)
                    } else {
                        half / delta.length().max(1e-8)
                    };
                    outer.insert(u, m.verts.new(base + delta * scale));
                }
            }
        }
        for (i, &v) in poly.verts.iter().enumerate() {
            let j = (i + 1) % poly.verts.len();
            let w = poly.verts[j];
            let [lo, hi] = rails[&v];
            let [lo2, hi2] = rails[&w];
            let mut add = |p: [usize; 4]| -> Result<()> {
                let id = m.faces_mut().new(&p)?;
                m.faces[id].material_index = poly.material_index;
                m.faces[id].smooth = poly.smooth;
                faces.push(id);
                Ok(())
            };
            add([inner[i], inner[j], lo2, lo])?;
            add([inner[j], inner[i], hi, hi2])?;
            if a.use_boundary && boundary.contains(&poly.edges[i]) {
                add([outer[&w], outer[&v], lo, lo2])?;
                add([outer[&v], outer[&w], hi2, hi])?;
            }
        }
    }
    if a.use_replace {
        for f in g.faces {
            m.faces_mut().remove(f)?;
        }
        for e in g.edges {
            if m.edges[e].is_wire() {
                m.edges_mut().remove(e)?;
            }
        }
        for v in g.verts {
            if m.verts[v].link_edges.is_empty() {
                m.verts_mut().remove(v)?;
            }
        }
    }
    m.normal_update();
    Ok(FaceResult { faces })
}
#[derive(Default)]
pub struct OffsetEdgeloopsArgs {
    pub edges: Vec<usize>,
    pub use_cap_endpoint: bool,
}
pub struct OffsetEdgeloopsResult {
    pub edges: Vec<usize>,
}
pub fn offset_edgeloops(m: &mut BMesh, a: OffsetEdgeloopsArgs) -> Result<OffsetEdgeloopsResult> {
    // Split each unselected spoke at the selected endpoint, then cut a
    // parallel strip through each incident face. Edge-slide is a separate edit.
    let mut g = Geometry {
        edges: a.edges,
        ..Default::default()
    };
    g.complete(m)?;
    let selected = g.edges.iter().copied().collect::<BTreeSet<_>>();
    let mut strips = vec![];
    let mut cuts = BTreeMap::new();
    for &v in &g.verts {
        let span = m.verts[v]
            .link_edges
            .iter()
            .filter(|e| selected.contains(e))
            .count();
        if span > 2 || a.use_cap_endpoint && span == 1 && !m.verts[v].is_boundary(m) {
            return Err(
                "offset only accepts nonbranching loops with uncapped or boundary ends".into(),
            );
        }
    }
    for &e in &g.edges {
        for &l in &m.edges[e].link_loops {
            let lp = &m.loops[l];
            let f = lp.face;
            let a = (lp.vert, m.loops[lp.link_loop_prev].edge);
            let b = (
                m.loops[lp.link_loop_next].vert,
                m.loops[lp.link_loop_next].edge,
            );
            if m.faces[f]
                .edges
                .iter()
                .filter(|id| selected.contains(id))
                .count()
                != 1
            {
                return Err("offset requires one selected edge per incident face".into());
            }
            strips.push((f, a, b));
            cuts.insert(a, 0usize);
            cuts.insert(b, 0usize);
        }
    }
    for (&(v, e), id) in &mut cuts {
        let other = m.edges[e]
            .other_vert(v)
            .ok_or("offset endpoint no longer belongs to its edge")?;
        *id = super::utils::edge_split(m, e, other, 1.)?.1;
    }
    let mut edges = vec![];
    for (f, a, b) in strips {
        let x = cuts[&a];
        let y = cuts[&b];
        super::utils::face_split(m, f, x, y, Default::default())?;
        edges.push(m.edges.get([x, y]).ok_or("failed to cut strip")?);
    }
    Ok(OffsetEdgeloopsResult { edges })
}
pub use super::utils::{
    ConnectVertsConcaveArgs, ConnectVertsConcaveResult, ConnectVertsNonplanarArgs,
    ConnectVertsNonplanarResult, connect_verts_concave, connect_verts_nonplanar,
};
