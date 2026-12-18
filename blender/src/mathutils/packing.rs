// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Rust translation of source/blender/blenlib/intern/boxpack_2d.cc
//! at 6dba84d904e6. Integer corner handles replace Blender's pointers.
//! Stable tie breaking avoids depending on a platform's qsort implementation.

use glam::Vec2;
const BL: usize = 0;
const TR: usize = 1;
const TL: usize = 2;
const BR: usize = 3;
const LEFT: u8 = (1 << BL) | (1 << TL);
const RIGHT: u8 = (1 << BR) | (1 << TR);
const BOTTOM: u8 = (1 << BL) | (1 << BR);
const TOP: u8 = (1 << TL) | (1 << TR);

#[derive(Default, Clone)]
struct Corner {
    p: Vec2,
    free: u8,
    adjacent: [Option<usize>; 4],
}

#[derive(Default, Clone)]
struct Rect {
    min: Vec2,
    max: Vec2,
    size: Vec2,
    corners: [usize; 4],
}
impl Rect {
    fn intersects(&self, min: Vec2, max: Vec2) -> bool {
        let eps = Vec2::splat(1e-7);
        (min + eps).cmplt(self.max).all() && (max - eps).cmpgt(self.min).all()
    }
}

fn merge_neighbors(rects: &mut [Rect], corners: &mut [Corner], anchor: usize, current: usize) {
    let adjacent = corners[anchor].adjacent;
    // Paired quadrants, shared corners and blocked directions at the
    // end of their shared side, for each of the four orientations.
    for (a, b, ca, cb, axis, mask, blocked_a, blocked_b) in [
        (TL, TR, TR, TL, 1, BOTTOM, RIGHT, LEFT),
        (BL, BR, BR, BL, 1, TOP, RIGHT, LEFT),
        (TL, BL, BL, TL, 0, RIGHT, BOTTOM, TOP),
        (TR, BR, BR, TR, 0, LEFT, BOTTOM, TOP),
    ] {
        let (Some(ra), Some(rb)) = (adjacent[a], adjacent[b]) else {
            continue;
        };
        if current != ra && current != rb {
            continue;
        }
        let delta = rects[ra].size[axis] - rects[rb].size[axis];
        let (va, vb) = (rects[ra].corners[ca], rects[rb].corners[cb]);
        if delta.abs() < 1e-5 {
            let (keep, replace, corner) = if current == ra {
                (vb, va, ca)
            } else {
                (va, vb, cb)
            };
            corners[keep].free &= corners[replace].free & !mask;
            rects[current].corners[corner] = keep;
        } else if delta > 0.0 {
            corners[vb].free &= !blocked_b;
        } else {
            corners[va].free &= !blocked_a;
        }
    }
}

/// Pack [x, y, width, height] boxes in place. Preserve input indices.
pub fn box_pack_2d(boxes: &mut [[f32; 4]]) -> Result<(f32, f32), String> {
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    if boxes
        .iter()
        .any(|b| b[2..].iter().any(|x| !x.is_finite() || *x <= 0.0))
    {
        return Err("only positive finite box sizes are supported".into());
    }
    let area = |i: usize| boxes[i][2] * boxes[i][3];
    order.sort_by(|&i, &j| area(j).total_cmp(&area(i)));
    let mut verts: Vec<Corner> = Vec::with_capacity(boxes.len() * 4);
    let mut active: Vec<usize> = vec![];
    let mut placed: Vec<Rect> = vec![];
    let mut extent = Vec2::ZERO;
    for (id, &original) in order.iter().enumerate() {
        let size = Vec2::new(boxes[original][2], boxes[original][3]);
        let mut rect = Rect {
            size,
            ..Default::default()
        };
        let mut anchor = None;
        if id != 0 {
            active.retain(|&v| verts[v].free != 0);
            let score = |v: usize| {
                let p = verts[v].p;
                (p + size).max_element() + p.x * p.y * 1e-6
            };
            active.sort_by(|&a, &b| score(a).total_cmp(&score(b)));
            'search: for &v in &active {
                for quadrant in 0..4 {
                    if verts[v].free & (1 << quadrant) == 0 {
                        continue;
                    }
                    let p = verts[v].p;
                    let min = Vec2::new(
                        if quadrant == BL || quadrant == TL {
                            p.x - size.x
                        } else {
                            p.x
                        },
                        if quadrant == BL || quadrant == BR {
                            p.y - size.y
                        } else {
                            p.y
                        },
                    );
                    let max = Vec2::new(
                        if quadrant == BL || quadrant == TL {
                            p.x
                        } else {
                            p.x + size.x
                        },
                        if quadrant == BL || quadrant == BR {
                            p.y
                        } else {
                            p.y + size.y
                        },
                    );
                    if min.min_element() < 0.0 || placed.iter().any(|r| r.intersects(min, max)) {
                        continue;
                    }
                    rect.min = min;
                    rect.max = max;
                    anchor = Some((v, quadrant));
                    break 'search;
                }
            }
            if anchor.is_none() {
                return Err("no legal corner remains for the next box".into());
            }
        } else {
            rect.max = size;
        }
        let start = verts.len();
        let lo = rect.min;
        let hi = rect.max;
        for (i, p) in [lo, hi, Vec2::new(lo.x, hi.y), Vec2::new(hi.x, lo.y)]
            .into_iter()
            .enumerate()
        {
            let quadrant = i ^ 1;
            let mut v = Corner {
                p,
                free: 15,
                ..Default::default()
            };
            if let Some((a, q)) = anchor
                && q == quadrant
            {
                rect.corners[i] = a;
                continue;
            }
            v.adjacent[quadrant] = Some(id);
            v.free &= !(1 << quadrant);
            rect.corners[i] = verts.len();
            verts.push(v);
        }
        if let Some((v, q)) = anchor {
            verts[v].free &= !(1 << q);
            verts[v].adjacent[q] = Some(id);
        }
        if lo.x <= 0.0 {
            verts[rect.corners[TL]].free &= !LEFT;
            verts[rect.corners[BL]].free &= !LEFT;
        }
        if lo.y <= 0.0 && (lo.x > 0.0 || id == 0) {
            verts[rect.corners[BL]].free &= !BOTTOM;
            verts[rect.corners[BR]].free &= !BOTTOM;
        }
        placed.push(rect);
        if let Some((v, _)) = anchor {
            merge_neighbors(&mut placed, &mut verts, v, id)
        }
        active.extend(
            placed[id]
                .corners
                .into_iter()
                .filter(|&v| v >= start && verts[v].free != 0),
        );
        extent = extent.max(hi);
    }
    for (&index, rect) in order.iter().zip(placed) {
        boxes[index][0] = rect.min.x;
        boxes[index][1] = rect.min.y;
    }
    Ok((extent.x, extent.y))
}
