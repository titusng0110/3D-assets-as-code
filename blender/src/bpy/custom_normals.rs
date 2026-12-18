// SPDX-FileCopyrightText: 2001-2002 NaN Holding BV. All rights reserved.
// SPDX-FileCopyrightText: 2022 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Corner normal spaces from Blender's mesh_normals.cc and BLI_math_base.hh
//! (6dba84d904e6). Only meshes with authored normals need these spaces.
use super::types::Mesh;
use glam::Vec3;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const THRESHOLD: f32 = 1.0 - 1e-4;

// Use Blender's approximation before rounding to signed short factors.
fn acos(x: f32) -> f32 {
    let m = 1. - (1. - x.abs().min(1.));
    let a = (1. - m).sqrt() * (FRAC_PI_2 + m * (-0.21330099 + m * (0.07798048 - m * 0.02164095)));
    if x < 0. { PI - a } else { a }
}

struct Space {
    normal: Vec3,
    reference: Vec3,
    ortho: Vec3,
    alpha: f32,
    beta: f32,
}

impl Space {
    // The polar reference is the mean edge inclination. The azimuthal
    // reference spans the fan from its first outgoing to last incoming edge.
    fn new(normal: Vec3, first: Vec3, last: Vec3, alpha: f32) -> Self {
        let project = |v: Vec3| (v - normal * v.dot(normal)).normalize_or_zero();
        let reference = project(first);
        let ortho = normal.cross(reference).normalize_or_zero();
        let mut space = Self {
            normal,
            reference,
            ortho,
            alpha,
            beta: 0.,
        };
        if first.dot(normal).abs().max(last.dot(normal).abs()) < THRESHOLD {
            space.beta = space.azimuth(project(last), TAU);
        }
        space
    }

    fn azimuth(&self, v: Vec3, aligned: f32) -> f32 {
        let x = self.reference.dot(v);
        if x >= THRESHOLD {
            return aligned;
        }
        let angle = acos(x);
        if self.ortho.dot(v) < 0. {
            TAU - angle
        } else {
            angle
        }
    }

    fn encode(&self, n: Vec3) -> [i16; 2] {
        fn pack(angle: f32, reference: f32) -> i16 {
            let factor = if angle > reference {
                -(TAU - angle) / (TAU - reference)
            } else {
                angle / reference
            };
            (factor * i16::MAX as f32 + 0.5).floor() as i16
        }
        if n == Vec3::ZERO
            || n.abs_diff_eq(self.normal, 1e-4)
            || self.beta == 0.
            || self.alpha == 0.
        {
            return [0; 2];
        }
        let cos = self.normal.dot(n);
        let tangent = (n - self.normal * cos).normalize_or_zero();
        [
            pack(acos(cos), self.alpha),
            pack(self.azimuth(tangent, 0.), self.beta),
        ]
    }

    fn decode(&self, [a, b]: [i16; 2]) -> Vec3 {
        fn unpack(value: i16, reference: f32) -> f32 {
            let scale = if value > 0 {
                reference
            } else {
                TAU - reference
            };
            scale * (value as f32 / i16::MAX as f32)
        }
        if a == 0 || self.alpha == 0. || self.beta == 0. {
            return self.normal;
        }
        let (sa, ca) = unpack(a, self.alpha).sin_cos();
        let (sb, cb) = unpack(b, self.beta).sin_cos();
        self.normal * ca + self.reference * (sa * cb) + self.ortho * (sa * sb)
    }
}

impl Mesh {
    // Each corner links across its incoming edge to the next smooth face.
    // Open fans begin at a boundary. Cyclic fans begin at the lowest loop ID.
    fn visit_fans(&self, mut visit: impl FnMut(&[usize], bool, Space)) {
        let count = self.loops.len();
        let mut next = vec![None; count];
        let mut boundary = vec![true; count];
        let mut face = vec![0; count];
        let mut prev = vec![0; count];
        let mut dirs = vec![Vec3::ZERO; count];
        let mut first_use: Vec<Option<(usize, usize)>> = vec![None; self.edges.len()];
        let mut users = vec![0u8; self.edges.len()];
        for l in &self.loops {
            users[l.edge_index] = users[l.edge_index].saturating_add(1);
        }
        let point = |i: usize| self.vertices[self.loops[i].vertex_index].co;
        for (f, p) in self.polygons.iter().enumerate() {
            for k in 0..p.loop_total {
                let i = p.loop_start + k;
                let j = p.loop_start + (k + 1) % p.loop_total;
                face[i] = f;
                prev[j] = i;
                dirs[i] = (point(j) - point(i)).normalize_or_zero();
                let e = self.loops[i].edge_index;
                if !p.use_smooth || self.edges[e].use_edge_sharp || users[e] != 2 {
                    continue;
                }
                if let Some((a, b)) = first_use[e] {
                    if self.loops[a].vertex_index == self.loops[j].vertex_index {
                        next[j] = Some(a);
                        next[b] = Some(i);
                        boundary[a] = false;
                        boundary[i] = false;
                    }
                } else {
                    first_use[e] = Some((i, j));
                }
            }
        }
        let mut seen = vec![false; count];
        let mut fan = Vec::new();
        for start in (0..count).filter(|&i| boundary[i]).chain(0..count) {
            if seen[start] {
                continue;
            }
            fan.clear();
            let mut current = Some(start);
            while let Some(i) = current {
                if seen[i] {
                    break;
                }
                seen[i] = true;
                fan.push(i);
                current = next[i];
            }
            let cyclic = current == Some(start);
            let first = dirs[start];
            let last = -dirs[prev[*fan.last().unwrap()]];
            let normal = if fan.len() == 1 {
                self.polygons[face[start]].normal
            } else {
                fan.iter()
                    .map(|&i| self.polygons[face[i]].normal * acos(dirs[i].dot(-dirs[prev[i]])))
                    .sum::<Vec3>()
                    .normalize_or_zero()
            };
            let mut inclination = fan.iter().map(|&i| acos(dirs[i].dot(normal))).sum::<f32>();
            if !cyclic {
                inclination += acos(last.dot(normal));
            }
            let alpha = inclination / (fan.len() + usize::from(!cyclic)) as f32;
            visit(&fan, cyclic, Space::new(normal, first, last, alpha));
        }
    }

    pub(super) fn set_custom_normals(&mut self, normals: &[Vec3], by_vertex: bool) {
        let directions: Vec<_> = self
            .loops
            .iter()
            .enumerate()
            .map(|(i, l)| {
                if by_vertex {
                    normals[l.vertex_index]
                        .try_normalize()
                        .unwrap_or(self.vertices[l.vertex_index].normal)
                } else {
                    normals[i].try_normalize().unwrap_or(self.corner_normals[i])
                }
            })
            .collect();
        // Different authored directions cannot share a smooth space. Split
        // their common edge before encoding either side in its new space.
        if !by_vertex {
            let mut sharp = Vec::new();
            self.visit_fans(|fan, cyclic, _| {
                let &last = fan.last().unwrap();
                let mut anchor = directions[last];
                for pair in fan.windows(2).rev() {
                    if anchor.dot(directions[pair[0]]) < THRESHOLD {
                        sharp.push(self.loops[pair[1]].edge_index);
                        anchor = directions[pair[0]];
                    }
                }
                if cyclic && anchor.dot(directions[last]) < THRESHOLD {
                    sharp.push(self.loops[fan[0]].edge_index);
                }
            });
            for e in sharp {
                self.edges[e].use_edge_sharp = true;
            }
        }
        let mut data = vec![[0; 2]; self.loops.len()];
        let mut resolved = vec![Vec3::ZERO; self.loops.len()];
        self.visit_fans(|fan, _, space| {
            let mean = fan.iter().map(|&i| directions[i]).sum::<Vec3>() / fan.len() as f32;
            let packed = space.encode(mean);
            let n = space.decode(packed);
            for &i in fan {
                data[i] = packed;
                resolved[i] = n;
            }
        });
        self.custom_normals = data;
        self.corner_normals = resolved;
    }

    pub(super) fn resolve_custom_normals(&self) -> Vec<Vec3> {
        let mut resolved = vec![Vec3::ZERO; self.loops.len()];
        self.visit_fans(|fan, _, space| {
            // A change to sharp edges may have merged previously separate fans.
            let mean = [0, 1].map(|axis| {
                let sum: i64 = fan
                    .iter()
                    .map(|&i| i64::from(self.custom_normals[i][axis]))
                    .sum();
                (sum / fan.len() as i64) as i16
            });
            let n = space.decode(mean);
            for &i in fan {
                resolved[i] = n;
            }
        });
        resolved
    }
}
