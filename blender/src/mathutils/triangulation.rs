// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-FileCopyrightText: 2001-2002 NaN Holding BV. All rights reserved.
// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust translation of Blender 6dba84d904e6 bmesh_mesh_tessellate.cc,
//! math_geom.cc and polyfill_2d.cc. The ear test scans the remaining
//! non-convex corners directly instead of using a point kd-tree.

use super::geometry::normal;
use glam::{Vec2, Vec3};

pub(crate) fn triangulate_polygon(poly: &[Vec3]) -> Result<Vec<[usize; 3]>, String> {
    match poly {
        [_, _, _] => Ok(vec![[0, 1, 2]]),
        &[a, b, c, d] => {
            if (b - a).cross(c - a).dot((d - a).cross(c - a)) > 0.0 {
                Ok(vec![[0, 1, 3], [1, 2, 3]])
            } else {
                Ok(vec![[0, 1, 2], [0, 2, 3]])
            }
        }
        _ => polyfill(poly),
    }
}

pub(super) fn polyfill(poly: &[Vec3]) -> Result<Vec<[usize; 3]>, String> {
    let count = poly.len();
    if count < 3 {
        return Err("polygon requires at least three corners".into());
    }
    if count == 3 {
        return Ok(vec![[0, 1, 2]]);
    }
    let n = normal(poly);
    let x = Vec3::Z.cross(n).try_normalize().unwrap_or(Vec3::X);
    let y = if n == Vec3::ZERO { Vec3::Y } else { n.cross(x) };
    let p: Vec<_> = poly.iter().map(|q| Vec2::new(q.dot(x), q.dot(y))).collect();
    let mut prev: Vec<_> = (0..count).map(|i| (i + count - 1) % count).collect();
    let mut next: Vec<_> = (0..count).map(|i| (i + 1) % count).collect();
    let area = |a: usize, b: usize, c: usize| (p[b] - p[a]).perp_dot(p[c] - p[a]);
    let mut sign: Vec<_> = (0..count).map(|i| area(i, next[i], prev[i])).collect();
    let mut head = 0;
    let mut start = 0;
    let mut reverse = false;
    let mut triangles = Vec::with_capacity(count - 2);
    for left in (4..=count).rev() {
        let mut tip = None;
        for tangential in [false, true] {
            let mut i = start;
            for _ in 0..left {
                let (a, b, c) = (prev[i], i, next[i]);
                if sign[i] >= 0.0 && (sign[i] == 0.0) == tangential {
                    // A reflex or collinear point on the ear obstructs clipping it.
                    let mut j = next[c];
                    while j != a
                        && (sign[j] > 0.0
                            || area(a, b, j) < 0.0
                            || area(b, c, j) < 0.0
                            || area(c, a, j) < 0.0)
                    {
                        j = next[j];
                    }
                    if j == a {
                        tip = Some(i);
                        break;
                    }
                }
                i = if reverse { prev[i] } else { next[i] };
            }
            if tip.is_some() {
                break;
            }
        }
        // Blender emits all n-2 triangles even for strictly collinear corners.
        let i = tip.unwrap_or_else(|| {
            let mut i = start;
            for _ in 0..left {
                if sign[i] >= 0.0 {
                    break;
                }
                i = next[i];
            }
            i
        });
        let (a, c) = (prev[i], next[i]);
        triangles.push([a, i, c]);
        if head == i {
            head = c
        }
        next[a] = c;
        prev[c] = a;
        for j in [a, c] {
            if sign[j] <= 0.0 {
                sign[j] = area(j, next[j], prev[j]);
            }
        }
        start = if reverse { prev[a] } else { next[c] };
        if sign[start] <= 0.0 {
            start = if reverse { prev[start] } else { next[start] };
            reverse = !reverse;
        }
    }
    triangles.push([head, next[head], next[next[head]]]);
    Ok(triangles)
}
