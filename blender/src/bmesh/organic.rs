// SPDX-FileCopyrightText: 2007, 2023, 2026 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Static subset of Blender 6dba84d904e6. Reference operators bmo_utils,
//! bmo_planar_faces, bmo_flatten, bmo_relax_edge_loops, bmo_space_edge_loops_evenly,
//! bmo_smooth_laplacian and bmo_circularize.

use super::{ops::Geometry, types::BMesh};
use crate::Result;
use glam::{Mat3, Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub struct SmoothVertArgs {
    pub verts: Vec<usize>,
    pub factor: f32,
    pub mirror_clip_x: bool,
    pub mirror_clip_y: bool,
    pub mirror_clip_z: bool,
    pub clip_dist: f32,
    pub use_axis_x: bool,
    pub use_axis_y: bool,
    pub use_axis_z: bool,
}
fn update(m: &mut BMesh, v: usize, p: Vec3, factor: f32, locks: [bool; 3]) {
    let co = &mut m.verts[v].co;
    for i in 0..3 {
        if !locks[i] {
            co[i] = co[i] * (1.0 - factor) + p[i] * factor;
        }
    }
}

pub fn smooth_vert(m: &mut BMesh, a: SmoothVertArgs) -> Result<()> {
    let mut coordinates = Vec::with_capacity(a.verts.len());
    let clips = [a.mirror_clip_x, a.mirror_clip_y, a.mirror_clip_z];
    for &v in &a.verts {
        if !m.verts.contains(v) {
            return Err("invalid smooth vertex".into());
        }
        let vertex = &m.verts[v];
        let mut point = vertex.co;
        if !vertex.link_edges.is_empty() {
            let mean = vertex
                .link_edges
                .iter()
                .map(|&e| m.verts[m.edges[e].other_vert(v).unwrap()].co)
                .sum::<Vec3>()
                / vertex.link_edges.len() as f32;
            point = point.lerp(mean, a.factor);
            for i in 0..3 {
                if clips[i] && vertex.co[i].abs() <= a.clip_dist {
                    point[i] = 0.;
                }
            }
        }
        coordinates.push(point);
    }
    for (id, p) in a.verts.into_iter().zip(coordinates) {
        update(m, id, p, 1., [!a.use_axis_x, !a.use_axis_y, !a.use_axis_z]);
    }
    m.normal_update();
    Ok(())
}

#[derive(Default)]
pub struct PlanarFacesArgs {
    pub faces: Vec<usize>,
    pub iterations: usize,
    pub factor: f32,
}
pub struct PlanarFacesResult {
    pub geom: Geometry,
}
pub fn planar_faces(m: &mut BMesh, a: PlanarFacesArgs) -> Result<PlanarFacesResult> {
    let mut planes = Vec::new();
    for f in a.faces {
        if !m.faces.contains(f) {
            return Err("invalid planar face".into());
        }
        let face = &m.faces[f];
        if face.verts.len() > 3 {
            planes.push((f, face.calc_center_median_weighted(m), face.normal));
        }
    }
    for _ in 0..a.iterations {
        let mut points = BTreeMap::new();
        for &(f, center, normal) in &planes {
            for &v in &m.faces[f].verts {
                let co = m.verts[v].co;
                let projection = co - (co - center).dot(normal) * normal;
                let (avg, count) = points.entry(v).or_insert((Vec3::ZERO, 0_u32));
                *count += 1;
                *avg = avg.lerp(projection, 1.0 / (*count as f32));
            }
        }
        let mut changed = false;
        for (v, (point, _)) in points {
            if point.distance_squared(m.verts[v].co) > 1e-10 {
                m.verts[v].co = m.verts[v].co.lerp(point, a.factor);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    m.normal_update();
    Ok(PlanarFacesResult {
        geom: Geometry::default(),
    })
}

#[derive(Default)]
pub struct FlattenArgs {
    pub geom: Geometry,
    pub factor: f32,
    pub method: i32,
    pub view_normal: Vec3,
    pub lock_x: bool,
    pub lock_y: bool,
    pub lock_z: bool,
}

fn newell(points: &[Vec3]) -> Vec3 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&p, &q)| p.cross(q))
        .sum::<Vec3>()
        .normalize_or_zero()
}

// BM_verts_calc_normal_from_cloud_ex: take the two farthest independent
// directions, then refine the estimate in radial order.
fn cloud_normal(points: &mut [Vec3], center: Vec3) -> Vec3 {
    if points.len() < 3 {
        return Vec3::ZERO;
    }
    let a = *points
        .iter()
        .max_by(|p, q| {
            p.distance_squared(center)
                .total_cmp(&q.distance_squared(center))
        })
        .unwrap();
    let x = (a - center).normalize_or_zero();
    let project = |p: Vec3| p - center - x * x.dot(p - center);
    let b = *points
        .iter()
        .max_by(|&&p, &&q| {
            project(p)
                .length_squared()
                .total_cmp(&project(q).length_squared())
        })
        .unwrap();
    let y = project(b).normalize_or_zero();
    let opposite = |dir: Vec3| {
        *points
            .iter()
            .min_by(|&&p, &&q| p.dot(dir).total_cmp(&q.dot(dir)))
            .unwrap()
    };
    let estimate = (a - opposite(x)).cross(b - opposite(y)).normalize_or_zero();
    if estimate == Vec3::ZERO {
        return x.cross(y).normalize_or_zero();
    }
    let phase = |p: Vec3| (p - center).dot(y).atan2((p - center).dot(x));
    points.sort_by(|&p, &q| phase(p).total_cmp(&phase(q)));
    newell(points).try_normalize().unwrap_or(estimate)
}

pub fn flatten(m: &mut BMesh, a: FlattenArgs) -> Result<()> {
    if !(0..=2).contains(&a.method) {
        return Err("unsupported flatten method".into());
    }
    let mut faces: BTreeSet<_> = a.geom.faces.into_iter().collect();
    let mut edges: BTreeSet<_> = a.geom.edges.into_iter().collect();
    if faces.iter().any(|&f| !m.faces.contains(f)) || edges.iter().any(|&e| !m.edges.contains(e)) {
        return Err("invalid flatten geometry".into());
    }
    let mut groups = Vec::new();
    while let Some(seed) = faces.pop_first() {
        let mut todo = vec![seed];
        let mut verts = BTreeSet::new();
        let mut area = Vec3::ZERO;
        while let Some(f) = todo.pop() {
            let face = &m.faces[f];
            area += face.normal * face.calc_area(m);
            verts.extend(face.verts.iter().copied());
            for &e in &face.edges {
                edges.remove(&e);
                for &other in &m.edges[e].link_faces {
                    if faces.remove(&other) {
                        todo.push(other);
                    }
                }
            }
        }
        groups.push((verts, Some(area.try_normalize().unwrap_or(Vec3::Z))));
    }
    while let Some(seed) = edges.pop_first() {
        let mut todo = vec![seed];
        let mut verts = BTreeSet::new();
        while let Some(e) = todo.pop() {
            for v in m.edges[e].verts {
                verts.insert(v);
                for &other in &m.verts[v].link_edges {
                    if edges.remove(&other) {
                        todo.push(other);
                    }
                }
            }
        }
        groups.push((verts, None));
    }
    for (verts, area) in groups {
        let mut points = verts.iter().map(|&v| m.verts[v].co).collect::<Vec<_>>();
        let center = points.iter().copied().sum::<Vec3>() / points.len() as f32;
        let normal = match (a.method, area) {
            (2, _) => a.view_normal,
            (1, Some(n)) => n,
            _ => cloud_normal(&mut points, center),
        };
        for v in verts {
            let co = m.verts[v].co;
            update(
                m,
                v,
                co - normal.dot(co - center) * normal,
                a.factor,
                [a.lock_x, a.lock_y, a.lock_z],
            );
        }
    }
    m.normal_update();
    Ok(())
}

struct Chain {
    ids: Vec<usize>,
    closed: bool,
}
fn chains(m: &BMesh, ids: &[usize]) -> Result<Vec<Chain>> {
    let mut adjacent: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut remain = BTreeSet::new();
    for &e in ids {
        if !m.edges.contains(e) {
            return Err("invalid chain edge".into());
        }
        if remain.insert(e) {
            for v in m.edges[e].verts {
                adjacent.entry(v).or_default().push(e);
            }
        }
    }
    let mut result = Vec::new();
    // Traverse open spans between endpoints and junctions first.
    for junction in [true, false] {
        for (&start, links) in &adjacent {
            if (links.len() != 2) != junction {
                continue;
            }
            for &e in links.iter().rev() {
                if !remain.remove(&e) {
                    continue;
                }
                let mut ids = vec![start];
                let mut next = m.edges[e].other_vert(start).unwrap();
                while next != start {
                    ids.push(next);
                    if adjacent[&next].len() != 2 {
                        break;
                    }
                    let Some(&edge) = adjacent[&next].iter().find(|&&edge| remain.remove(&edge))
                    else {
                        break;
                    };
                    next = m.edges[edge].other_vert(next).unwrap();
                }
                if ids.len() > 2 {
                    result.push(Chain {
                        ids,
                        closed: next == start,
                    });
                }
            }
        }
    }
    Ok(result)
}

// Solve cubic knot curvatures. For closed chains eliminate the wrap terms
// by solving a second right hand side and applying the rank-one correction.
fn curvature(points: &[Vec3], lengths: &[f32], closed: bool) -> Vec<Vec3> {
    let n = points.len() - usize::from(closed);
    let mut lower = vec![0.; n];
    let mut diag = vec![1.; n];
    let mut upper = vec![0.; n];
    let mut rhs = vec![glam::Vec4::ZERO; n];
    for i in 0..n {
        if !closed && (i == 0 || i + 1 == n) {
            continue;
        }
        let prev = (i + n - 1) % n;
        let next = (i + 1) % n;
        let h = lengths[prev];
        let k = lengths[i];
        lower[i] = h;
        upper[i] = k;
        diag[i] = 2. * (h + k);
        rhs[i] =
            (3.0 * ((points[next] - points[i]) / k - (points[i] - points[prev]) / h)).extend(0.);
    }
    let gamma = -diag[0];
    let wrap = lower[0];
    if closed {
        diag[0] -= gamma;
        diag[n - 1] -= wrap * wrap / gamma;
        rhs[0].w = gamma;
        rhs[n - 1].w = wrap;
    }
    for i in 1..n {
        let k = lower[i] / diag[i - 1];
        diag[i] -= k * upper[i - 1];
        rhs[i] = rhs[i] - k * rhs[i - 1];
    }
    rhs[n - 1] /= diag[n - 1];
    for i in (0..n - 1).rev() {
        rhs[i] = (rhs[i] - upper[i] * rhs[i + 1]) / diag[i];
    }
    if closed {
        let correction = rhs[0] + (wrap / gamma) * rhs[n - 1];
        let factor = correction.truncate() / (1. + correction.w);
        let mut solved = rhs
            .into_iter()
            .map(|r| r.truncate() - r.w * factor)
            .collect::<Vec<_>>();
        solved.push(solved[0]);
        solved
    } else {
        rhs.into_iter().map(|r| r.truncate()).collect()
    }
}

fn interpolate(
    coords: &[Vec3],
    knots: &[f32],
    closed: bool,
    cubic: bool,
    samples: &[f32],
) -> Vec<Vec3> {
    let lengths = knots
        .windows(2)
        .map(|p| (p[1] - p[0]).max(1e-8))
        .collect::<Vec<_>>();
    let c = if cubic {
        curvature(coords, &lengths, closed)
    } else {
        vec![]
    };
    let mut i = 0;
    samples
        .iter()
        .map(|&t| {
            while i + 1 < lengths.len() && knots[i + 1] < t {
                i += 1;
            }
            let h = lengths[i];
            let d = t - knots[i];
            if !cubic {
                return coords[i].lerp(coords[i + 1], d / h);
            }
            let b = (coords[i + 1] - coords[i]) / h - h * (c[i + 1] + 2. * c[i]) / 3.;
            let k = (c[i + 1] - c[i]) / (3. * h);
            coords[i] + d * (b + d * (c[i] + d * k))
        })
        .collect()
}
fn is_cubic(mode: &str) -> Result<bool> {
    match mode {
        "CUBIC" => Ok(true),
        "LINEAR" => Ok(false),
        _ => Err("expected CUBIC or LINEAR interpolation".into()),
    }
}
pub struct SpaceEdgeLoopsEvenlyArgs<'a> {
    pub geom: Geometry,
    pub interpolation: &'a str,
    pub factor: f32,
    pub lock_x: bool,
    pub lock_y: bool,
    pub lock_z: bool,
}
impl Default for SpaceEdgeLoopsEvenlyArgs<'_> {
    fn default() -> Self {
        Self {
            geom: Geometry::default(),
            interpolation: "CUBIC",
            factor: 0.,
            lock_x: false,
            lock_y: false,
            lock_z: false,
        }
    }
}
pub fn space_edge_loops_evenly(m: &mut BMesh, a: SpaceEdgeLoopsEvenlyArgs) -> Result<()> {
    if !a.geom.verts.is_empty() || !a.geom.faces.is_empty() {
        return Err("expected only edges".into());
    }
    let cubic = is_cubic(a.interpolation)?;
    for chain in chains(m, &a.geom.edges)? {
        let mut coords = chain
            .ids
            .iter()
            .map(|&id| m.verts[id].co)
            .collect::<Vec<_>>();
        if chain.closed {
            coords.push(coords[0]);
        }
        let mut params = vec![0.0];
        for pair in coords.windows(2) {
            params.push(params.last().unwrap() + pair[0].distance(pair[1]));
        }
        let step = params.last().unwrap() / (coords.len() - 1) as f32;
        if step <= 1e-8 {
            continue;
        }
        let samples: Vec<_> = (0..chain.ids.len()).map(|j| j as f32 * step).collect();
        let positions = interpolate(&coords, &params, chain.closed, cubic, &samples);
        for (i, &id) in chain.ids.iter().enumerate() {
            if chain.closed || (i > 0 && i + 1 < chain.ids.len()) {
                update(
                    m,
                    id,
                    positions[i],
                    a.factor,
                    [a.lock_x, a.lock_y, a.lock_z],
                );
            }
        }
    }
    m.normal_update();
    Ok(())
}
pub struct RelaxEdgeLoopsArgs<'a> {
    pub geom: Geometry,
    pub interpolation: &'a str,
    pub iterations: usize,
    pub even_spacing: bool,
}
impl Default for RelaxEdgeLoopsArgs<'_> {
    fn default() -> Self {
        Self {
            geom: Geometry::default(),
            interpolation: "CUBIC",
            iterations: 0,
            even_spacing: false,
        }
    }
}
pub fn relax_edge_loops(m: &mut BMesh, a: RelaxEdgeLoopsArgs) -> Result<()> {
    if !a.geom.verts.is_empty() || !a.geom.faces.is_empty() {
        return Err("expected only edges".into());
    }
    let cubic = is_cubic(a.interpolation)?;
    let chains = chains(m, &a.geom.edges)?;
    for _ in 0..a.iterations {
        for chain in &chains {
            let mut order = chain.ids.clone();
            for phase in 0..2 {
                let extend = chain.closed && chain.ids.len() % 2 == phase;
                if extend {
                    order.insert(0, *order.last().unwrap());
                    order.push(order[1]);
                }
                let start = if extend { 0 } else { phase };
                let mut knots: Vec<_> = order.iter().copied().skip(start).step_by(2).collect();
                let mut points: Vec<_> = order
                    .iter()
                    .copied()
                    .take(order.len() - usize::from(!chain.closed))
                    .skip(start + 1)
                    .step_by(2)
                    .collect();
                if points.is_empty() {
                    continue;
                }
                if chain.closed {
                    if points.len() > 1 && points.first() == points.last() {
                        points.pop();
                    }
                    if knots.first() != knots.last() {
                        knots.push(knots[0]);
                    }
                }
                let coords = knots.iter().map(|&v| m.verts[v].co).collect::<Vec<_>>();
                let mut params = vec![0.];
                let mut samples = Vec::new();
                for (j, pair) in coords.windows(2).enumerate() {
                    let last = params[j];
                    let mut end = last + pair[0].distance(pair[1]);
                    if j < points.len() {
                        let co = m.verts[points[j]].co;
                        let target = last + pair[0].distance(co);
                        end = target + co.distance(pair[1]);
                        samples.push(if a.even_spacing {
                            (last + end) * 0.5
                        } else {
                            target
                        });
                    }
                    params.push(end);
                }
                let targets = interpolate(&coords, &params, chain.closed, cubic, &samples);
                for (&v, p) in points.iter().zip(targets) {
                    m.verts[v].co = m.verts[v].co.lerp(p, 0.5);
                }
            }
        }
    }
    m.normal_update();
    Ok(())
}

#[derive(Default)]
pub struct CircularizeArgs {
    pub geom: Geometry,
    pub factor: f32,
    pub custom_radius: f32,
    pub angle: f32,
    pub fit_method: i32,
    pub flatten: f32,
    pub regular: bool,
    pub lock_x: bool,
    pub lock_y: bool,
    pub lock_z: bool,
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub mirror_z: bool,
}

fn fit_circle(points: &[Vec2], contract: bool, fixed: bool) -> (Vec2, f32) {
    if contract {
        let mut center = Vec2::ZERO;
        if !fixed {
            let mut total = 0.;
            for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                let w = a.distance(b);
                total += w;
                center += (a + b) * w;
            }
            if total > 0. {
                center *= 0.5 / total;
            }
        }
        let radius = points
            .iter()
            .map(|&p| center.distance(p))
            .fold(f32::INFINITY, f32::min);
        return (center, radius);
    }
    if !fixed {
        let mut solution = Vec3::Z;
        for _ in 0..500 {
            let mut lhs = Mat3::ZERO;
            let mut rhs = Vec3::ZERO;
            for &p in points {
                let d = solution.truncate() - p;
                let r = d.length();
                if r < 1e-6 {
                    continue;
                }
                let row = (d / r).extend(-1.);
                lhs += Mat3::from_cols(row * row.x, row * row.y, row * row.z);
                rhs += row * (solution.z - r);
            }
            if lhs.determinant() == 0. {
                break;
            }
            let change = lhs.inverse() * rhs;
            solution += change;
            if change.abs().max_element() < 1e-6 {
                return (solution.truncate(), solution.z);
            }
        }
    }
    (
        Vec2::ZERO,
        points.iter().map(|p| p.length()).sum::<f32>() / points.len() as f32,
    )
}

struct Projection {
    tris: Vec<Vec<[usize; 3]>>,
    tree: crate::mathutils::bvhtree::BVHTree,
}
impl Projection {
    fn new(m: &BMesh) -> Result<Self> {
        let mut coords = vec![Vec3::ZERO; m.verts.capacity_slots()];
        for vertex in m.verts.iter() {
            coords[vertex.id] = vertex.co;
        }
        let mut tris = vec![Vec::new(); m.faces.capacity_slots()];
        let mut all = Vec::new();
        for loops in m.calc_loop_triangles()? {
            let ids = loops.map(|l| m.loops[l].vert);
            tris[m.loops[loops[0]].face].push(ids);
            all.push(ids);
        }
        // For local intersection Blender always uses the previous-to-next
        // diagonal of a quad. Its global BVH uses the ordinary tessellation.
        for f in m.faces.iter() {
            if let [a, b, c, d] = f.verts[..] {
                tris[f.id] = vec![[d, a, b], [d, b, c]];
            }
        }
        let tree = crate::mathutils::bvhtree::BVHTree::FromPolygons(&coords, &all, true, 0.)?;
        Ok(Self { tris, tree })
    }

    fn project(&self, m: &BMesh, v: usize, p: Vec3, normal: Vec3) -> Vec3 {
        let vert = &m.verts[v];
        if (p - vert.co).normalize_or_zero().cross(normal).length() < 1e-6 {
            return vert.co;
        }
        let mut best = None;
        let mut min = f32::MAX;
        for &f in &vert.link_faces {
            for tri in &self.tris[f] {
                let [a, b, c] = tri.map(|v| m.verts[v].co);
                for dir in [normal, -normal] {
                    if let Some(hit) =
                        crate::mathutils::geometry::intersect_ray_tri(a, b, c, dir, p, true)
                    {
                        let dist = hit.distance_squared(p);
                        if dist < min {
                            min = dist;
                            best = Some(hit);
                        }
                    }
                }
            }
        }
        if let Some(hit) = best {
            return hit;
        }
        for &e in &vert.link_edges {
            let [a, b] = m.edges[e].verts.map(|v| m.verts[v].co);
            let t = (p - a).dot(b - a) / (b - a).length_squared();
            if t > 1e-6 && t < 1. - 1e-6 {
                let point = a.lerp(b, t);
                let dist = point.distance_squared(p);
                if dist < min {
                    min = dist;
                    best = Some(point);
                }
            }
        }
        best.or_else(|| self.tree.find_nearest(p, f32::MAX).map(|hit| hit.0))
            .unwrap_or(p)
    }
}

pub fn circularize(m: &mut BMesh, a: CircularizeArgs) -> Result<()> {
    if !(0..=1).contains(&a.fit_method) {
        return Err("unsupported circle fit method".into());
    }
    let axes = [a.mirror_x, a.mirror_y, a.mirror_z];
    let faces: BTreeSet<_> = a.geom.faces.into_iter().collect();
    let mut wire = Vec::new();
    let mut boundary = Vec::new();
    for e in a.geom.edges {
        if !m.edges.contains(e) {
            return Err("invalid circle edge".into());
        }
        let edge = &m.edges[e];
        if edge.link_faces.iter().filter(|f| faces.contains(f)).count() > 1 {
            continue;
        }
        if (0..3).any(|i| axes[i] && edge.verts.iter().all(|&v| m.verts[v].co[i].abs() < 0.001)) {
            continue;
        }
        if edge.is_wire() {
            wire.push(e);
        } else {
            boundary.push(e);
        }
    }
    let projection = if a.flatten < 1. && !boundary.is_empty() {
        Some(Projection::new(m)?)
    } else {
        None
    };
    let on_mesh = chains(m, &boundary)?;
    let on_wire = chains(m, &wire)?;
    for (chain, project) in on_mesh
        .into_iter()
        .map(|chain| (chain, true))
        .chain(on_wire.into_iter().map(|chain| (chain, false)))
    {
        let mut ids = chain.ids;
        let mut points: Vec<_> = ids.iter().map(|&v| m.verts[v].co).collect();
        let mut z = newell(&points);
        if z == Vec3::ZERO {
            return Err("circle requires non-collinear vertices".into());
        }
        if z.dot(ids.iter().map(|&v| m.verts[v].normal).sum::<Vec3>()) < 0. {
            points.reverse();
            ids.reverse();
            z = -z;
        }
        let last = points.len() - 1;
        let mirror = (0..3).rev().find(|&i| {
            !chain.closed && axes[i] && points[0][i].abs() < 0.001 && points[last][i].abs() < 0.001
        });
        let origin = if mirror.is_some() {
            (points[0] + points[last]) * 0.5
        } else {
            points.iter().copied().sum::<Vec3>() / points.len() as f32
        };
        let x = if mirror.is_some() {
            (points[0] - origin).normalize_or_zero()
        } else {
            z.any_orthonormal_vector()
        };
        let y = z.cross(x).normalize_or_zero();
        let flat: Vec<_> = points
            .iter()
            .map(|&p| Vec2::new((p - origin).dot(x), (p - origin).dot(y)))
            .collect();
        let (center, r) = fit_circle(&flat, a.fit_method == 1, mirror.is_some());
        let radius = if a.custom_radius > 0. {
            a.custom_radius
        } else {
            r
        };
        let phase = |p: Vec2| (p - center).to_angle();
        let (step, start) = if a.regular {
            let tau = std::f32::consts::TAU;
            let step = if chain.closed {
                tau / points.len() as f32
            } else {
                flat.windows(2)
                    .map(|p| (p[0] - center).angle_to(p[1] - center))
                    .sum::<f32>()
                    .clamp(-tau, tau)
                    / last as f32
            };
            let mean = flat
                .iter()
                .enumerate()
                .map(|(i, &p)| Vec2::from_angle(phase(p) - step * i as f32))
                .sum::<Vec2>();
            (step, mean.to_angle())
        } else {
            (0., 0.)
        };
        for (i, v) in ids.into_iter().enumerate() {
            let angle = if a.regular {
                start + step * i as f32
            } else {
                phase(flat[i])
            };
            let uv = center + radius * Vec2::from_angle(angle - a.angle);
            let mut target = origin + x * uv.x + y * uv.y;
            if project && let Some(data) = &projection {
                target = data.project(m, v, target, z).lerp(target, a.flatten);
            }
            if let Some(axis) = mirror
                && (i == 0 || i == last)
            {
                target[axis] = 0.;
            }
            update(m, v, target, a.factor, [a.lock_x, a.lock_y, a.lock_z]);
        }
    }
    m.normal_update();
    Ok(())
}

#[derive(Default)]
pub struct SmoothLaplacianVertArgs {
    pub verts: Vec<usize>,
    pub lambda_factor: f32,
    pub lambda_border: f32,
    pub use_x: bool,
    pub use_y: bool,
    pub use_z: bool,
    pub preserve_volume: bool,
}

/// Static BMesh has no edit-mode face/edge selection. In Blender this leaves
/// the interior cotangent terms inactive. Boundary inverse-length terms
/// still participate in the solve even though no face areas were accumulated.
pub fn smooth_laplacian_vert(m: &mut BMesh, a: SmoothLaplacianVertArgs) -> Result<()> {
    if m.faces.is_empty() {
        return Ok(());
    }
    if !a.lambda_factor.is_finite() || !a.lambda_border.is_finite() {
        return Err("invalid Laplacian coefficient".into());
    }
    let mut selected = BTreeSet::new();
    for v in a.verts {
        if !m.verts.contains(v) {
            return Err("invalid Laplacian vertex".into());
        }
        selected.insert(v);
    }
    let mut weights = BTreeMap::new();
    let mut skip = BTreeSet::new();
    let mut edge_weights = Vec::new();
    for e in m.edges.iter().filter(|e| e.is_boundary()) {
        let len = e.calc_length(m);
        if len <= 1e-5 {
            skip.extend(e.verts);
            continue;
        }
        let w = 1. / len;
        for v in e.verts {
            *weights.entry(v).or_insert(0.) += w;
        }
        edge_weights.push((e.verts, w));
    }
    let mut positions = vec![Vec3::ZERO; m.verts.capacity_slots()];
    for &v in &selected {
        positions[v] = m.verts[v].co;
    }
    let boundary: Vec<_> = selected
        .iter()
        .copied()
        .filter(|id| weights.contains_key(id) && !skip.contains(id))
        .collect();
    let n = boundary.len();
    if n == 0 {
        return Ok(());
    }
    // Use a sparse row map, eliminating only rows linked by a nonzero coefficient.
    let slots: BTreeMap<_, _> = boundary.iter().enumerate().map(|(i, &v)| (v, i)).collect();
    let mut rows = (0..n)
        .map(|i| BTreeMap::from([(i, 1.0_f64)]))
        .collect::<Vec<_>>();
    let mut rhs = boundary
        .iter()
        .map(|&id| positions[id].as_dvec3())
        .collect::<Vec<_>>();
    for ([v, w], coefficient) in edge_weights {
        if let (Some(&i), Some(&j)) = (slots.get(&v), slots.get(&w)) {
            rows[i].insert(j, (coefficient * weights[&v]) as f64);
            rows[j].insert(i, (coefficient * weights[&w]) as f64);
        }
    }
    // Boundary loops have two neighbours, so each elimination only updates
    // the active rows that touch this pivot.
    for i in 0..n {
        let row = rows[i].clone();
        let pivot = row[&i];
        if pivot.abs() < 1e-12 {
            return Err("singular Laplacian boundary pivot".into());
        }
        for &j in row.keys().filter(|&&j| j > i) {
            let Some(entry) = rows[j].remove(&i) else {
                continue;
            };
            let k = entry / pivot;
            rhs[j] = rhs[j] - k * rhs[i];
            for (&col, &value) in &row {
                if col > i {
                    *rows[j].entry(col).or_insert(0.) -= k * value;
                }
            }
        }
    }
    for i in (0..n).rev() {
        let sum = rows[i]
            .iter()
            .filter(|&(&j, _)| j > i)
            .map(|(&j, &k)| k * rhs[j])
            .sum::<glam::DVec3>();
        rhs[i] = (rhs[i] - sum) / rows[i][&i];
        positions[boundary[i]] = rhs[i].as_vec3();
    }
    for e in m.edges.iter() {
        let [v, w] = e.verts;
        let old = e.calc_length(m);
        let new = positions[v].distance(positions[w]);
        if new > 1.8 * old || new < 0.15 * old {
            skip.extend(e.verts);
        }
    }
    let locks = [!a.use_x, !a.use_y, !a.use_z];
    let volume = if a.preserve_volume {
        m.calc_volume(false)?
    } else {
        0.
    };
    for &id in selected.difference(&skip) {
        update(m, id, positions[id], 1., locks);
    }
    if a.preserve_volume {
        let end = m.calc_volume(false)?;
        if end > 0. {
            let factor = (volume / end).cbrt();
            for id in selected {
                let point = m.verts[id].co * factor;
                update(m, id, point, 1., locks);
            }
        }
    }
    m.normal_update();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;

    fn polygon(with_face: bool, closed: bool) -> Result<(BMesh, Geometry)> {
        let mut m = BMesh::default();
        let ids = [
            Vec3::ZERO,
            vec3(2., 0., 0.2),
            vec3(3., 1., 0.5),
            vec3(2., 2., 0.),
            vec3(0., 2., -0.3),
        ]
        .map(|p| m.verts.new(p));
        if with_face {
            m.faces_mut().new(&ids)?;
        } else {
            for i in 0..if closed { 5 } else { 4 } {
                m.edges_mut().new([ids[i], ids[(i + 1) % 5]])?;
            }
        }
        m.normal_update();
        let geom = Geometry {
            verts: vec![],
            edges: m.edges.iter().map(|e| e.id).collect(),
            faces: m.faces.iter().map(|f| f.id).collect(),
        };
        Ok((m, geom))
    }
    fn check(m: &BMesh, id: usize, p: Vec3) {
        let actual = m.verts[id].co;
        assert!(
            p.distance(actual) < 0.00001,
            "vertex {id} expected {p:?}, got {actual:?}"
        );
    }
    #[test]
    fn smooth_and_planar_reference() -> Result<()> {
        let (m, geom) = polygon(true, true)?;
        let mut sm = m.clone();
        smooth_vert(
            &mut sm,
            SmoothVertArgs {
                verts: (0..5).collect(),
                factor: 0.5,
                use_axis_x: true,
                use_axis_y: true,
                use_axis_z: true,
                ..Default::default()
            },
        )?;
        check(&sm, 0, vec3(0.5, 0.5, -0.025));
        check(&sm, 1, vec3(1.75, 0.25, 0.225));
        let mut planar = m.clone();
        planar_faces(
            &mut planar,
            PlanarFacesArgs {
                faces: vec![0],
                factor: 1.,
                iterations: 1,
            },
        )?;
        check(&planar, 0, vec3(0.009386, -0.006258, -0.052147));
        for method in 0..=2 {
            let mut flat = m.clone();
            flatten(
                &mut flat,
                FlattenArgs {
                    geom: geom.clone(),
                    method,
                    view_normal: Vec3::Z,
                    factor: 1.,
                    ..Default::default()
                },
            )?;
            check(
                &flat,
                0,
                if method == 2 {
                    vec3(0., 0., 0.08)
                } else {
                    vec3(0.008942, -0.005961, -0.049675)
                },
            );
        }
        Ok(())
    }
    #[test]
    fn laplacian_unselected_face_reference() -> Result<()> {
        let (mut m, _) = polygon(true, true)?;
        smooth_laplacian_vert(
            &mut m,
            SmoothLaplacianVertArgs {
                verts: (0..5).collect(),
                lambda_factor: 0.3,
                lambda_border: 0.3,
                use_x: true,
                use_y: true,
                use_z: true,
                preserve_volume: false,
            },
        )?;
        check(&m, 1, vec3(0.501297, 0.527868, 0.227293));
        check(&m, 2, vec3(1.897805, 0.542759, -0.184227));
        Ok(())
    }
    #[test]
    fn respace_reference() -> Result<()> {
        for (closed, interpolation, expected) in [
            (false, "LINEAR", vec3(1.735851, 0., 0.173585)),
            (false, "CUBIC", vec3(1.731706, -0.087533, 0.139366)),
            (true, "LINEAR", vec3(1.791148, 0., 0.179115)),
            (true, "CUBIC", vec3(1.76835, -0.102685, 0.156315)),
        ] {
            let (mut m, geom) = polygon(false, closed)?;
            space_edge_loops_evenly(
                &mut m,
                SpaceEdgeLoopsEvenlyArgs {
                    geom,
                    interpolation,
                    factor: 1.,
                    ..Default::default()
                },
            )?;
            check(&m, 1, expected);
        }
        Ok(())
    }
    #[test]
    fn relax_reference() -> Result<()> {
        for (closed, interpolation, expected) in [
            (false, "LINEAR", vec3(1.872471, 0.290824, 0.245412)),
            (false, "CUBIC", vec3(2.155655, 0.291726, 0.306633)),
            (true, "LINEAR", vec3(1.804157, 0.318697, 0.196795)),
            (true, "CUBIC", vec3(1.842094, 0.277309, 0.212673)),
        ] {
            let (mut m, geom) = polygon(false, closed)?;
            relax_edge_loops(
                &mut m,
                RelaxEdgeLoopsArgs {
                    geom,
                    interpolation,
                    iterations: 1,
                    even_spacing: false,
                },
            )?;
            check(&m, 1, expected);
        }
        Ok(())
    }
    #[test]
    fn projected_circle_reference() -> Result<()> {
        let (mut m, geom) = polygon(true, true)?;
        circularize(
            &mut m,
            CircularizeArgs {
                geom,
                factor: 1.,
                ..Default::default()
            },
        )?;
        check(&m, 0, vec3(0.024154, 0.020177, -0.000611));
        check(&m, 1, vec3(2.002886, 0.002886, 0.200866));
        check(&m, 2, vec3(2.664752, 0.995349, 0.366366));
        Ok(())
    }

    #[test]
    fn wire_circle_reference() -> Result<()> {
        for (fit_method, expected) in [
            (0, vec3(0.032659, 0.014507, -0.047862)),
            (1, vec3(0.300623, 0.229576, -0.025437)),
        ] {
            let (mut m, geom) = polygon(false, true)?;
            circularize(
                &mut m,
                CircularizeArgs {
                    geom,
                    fit_method,
                    factor: 1.0,
                    ..Default::default()
                },
            )?;
            check(&m, 0, expected);
        }
        Ok(())
    }
}
