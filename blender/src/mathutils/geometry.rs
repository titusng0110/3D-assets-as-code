// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-FileCopyrightText: 2001 softSurfer (http://www.softsurfer.com)
// SPDX-License-Identifier: GPL-2.0-or-later
//! Box fitting follows the reference calculation in
//! source/blender/blenlib/intern/convexhull_2d.cc at 6dba84d904e6.
pub use super::packing::box_pack_2d;
use glam::{Vec2, Vec3, Vec4};
use std::ops::{Add, Div, Mul, Sub};

/// Sample a single cubic at both endpoints and all evenly spaced parameters.
/// As in Blender, resolution is the number of points, not a segment count.
/// # Errors
/// A resolution below two cannot include both endpoints.
pub fn interpolate_bezier<V>(
    knot1: V,
    handle1: V,
    handle2: V,
    knot2: V,
    resolution: usize,
) -> crate::Result<Vec<V>>
where
    V: Copy + Add<Output = V> + Sub<Output = V> + Div<f32, Output = V> + Mul<f32, Output = V>,
{
    if resolution < 2 {
        return Err("resolution must be 2 or over".into());
    }
    let steps = (resolution - 1) as f32;
    let mut p = knot1;
    let d1 = (handle1 - knot1) * 3.0 / steps;
    let d2 = (knot1 - handle1 * 2.0 + handle2) * 3.0 / (steps * steps);
    let d3 = (knot2 - knot1 + (handle1 - handle2) * 3.0) / (steps * steps * steps);
    let mut delta = d1 + d2 + d3;
    let mut delta2 = d2 * 2.0 + d3 * 6.0;
    Ok((0..resolution)
        .map(|_| {
            let v = p;
            p = p + delta;
            delta = delta + delta2;
            delta2 = delta2 + d3 * 6.0;
            v
        })
        .collect())
}
pub use super::cdt::{Cdt, delaunay_2d_cdt};

pub fn normal(vertices: &[Vec3]) -> Vec3 {
    let sum = match *vertices {
        [a, b, c] => (b - a).cross(c - a),
        [a, b, c, d] => (a - c).cross(b - d),
        _ => vertices
            .iter()
            .zip(vertices.iter().cycle().skip(1))
            .map(|(a, b)| {
                Vec3::new(
                    (a.y - b.y) * (a.z + b.z),
                    (a.z - b.z) * (a.x + b.x),
                    (a.x - b.x) * (a.y + b.y),
                )
            })
            .sum(),
    };
    sum.normalize_or_zero()
}

pub fn area_tri<V: super::scanfill::ScanPoint>(a: V, b: V, c: V) -> f32 {
    let [a, b, c] = [a, b, c].map(V::position);
    0.5 * (b - a).cross(c - a).length()
}
pub fn volume_tetrahedron(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f32 {
    (b - a).cross(c - a).dot(d - a).abs() / 6.0
}

pub fn barycentric_transform(
    point: Vec3,
    tri_a1: Vec3,
    tri_a2: Vec3,
    tri_a3: Vec3,
    tri_b1: Vec3,
    tri_b2: Vec3,
    tri_b3: Vec3,
) -> Vec3 {
    let e = tri_a2 - tri_a1;
    let f = tri_a3 - tri_a1;
    let n = e.cross(f);
    let denom = n.length_squared();
    let p = point - tri_a1;
    let u = p.cross(f).dot(n) / denom;
    let v = e.cross(p).dot(n) / denom;
    let to_normal = (tri_b2 - tri_b1).cross(tri_b3 - tri_b1);
    // Out-of-plane distance scales by the square root of the area ratio.
    let height = p.dot(n.normalize()) * (to_normal.length() / n.length()).sqrt();
    tri_b1 + u * (tri_b2 - tri_b1) + v * (tri_b3 - tri_b1) + height * to_normal.normalize_or_zero()
}

pub fn distance_point_to_plane(pt: Vec3, plane_co: Vec3, plane_no: Vec3) -> f32 {
    (pt - plane_co).dot(plane_no.normalize_or_zero())
}

pub fn closest_point_on_tri(pt: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let d1 = ab.dot(pt - a);
    let d2 = ac.dot(pt - a);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let d3 = ab.dot(pt - b);
    let d4 = ac.dot(pt - b);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 && d1 != d3 {
        return a + ab * (d1 / (d1 - d3));
    }
    let d5 = ab.dot(pt - c);
    let d6 = ac.dot(pt - c);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 && d2 != d6 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let total = va + vb + vc;
    if total == 0.0 {
        return a;
    }
    a + ab * (vb / total) + ac * (vc / total)
}

pub fn intersect_point_tri_2d(pt: Vec2, v1: Vec2, v2: Vec2, v3: Vec2) -> i8 {
    let dets = [
        (v2 - v1).perp_dot(pt - v1),
        (v3 - v2).perp_dot(pt - v2),
        (v1 - v3).perp_dot(pt - v3),
    ];
    if dets.iter().all(|&x| x >= 0.0) {
        1
    } else if dets.iter().all(|&x| x <= 0.0) {
        -1
    } else {
        0
    }
}
pub fn intersect_point_quad_2d(pt: Vec2, v1: Vec2, v2: Vec2, v3: Vec2, v4: Vec2) -> i8 {
    let a = intersect_point_tri_2d(pt, v1, v2, v3);
    if a == 0 {
        intersect_point_tri_2d(pt, v1, v3, v4)
    } else {
        a
    }
}
pub fn intersect_point_line(pt: Vec3, line_p1: Vec3, line_p2: Vec3) -> (Vec3, f32) {
    let d = line_p2 - line_p1;
    let factor = if d.length_squared() > 0.0 {
        (pt - line_p1).dot(d) / d.length_squared()
    } else {
        0.0
    };
    (line_p1 + factor * d, factor)
}
pub fn intersect_line_line(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> Option<(Vec3, Vec3)> {
    let u = b - a;
    let v = d - c;
    let n = u.cross(v);
    let norm = n.length_squared();
    if norm == 0.0 {
        return None;
    }
    let r = c - a;
    Some((
        a + u * (r.cross(v).dot(n) / norm),
        c + v * (r.cross(u).dot(n) / norm),
    ))
}
pub fn intersect_line_line_2d(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<Vec2> {
    let u = b - a;
    let v = d - c;
    let det = u.perp_dot(v);
    if det == 0.0 {
        return None;
    }
    let s = (c - a).perp_dot(v) / det;
    let t = (c - a).perp_dot(u) / det;
    ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)).then_some(a + s * u)
}
pub fn intersect_line_plane(
    line_a: Vec3,
    line_b: Vec3,
    plane_co: Vec3,
    plane_no: Vec3,
    no_flip: bool,
) -> Option<Vec3> {
    let n = plane_no.dot(line_b - line_a);
    let _ = no_flip; // Ignored by Blender 5.3.1.
    if n == 0.0 {
        return None;
    }
    Some(line_a + (line_b - line_a) * (plane_no.dot(plane_co - line_a) / n))
}
pub fn intersect_plane_plane(p1: Vec3, n1: Vec3, p2: Vec3, n2: Vec3) -> Option<(Vec3, Vec3)> {
    let n = n1.cross(n2);
    if n.length_squared() == 0.0 {
        return None;
    }
    Some((
        (n1.dot(p1) * n2 - n2.dot(p2) * n1).cross(n) / n.length_squared(),
        n.normalize(),
    ))
}

pub fn intersect_ray_tri(
    v1: Vec3,
    v2: Vec3,
    v3: Vec3,
    ray: Vec3,
    orig: Vec3,
    clip: bool,
) -> Option<Vec3> {
    if clip {
        return super::bvhtree::ray_triangle(orig, ray, [v1, v2, v3]).map(|t| orig + t * ray);
    }
    let n = (v2 - v1).cross(v3 - v1);
    let denom = n.dot(ray);
    if denom == 0.0 {
        return None;
    }
    let t = n.dot(v1 - orig) / denom;
    (t >= 0.0).then_some(orig + t * ray)
}

pub fn intersect_tri_tri_2d(a1: Vec2, a2: Vec2, a3: Vec2, b1: Vec2, b2: Vec2, b3: Vec2) -> bool {
    let a = [a1, a2, a3];
    let b = [b1, b2, b3];
    if intersect_point_tri_2d(a1, b1, b2, b3) != 0 || intersect_point_tri_2d(b1, a1, a2, a3) != 0 {
        return true;
    }
    (0..3).any(|i| {
        (0..3).any(|j| intersect_line_line_2d(a[i], a[(i + 1) % 3], b[j], b[(j + 1) % 3]).is_some())
    })
}

pub fn convex_hull_2d(points: &[Vec2]) -> Vec<usize> {
    let mut ids: Vec<_> = (0..points.len()).collect();
    ids.sort_by(|&i, &j| {
        points[i]
            .y
            .total_cmp(&points[j].y)
            .then(points[i].x.total_cmp(&points[j].x))
    });
    ids.dedup_by(|a, b| points[*a] == points[*b]);
    if ids.len() < 3 {
        return ids;
    }
    let mut hull: Vec<usize> = vec![];
    for _ in 0..2 {
        let base = hull.len();
        for &i in &ids {
            while hull.len() >= base + 2 {
                let a = points[hull[hull.len() - 2]];
                let b = points[*hull.last().unwrap()];
                if (b - a).perp_dot(points[i] - b) > 0.0 {
                    break;
                }
                hull.pop();
            }
            hull.push(i);
        }
        hull.pop();
        ids.reverse();
    }
    hull
}

pub fn points_in_planes(
    planes: &[Vec4],
    epsilon_coplanar: f32,
    epsilon_isect: f32,
) -> (Vec<Vec3>, Vec<usize>) {
    let mut points = vec![];
    let mut active = vec![false; planes.len()];
    for i in 0..planes.len() {
        for j in i + 1..planes.len() {
            for k in j + 1..planes.len() {
                let [a, b, c] = [i, j, k].map(|n| planes[n].truncate());
                let det = a.dot(b.cross(c));
                if det.abs() <= epsilon_coplanar {
                    continue;
                }
                let p = -(planes[i].w * b.cross(c)
                    + planes[j].w * c.cross(a)
                    + planes[k].w * a.cross(b))
                    / det;
                if planes.iter().all(|v| v.dot(p.extend(1.0)) <= epsilon_isect) {
                    active[i] = true;
                    active[j] = true;
                    active[k] = true;
                    points.push(p);
                }
            }
        }
    }
    (
        points,
        active
            .iter()
            .enumerate()
            .filter_map(|(i, &flag)| flag.then_some(i))
            .collect(),
    )
}

pub(crate) use super::triangulation::triangulate_polygon;

pub use super::scanfill::tessellate_polygon;

pub fn intersect_point_line_segment(pt: Vec3, seg_p1: Vec3, seg_p2: Vec3) -> (Vec3, f32) {
    let (_, t) = intersect_point_line(pt, seg_p1, seg_p2);
    let p = seg_p1.lerp(seg_p2, t.clamp(0.0, 1.0));
    (p, p.distance(pt))
}

pub fn intersect_point_tri(pt: Vec3, tri_p1: Vec3, tri_p2: Vec3, tri_p3: Vec3) -> Option<Vec3> {
    let u = tri_p2 - tri_p1;
    let v = tri_p3 - tri_p1;
    let n = u.cross(v);
    let d = pt - tri_p1;
    let a = d.cross(v).dot(n);
    let b = u.cross(d).dot(n);
    let denominator = n.length_squared();
    if denominator == 0.0 || a < 0.0 || b < 0.0 || a + b > denominator {
        return None;
    }
    Some(pt - n * (n.dot(d) / denominator))
}

pub fn intersect_line_sphere(
    line_a: Vec3,
    line_b: Vec3,
    sphere_co: Vec3,
    sphere_radius: f32,
    clip: bool,
) -> (Option<Vec3>, Option<Vec3>) {
    let d = line_b - line_a;
    let p = line_a - sphere_co;
    let a = d.length_squared();
    let b = d.dot(p);
    let disc = b * b - a * (p.length_squared() - sphere_radius * sphere_radius);
    if disc < 0.0 {
        return (None, None);
    }
    let hit = |t: f32| {
        if clip && (t < 0.0 || t > 1.0) {
            None
        } else {
            Some(line_a + t * d)
        }
    };
    let r = disc.sqrt();
    (
        hit((-b + r) / a),
        if r == 0.0 { None } else { hit((-b - r) / a) },
    )
}

pub fn intersect_line_sphere_2d(
    line_a: Vec2,
    line_b: Vec2,
    sphere_co: Vec2,
    sphere_radius: f32,
    clip: bool,
) -> (Option<Vec2>, Option<Vec2>) {
    let (a, b) = intersect_line_sphere(
        line_a.extend(0.0),
        line_b.extend(0.0),
        sphere_co.extend(0.0),
        sphere_radius,
        clip,
    );
    (a.map(Vec3::truncate), b.map(Vec3::truncate))
}

pub fn intersect_sphere_sphere_2d(
    p_a: Vec2,
    radius_a: f32,
    p_b: Vec2,
    radius_b: f32,
) -> (Option<Vec2>, Option<Vec2>) {
    let d = p_b - p_a;
    let distance = d.length();
    if distance == 0.0 || distance > radius_a + radius_b || distance < (radius_a - radius_b).abs() {
        return (None, None);
    }
    let along =
        (radius_a * radius_a - radius_b * radius_b + distance * distance) / (2.0 * distance);
    let radius = (radius_a * radius_a - along * along).max(0.0).sqrt();
    let center = p_a + d * (along / distance);
    let offset = d.perp() * (radius / distance);
    (Some(center - offset), Some(center + offset))
}

/// Minimum-area orientation in radians. Blender measures the fit relative to +Y.
pub fn box_fit_2d(points: &[Vec2]) -> f32 {
    let hull = convex_hull_2d(points);
    if hull.len() < 2 {
        return 0.0;
    }
    let mut area = f32::INFINITY;
    let mut best = 0.0;
    for (&a, &b) in hull.iter().zip(hull.iter().cycle().skip(1)) {
        let axis = (points[b] - points[a]).normalize();
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        for &i in &hull {
            let p = Vec2::new(axis.dot(points[i]), axis.perp_dot(points[i]));
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let size = hi - lo;
        if size.x * size.y < area {
            area = size.x * size.y;
            best = axis.x.atan2(axis.y);
        }
    }
    best
}
