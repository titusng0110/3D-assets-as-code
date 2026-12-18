// SPDX-FileCopyrightText: 2001-2002 NaN Holding BV. All rights reserved.
// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Includes ray and swept sphere predicates from Blender math_geom.cc
//! and hit conventions from mathutils_bvhtree.cc (6dba84d904e6).
//! Flat binary hierarchy. Triangles retain their source face and polygon normal.
use super::geometry::{closest_point_on_tri, normal};
use glam::Vec3;

pub type Hit = (Vec3, Vec3, usize, f32);
#[derive(Clone, Debug)]
struct Triangle {
    p: [Vec3; 3],
    ids: [usize; 3],
    normal: Vec3,
    source: usize,
}
impl Triangle {
    fn center(&self, axis: usize) -> f32 {
        self.p[0][axis] + self.p[1][axis] + self.p[2][axis]
    }
}
#[derive(Clone, Debug)]
struct Node {
    lo: Vec3,
    hi: Vec3,
    begin: usize,
    end: usize,
    // Preorder traversal jumps here when this subtree is excluded.
    skip: usize,
}
const LEAF_SIZE: usize = 4;
impl Node {
    #[inline]
    fn intersects(&self, p: Vec3, d: Vec3, inverse: Vec3, limit: f32) -> bool {
        // A single reciprocal per ray amortizes slab tests over the entire tree.
        // Keep exact parallel-axis handling on boundaries (0 * infinity is NaN).
        if inverse.is_finite() {
            let a = (self.lo - p) * inverse;
            let b = (self.hi - p) * inverse;
            return a.min(b).max_element().max(0.) <= a.max(b).min_element().min(limit);
        }
        let mut min = 0.0_f32;
        let mut max = limit;
        for i in 0..3 {
            if d[i] == 0.0 {
                if p[i] < self.lo[i] || p[i] > self.hi[i] {
                    return false;
                }
            } else {
                let a = (self.lo[i] - p[i]) / d[i];
                let b = (self.hi[i] - p[i]) / d[i];
                min = min.max(a.min(b));
                max = max.min(a.max(b));
                if min > max {
                    return false;
                }
            }
        }
        true
    }
    fn leaf(&self) -> bool {
        self.end - self.begin <= LEAF_SIZE
    }
}

#[derive(Debug, Clone, Default)]
pub struct BVHTree {
    epsilon: f32,
    nodes: Vec<Node>,
    triangles: Vec<Triangle>,
}

impl BVHTree {
    #[allow(non_snake_case)]
    pub fn FromPolygons(
        vertices: &[Vec3],
        polygons: &[impl AsRef<[usize]>],
        all_triangles: bool,
        epsilon: f32,
    ) -> Result<Self, String> {
        if epsilon < 0.0 || !epsilon.is_finite() {
            return Err("epsilon must be finite and non-negative".into());
        }
        if vertices.iter().any(|p| !p.is_finite()) {
            return Err("non-finite BVH vertex".into());
        }
        let mut tree = Self {
            epsilon,
            ..Self::default()
        };
        tree.triangles.reserve(polygons.len());
        for (source, face) in polygons.iter().enumerate() {
            let face = face.as_ref();
            if face.iter().any(|&i| i >= vertices.len()) {
                return Err("vertex index out of range".into());
            }
            if let &[a, b, c] = face {
                let ids = [a, b, c];
                let p = ids.map(|v| vertices[v]);
                tree.triangles.push(Triangle {
                    p,
                    ids,
                    source,
                    normal: (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero(),
                });
            } else if all_triangles {
                return Err("all_triangles requires three indices per polygon".into());
            } else {
                let poly: Vec<_> = face.iter().map(|&v| vertices[v]).collect();
                let normal = normal(&poly);
                for corners in super::triangulation::polyfill(&poly)? {
                    let ids = corners.map(|i| face[i]);
                    tree.triangles.push(Triangle {
                        ids,
                        p: ids.map(|v| vertices[v]),
                        normal,
                        source,
                    });
                }
            }
        }
        if !tree.triangles.is_empty() {
            let leaves = tree.triangles.len().div_ceil(LEAF_SIZE).next_power_of_two();
            tree.nodes.reserve(2 * leaves - 1);
            tree.partition(0, tree.triangles.len());
        }
        Ok(tree)
    }

    fn partition(&mut self, begin: usize, end: usize) {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut center_min = lo;
        let mut center_max = hi;
        for t in &self.triangles[begin..end] {
            // A long triangle can span the whole box even when its neighbors
            // are clustered. Split where the centers actually differ.
            let center = t.p[0] + t.p[1] + t.p[2];
            center_min = center_min.min(center);
            center_max = center_max.max(center);
            for p in t.p {
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        lo -= Vec3::splat(self.epsilon);
        hi += Vec3::splat(self.epsilon);
        let i = self.nodes.len();
        self.nodes.push(Node {
            lo,
            hi,
            begin,
            end,
            skip: 0,
        });
        if !self.nodes[i].leaf() {
            let extent = center_max - center_min;
            let axis = if extent.x >= extent.y.max(extent.z) {
                0
            } else if extent.y >= extent.z {
                1
            } else {
                2
            };
            let mid = (begin + end) / 2;
            self.triangles[begin..end].select_nth_unstable_by(mid - begin, |a, b| {
                a.center(axis)
                    .total_cmp(&b.center(axis))
                    .then(a.source.cmp(&b.source))
            });
            self.partition(begin, mid);
            self.partition(mid, end);
        }
        self.nodes[i].skip = self.nodes.len();
    }

    pub fn ray_cast(&self, origin: Vec3, direction: Vec3, distance: f32) -> Option<Hit> {
        let d = direction.try_normalize()?;
        let mut best = None;
        let mut limit = distance.min(f32::MAX);
        let ray = Watertight::new(d);
        let inverse = d.recip();
        let mut index = 0;
        while index < self.nodes.len() {
            let node = &self.nodes[index];
            if !node.intersects(origin, d, inverse, limit) {
                index = node.skip;
                continue;
            }
            index += 1;
            if node.leaf() {
                for t in &self.triangles[node.begin..node.end] {
                    let hit = if self.epsilon == 0.0 {
                        ray.hit(origin, t.p)
                    } else {
                        swept_sphere(origin, d, limit, self.epsilon, t.p)
                    };
                    if let Some(hit) = hit
                        && hit < limit
                    {
                        limit = hit;
                        best = Some((origin + hit * d, t.normal, t.source, hit));
                    }
                }
            }
        }
        best
    }

    fn nearest(&self, origin: Vec3, distance: f32, mut visit: impl FnMut(Hit) -> f32) {
        let mut limit = distance * distance;
        let mut i = 0;
        while i < self.nodes.len() {
            let node = &self.nodes[i];
            if origin.distance_squared(origin.clamp(node.lo, node.hi)) > limit {
                i = node.skip;
                continue;
            }
            i += 1;
            if !node.leaf() {
                continue;
            }
            for t in &self.triangles[node.begin..node.end] {
                let [a, b, c] = t.p;
                let p = closest_point_on_tri(origin, a, b, c);
                let sq = p.distance_squared(origin);
                if sq < limit {
                    limit = visit((p, t.normal, t.source, sq.sqrt())).powi(2);
                }
            }
        }
    }

    pub fn find_nearest(&self, origin: Vec3, distance: f32) -> Option<Hit> {
        let mut best = None;
        self.nearest(origin, distance, |hit| {
            best = Some(hit);
            hit.3
        });
        best
    }
    pub fn find_nearest_range(&self, origin: Vec3, distance: f32) -> Vec<Hit> {
        let mut out = vec![];
        self.nearest(origin, distance, |hit| {
            out.push(hit);
            distance
        });
        out
    }

    pub fn overlap(&self, other: &Self) -> Vec<(usize, usize)> {
        let mut hits = std::collections::BTreeSet::new();
        let same = std::ptr::eq(self, other);
        for a in &self.triangles {
            let lo = a.p[0].min(a.p[1]).min(a.p[2]);
            let hi = a.p[0].max(a.p[1]).max(a.p[2]);
            let mut i = 0;
            while i < other.nodes.len() {
                let node = &other.nodes[i];
                if node.hi.cmplt(lo).any() || hi.cmplt(node.lo).any() {
                    i = node.skip;
                    continue;
                }
                i += 1;
                if !node.leaf() {
                    continue;
                }
                for b in &other.triangles[node.begin..node.end] {
                    let shared = if same {
                        a.ids.iter().filter(|v| b.ids.contains(v)).count()
                    } else {
                        0
                    };
                    if shared >= 2 || (same && a.source == b.source) {
                        continue;
                    }
                    let crosses = |p: &Triangle, q: &Triangle| {
                        (0..3).any(|j| {
                            let origin = p.p[j];
                            let edge = p.p[(j + 1) % 3] - origin;
                            ray_triangle(origin, edge, q.p)
                                .is_some_and(|d| d <= 1.0 && (shared == 0 || (d > 0.0 && d < 1.0)))
                        })
                    };
                    if crosses(a, b) || crosses(b, a) {
                        hits.insert((a.source, b.source));
                    }
                }
            }
        }
        hits.into_iter().collect()
    }
}

// Signed barycentric coordinates avoid any scene-size-dependent determinant cutoff.
pub(super) fn ray_triangle(origin: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let e = b - a;
    let f = c - a;
    let h = d.cross(f);
    let det = e.dot(h);
    if det == 0.0 {
        return None;
    }
    let s = origin - a;
    let u = s.dot(h) / det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e);
    let v = d.dot(q) / det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f.dot(q) / det;
    (t >= 0.0).then_some(t)
}

// Shearing into the ray's local XY plane gives shared edges matching signs.
struct Watertight {
    x: usize,
    y: usize,
    z: usize,
    sx: f32,
    sy: f32,
    sz: f32,
}
impl Watertight {
    fn new(d: Vec3) -> Self {
        let m = d.abs();
        let z = if m.x > m.y && m.x > m.z {
            0
        } else if m.y > m.z {
            1
        } else {
            2
        };
        let (mut x, mut y) = ((z + 1) % 3, (z + 2) % 3);
        if d[z] < 0.0 {
            std::mem::swap(&mut x, &mut y)
        }
        let sz = 1.0 / d[z];
        Self {
            x,
            y,
            z,
            sx: d[x] * sz,
            sy: d[y] * sz,
            sz,
        }
    }
    fn hit(&self, origin: Vec3, tri: [Vec3; 3]) -> Option<f32> {
        let [a, b, c] = tri.map(|v| {
            let p = v - origin;
            Vec3::new(
                p[self.x] - self.sx * p[self.z],
                p[self.y] - self.sy * p[self.z],
                p[self.z],
            )
        });
        let u = c.x * b.y - c.y * b.x;
        let v = a.x * c.y - a.y * c.x;
        let w = b.x * a.y - b.y * a.x;
        if (u < 0. || v < 0. || w < 0.) && (u > 0. || v > 0. || w > 0.) {
            return None;
        }
        let det = u + v + w;
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let lambda = ((u * a.z + v * b.z + w * c.z) * self.sz) * (1.0 / det);
        (lambda >= 0.0).then_some(lambda)
    }
}

fn lowest_root(a: f32, b: f32, c: f32, limit: f32) -> Option<f32> {
    let disc = b * b - 4. * a * c;
    if disc < 0. || a == 0. {
        return None;
    }
    let s = disc.sqrt();
    let x = (-b - s) / (2. * a);
    let y = (-b + s) / (2. * a);
    [x.min(y), x.max(y)]
        .into_iter()
        .find(|&t| t > 0. && t < limit)
}

fn swept_sphere(p: Vec3, d: Vec3, limit: f32, radius: f32, tri: [Vec3; 3]) -> Option<f32> {
    let [a, b, c] = tri;
    let vel = (p + d * limit) - p;
    let u = b - a;
    let v = c - a;
    let mut n = u.cross(v).normalize_or_zero();
    if n.dot(vel) > 0. {
        n = -n
    }
    let separation = p.dot(n) - a.dot(n);
    let speed = n.dot(vel);
    if speed.abs() < 1e-6 {
        if separation.abs() >= radius {
            return None;
        }
    } else {
        let entry = (-separation + radius) / speed;
        let exit = (-separation - radius) / speed;
        if entry > 1. || exit < 0. {
            return None;
        }
        let t = entry.max(0.);
        let point = p + vel * t - n * radius - a;
        let uu = u.dot(u);
        let vv = v.dot(v);
        let uv = u.dot(v);
        let x = point.dot(u) * vv - point.dot(v) * uv;
        let y = point.dot(v) * uu - point.dot(u) * uv;
        if x + y <= uu * vv - uv * uv && x >= 0. && y >= 0. {
            return Some(t * limit);
        }
    }

    let mut best = 1.0;
    let r2 = radius * radius;
    let speed2 = vel.length_squared();
    for point in tri {
        let rel = p - point;
        if let Some(t) = lowest_root(speed2, 2. * vel.dot(rel), rel.length_squared() - r2, best) {
            best = t
        }
    }
    for (start, edge) in [(a, u), (a, v), (b, c - b)] {
        let rel = start - p;
        let len = edge.length_squared();
        let ev = edge.dot(vel);
        let er = edge.dot(rel);
        if let Some(t) = lowest_root(
            ev * ev - len * speed2,
            2. * (len * vel.dot(rel) - ev * er),
            len * (r2 - rel.length_squared()) + er * er,
            best,
        ) && (0.0..=1.0).contains(&((ev * t - er) / len))
        {
            best = t
        }
    }
    (best < 1.0).then_some(best * limit)
}
