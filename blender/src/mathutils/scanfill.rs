// SPDX-FileCopyrightText: 2001-2002 NaN Holding BV. All rights reserved.
// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Port of Blender's sweep for disjoint, simple contours and holes
//! (scanfill.cc, displist.cc and mathutils_geometry.cc, 6dba84d904e6).
//! The active edge lists are sorted by slope, storing corner indices.

use glam::{Vec2, Vec3};

#[doc(hidden)]
pub trait ScanPoint: Copy {
    const TWO_D: bool;
    fn position(self) -> Vec3;
}
impl ScanPoint for Vec3 {
    const TWO_D: bool = false;
    fn position(self) -> Vec3 {
        self
    }
}
impl ScanPoint for Vec2 {
    const TWO_D: bool = true;
    fn position(self) -> Vec3 {
        self.extend(0.)
    }
}

#[derive(Copy, Clone)]
struct Edge {
    end: usize,
    internal: bool,
}

/// Sweep over simple contours, including holes. Return indices into the
/// concatenated input. 2D contours use Blender's fixed -Z projection.
pub fn tessellate_polygon<V: ScanPoint>(polylines: &[Vec<V>]) -> Result<Vec<[usize; 3]>, String> {
    let xyz: Vec<_> = polylines.iter().flatten().map(|v| v.position()).collect();
    if xyz.is_empty() {
        return Ok(vec![]);
    }
    if xyz.iter().any(|p| !p.is_finite()) {
        return Err("non-finite polygon vertex".into());
    }
    let n = if V::TWO_D {
        Vec3::Z
    } else {
        -super::geometry::normal(&xyz)
    };
    if n == Vec3::ZERO {
        return Err("degenerate polygon projection".into());
    }
    let (x, y) = if n.truncate().length_squared() > f32::EPSILON {
        let x = n.cross(Vec3::Z).normalize();
        (x, n.cross(x))
    } else {
        (Vec3::X * n.z.signum(), Vec3::Y)
    };
    let pts: Vec<_> = xyz.iter().map(|p| Vec2::new(p.dot(x), p.dot(y))).collect();
    let mut order = Vec::with_capacity(pts.len());
    let mut offset = 0;
    let mut boundaries = vec![];
    for line in polylines {
        let end = offset + line.len();
        let corners: Vec<_> = (offset..end)
            .filter(|&i| pts[i] != pts[if i > offset { i - 1 } else { end - 1 }])
            .collect();
        offset = end;
        if corners.is_empty() {
            continue;
        }
        if corners.len() < 3 {
            return Err("contour needs at least three distinct points".into());
        }
        boundaries.extend(
            corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(&a, &b)| (a, b)),
        );
        order.extend(corners);
    }
    order.sort_by(|&a, &b| {
        pts[b]
            .y
            .total_cmp(&pts[a].y)
            .then(pts[a].x.total_cmp(&pts[b].x))
    });
    if order.windows(2).any(|w| pts[w[0]] == pts[w[1]]) {
        return Err("touching contours are unsupported".into());
    }
    let mut rank = vec![0; pts.len()];
    for (i, &v) in order.iter().enumerate() {
        rank[v] = i;
    }
    let mut outgoing = vec![Vec::<Edge>::new(); pts.len()];
    let toggle = |lists: &mut [Vec<Edge>], a: usize, b: usize, internal: bool| {
        let (start, end) = if rank[a] < rank[b] { (a, b) } else { (b, a) };
        let edges = &mut lists[start];
        if let Some(i) = edges.iter().position(|edge| edge.end == end) {
            edges.remove(i);
        } else {
            edges.push(Edge { end, internal })
        }
    };
    for (a, b) in boundaries {
        toggle(&mut outgoing, a, b, false);
    }
    let mut triangles = vec![];
    let mut marked = vec![false; pts.len()];
    for (index, &pivot) in order.iter().enumerate() {
        let slope = |v: usize| {
            let delta = pts[v] - pts[pivot];
            if delta.y == 0. {
                1.0e10 * delta.x
            } else {
                -delta.x / delta.y
            }
        };
        let mut edges = std::mem::take(&mut outgoing[pivot]);
        edges.sort_by(|a, b| slope(a.end).total_cmp(&slope(b.end)));
        for e in &edges {
            marked[e.end] = true;
        }
        while edges.len() >= 2 {
            let i = edges[0].end;
            let k = edges[1].end;
            let (a, b, c) = (pts[i], pts[pivot], pts[k]);
            let bottom = a.y.min(c.y);
            let mut blocker = None;
            let mut best_cos = f32::NEG_INFINITY;
            for &j in &order[index + 1..] {
                let p = pts[j];
                if p.y <= bottom {
                    break;
                }
                if marked[j]
                    || (b - a).perp_dot(p - a) > 0.0
                    || (c - b).perp_dot(p - b) > 0.0
                    || (a - c).perp_dot(p - c) > 0.0
                {
                    continue;
                }
                let score = (b - a).normalize().dot((p - a).normalize());
                if score > best_cos {
                    blocker = Some(j);
                    best_cos = score;
                }
            }
            if let Some(j) = blocker {
                marked[j] = true;
                edges.insert(
                    1,
                    Edge {
                        end: j,
                        internal: true,
                    },
                );
            } else {
                triangles.push([i, pivot, k]);
                if triangles.len() > 2 * pts.len() {
                    return Err("invalid contour crossing".into());
                }
                edges.remove(0);
                marked[i] = false;
                if edges.len() == 1 || !edges[0].internal {
                    edges.remove(0);
                    marked[k] = false;
                }
                toggle(&mut outgoing, i, k, true);
            }
        }
        if !edges.is_empty() {
            return Err("invalid or crossing contour".into());
        }
    }
    Ok(triangles)
}
