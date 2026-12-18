// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Static primitive builders and transformations. Reference: Blender 6dba84d904e6,
//! source/blender/bmesh/operators/bmo_primitive.cc, bmo_mirror.cc, bmo_symmetrize.cc and Blender 5.3.1 operator probes.

use crate::{
    Result,
    bmesh::{ops::Geometry, types::BMesh},
};
use glam::{Mat4, Vec2, Vec3, vec2, vec3};
use std::{
    collections::BTreeMap,
    f32::consts::{FRAC_PI_4, PI, TAU},
};

#[derive(Default)]
pub struct CreateVertArgs {
    pub co: Vec3,
}
pub struct CreateVertResult {
    pub vert: Vec<usize>,
}
pub fn create_vert(m: &mut BMesh, a: CreateVertArgs) -> Result<CreateVertResult> {
    if !a.co.is_finite() {
        return Err("vertex must be finite".into());
    }
    let id = m.verts.new(a.co);
    m.normal_update();
    Ok(CreateVertResult { vert: vec![id] })
}

#[derive(Default)]
pub struct CreateCubeArgs {
    pub size: f32,
    pub matrix: Mat4,
    pub calc_uvs: bool,
}
#[derive(Default)]
pub struct CreateGridArgs {
    pub x_segments: usize,
    pub y_segments: usize,
    pub size: f32,
    pub matrix: Mat4,
    pub calc_uvs: bool,
}
#[derive(Default)]
pub struct CreateCircleArgs {
    pub cap_ends: bool,
    pub cap_tris: bool,
    pub segments: usize,
    pub radius: f32,
    pub matrix: Mat4,
    pub calc_uvs: bool,
}
#[derive(Default)]
pub struct CreateConeArgs {
    pub cap_ends: bool,
    pub cap_tris: bool,
    pub segments: usize,
    pub radius1: f32,
    pub radius2: f32,
    pub depth: f32,
    pub matrix: Mat4,
    pub calc_uvs: bool,
}
#[derive(Default)]
pub struct CreateUvsphereArgs {
    pub u_segments: usize,
    pub v_segments: usize,
    pub radius: f32,
    pub matrix: Mat4,
    pub calc_uvs: bool,
}
pub struct CreateQuadsphereArgs<'a> {
    pub segments: usize,
    pub method: &'a str,
    pub radius: f32,
    pub matrix: Mat4,
    pub calc_uvs: bool,
}
impl Default for CreateQuadsphereArgs<'_> {
    fn default() -> Self {
        Self {
            segments: 0,
            method: "EVEN_AREA",
            radius: 0.0,
            matrix: Mat4::IDENTITY,
            calc_uvs: false,
        }
    }
}
pub struct PrimitiveResult {
    pub verts: Vec<usize>,
}

fn finish(m: &mut BMesh, verts: Vec<usize>) -> Result<PrimitiveResult> {
    m.normal_update();
    Ok(PrimitiveResult { verts })
}

fn validate(matrix: Mat4, params: &[f32]) -> Result<()> {
    if !matrix.is_finite() || !params.iter().all(|x| x.is_finite()) {
        return Err("nonfinite primitive argument".into());
    }
    Ok(())
}
fn face(m: &mut BMesh, ids: &[usize], uvs: &[Vec2], calc_uvs: bool) -> Result<()> {
    let f = m.faces_mut().new(ids)?;
    if calc_uvs && !m.loops.layers.uv.is_empty() {
        for (&id, &uv) in m.faces[f].loops.iter().zip(uvs) {
            m.loops[id][0].uv = uv;
        }
    }
    Ok(())
}

fn quad(origin: Vec2, width: f32, height: f32) -> [Vec2; 4] {
    [
        origin,
        origin + vec2(width, 0.),
        origin + vec2(width, height),
        origin + vec2(0., height),
    ]
}

const CUBE_FACES: [[usize; 4]; 6] = [
    [0, 1, 3, 2],
    [2, 3, 7, 6],
    [6, 7, 5, 4],
    [4, 5, 1, 0],
    [2, 6, 4, 0],
    [7, 3, 1, 5],
];
const CUBE_UV: [[f32; 2]; 6] = [
    [0.375, 0.0],
    [0.375, 0.25],
    [0.375, 0.5],
    [0.375, 0.75],
    [0.125, 0.5],
    [0.625, 0.5],
];

pub fn create_cube(m: &mut BMesh, a: CreateCubeArgs) -> Result<PrimitiveResult> {
    validate(a.matrix, &[a.size])?;
    let h = if a.size == 0.0 { 0.5 } else { a.size * 0.5 };
    let mut verts = Vec::with_capacity(8);
    for x in [-h, h] {
        for y in [-h, h] {
            for z in [-h, h] {
                verts.push(m.verts.new(a.matrix.transform_point3(vec3(x, y, z))));
            }
        }
    }
    for (cell, base) in CUBE_FACES.iter().zip(CUBE_UV) {
        face(
            m,
            &cell.map(|i| verts[i]),
            &quad(base.into(), 0.25, 0.25),
            a.calc_uvs,
        )?;
    }
    finish(m, verts)
}

pub fn create_grid(m: &mut BMesh, a: CreateGridArgs) -> Result<PrimitiveResult> {
    validate(a.matrix, &[a.size])?;
    let (nx, ny) = (a.x_segments.max(1), a.y_segments.max(1));
    let (du, dv) = (1. / nx as f32, 1. / ny as f32);
    let mut verts = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            let co = vec3(i as f32 * du * 2. - 1., j as f32 * dv * 2. - 1., 0.) * a.size;
            verts.push(m.verts.new(a.matrix.transform_point3(co)));
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let k = j * (nx + 1) + i;
            let uv = quad(vec2(i as f32 * du, j as f32 * dv), du, dv);
            face(
                m,
                &[verts[k], verts[k + 1], verts[k + nx + 2], verts[k + nx + 1]],
                &uv,
                a.calc_uvs,
            )?;
        }
    }
    finish(m, verts)
}

fn around(i: usize, n: usize) -> Vec2 {
    let (sin, cos) = (TAU * (i as f32 / n as f32)).sin_cos();
    vec2(sin, cos)
}

pub fn create_circle(m: &mut BMesh, a: CreateCircleArgs) -> Result<PrimitiveResult> {
    validate(a.matrix, &[a.radius])?;
    let n = a.segments;
    if n == 0 {
        return finish(m, vec![]);
    }
    if n < 3 {
        return Err("circle requires at least three segments for a simple BMesh".into());
    }
    let fan = a.cap_ends && a.cap_tris;
    let mut verts = Vec::new();
    if fan {
        verts.push(m.verts.new(a.matrix.transform_point3(Vec3::ZERO)));
    }
    let mut uvs = Vec::with_capacity(n);
    for i in 0..n {
        let xy = around(i, n) * vec2(-1., 1.);
        verts.push(
            m.verts
                .new(a.matrix.transform_point3((a.radius * xy).extend(0.))),
        );
        uvs.push(Vec2::splat(0.5) + xy * 0.5);
    }
    let ring = &verts[usize::from(fan)..];
    for i in 0..n {
        let j = (i + 1) % n;
        m.edges_mut().new([ring[j], ring[i]])?;
        if fan {
            face(
                m,
                &[verts[0], ring[i], ring[j]],
                &[Vec2::splat(0.5), uvs[i], uvs[j]],
                a.calc_uvs,
            )?;
        }
    }
    if a.cap_ends && !fan {
        face(m, ring, &uvs, a.calc_uvs)?;
    }
    finish(m, verts)
}

pub fn create_cone(m: &mut BMesh, a: CreateConeArgs) -> Result<PrimitiveResult> {
    validate(a.matrix, &[a.radius1, a.radius2, a.depth])?;
    let n = a.segments;
    if n == 0 {
        return finish(m, vec![]);
    }
    if n < 3 {
        return Err("cone requires at least three segments for a simple BMesh".into());
    }
    let z = a.depth * 0.5;
    let radii = [a.radius1, a.radius2];
    let mut verts = Vec::new();
    let mut rings = [Vec::new(), Vec::new()];
    let mut centers = [None; 2];
    let mut point = |xy: Vec2, side: usize| {
        let co = (radii[side] * xy).extend(if side == 0 { -z } else { z });
        let id = m.verts.new(a.matrix.transform_point3(co));
        verts.push(id);
        id
    };
    let fan = a.cap_ends && a.cap_tris;
    if fan {
        for side in 0..2 {
            if radii[side] != 0. {
                centers[side] = Some(point(Vec2::ZERO, side));
            }
        }
    }
    if a.radius1 == 0. {
        rings[0] = vec![point(Vec2::ZERO, 0); n];
    }
    for i in 0..n {
        for side in 0..2 {
            if radii[side] != 0. {
                rings[side].push(point(around(i, n), side));
            }
        }
    }
    if a.radius2 == 0. {
        rings[1] = vec![point(Vec2::ZERO, 1); n];
    }
    if radii == [0., 0.] {
        m.edges_mut().new([rings[0][0], rings[1][0]])?;
        return finish(m, verts);
    }
    let (lo, hi) = (&rings[0], &rings[1]);
    let cap_center = |side| {
        if side == 0 {
            vec2(0.75, 0.25)
        } else {
            Vec2::splat(0.25)
        }
    };
    let cap_uv = |side, i| cap_center(side) + around(i, n) * 0.24;
    let ngon = |m: &mut BMesh, side: usize| -> Result<()> {
        let order: Vec<_> = (0..n)
            .map(|i| if side == 0 { i } else { (n + 1 - i) % n })
            .collect();
        let ids: Vec<_> = order.iter().map(|&i| rings[side][i]).collect();
        let uvs: Vec<_> = order.iter().map(|&i| cap_uv(side, i)).collect();
        face(m, &ids, &uvs, a.calc_uvs)
    };
    let double = a.radius1 != 0. && a.radius2 != 0.;
    for i in 0..n {
        let j = (i + 1) % n;
        // A merged cap reuses the slot of a removed fan triangle.
        if a.cap_ends && !fan && i == if double { (n - 2).max(2) } else { n - 2 } {
            ngon(m, usize::from(a.radius2 != 0.))?;
        }
        for side in 0..2 {
            if radii[side] == 0. || !a.cap_ends {
                continue;
            }
            let (p, q) = if side == 0 { (i, j) } else { (j, i) };
            let ring = &rings[side];
            if let Some(center) = centers[side] {
                face(
                    m,
                    &[center, ring[p], ring[q]],
                    &[cap_center(side), cap_uv(side, p), cap_uv(side, q)],
                    a.calc_uvs,
                )?;
            } else if m.edges.get([ring[p], ring[q]]).is_none() {
                m.edges_mut().new([ring[p], ring[q]])?;
            }
        }
        if double {
            let u = 1. - i as f32 / n as f32;
            let end = 1. - (i + 1) as f32 / n as f32;
            let v = if a.cap_ends { 0.5 } else { 0.0 };
            face(
                m,
                &[lo[i], hi[i], hi[j], lo[j]],
                &[vec2(u, v), vec2(u, 1.), vec2(end, 1.), vec2(end, v)],
                a.calc_uvs,
            )?;
        } else {
            let side = usize::from(a.radius2 == 0.);
            let center = if a.cap_ends {
                cap_center(side)
            } else {
                Vec2::splat(0.5)
            };
            let uv = |i| center + around(i, n) * if a.cap_ends { 0.24 } else { 0.5 };
            let (start, mid) = if side == 0 {
                (center, uv(i))
            } else {
                (uv(i), center)
            };
            face(
                m,
                &[lo[i], hi[i], if side == 0 { hi[j] } else { lo[j] }],
                &[start, mid, uv(j)],
                a.calc_uvs,
            )?;
        }
    }
    if a.cap_ends && !fan && double {
        ngon(m, 0)?;
    }
    finish(m, verts)
}

pub fn create_quadsphere(m: &mut BMesh, a: CreateQuadsphereArgs) -> Result<PrimitiveResult> {
    validate(a.matrix, &[a.radius])?;
    let n = a.segments.max(1);
    let (angle, scale) = match a.method {
        "EVEN_AREA" => (0.8687, 0.845_878_2),
        "EVEN_ANGLE" => (FRAC_PI_4, 1.0),
        _ => return Err(format!("unknown quadsphere method {}", a.method)),
    };
    // Keep exact boundary coordinates for vertices shared by adjacent patches.
    let warp: Vec<_> = (0..=n)
        .map(|i| {
            let t = 2. * i as f32 / n as f32 - 1.;
            if i == 0 || i == n {
                t
            } else {
                (angle * t).tan() * scale
            }
        })
        .collect();
    let mut verts = Vec::new();
    let mut vertex = |x: usize, y: usize, z: usize| {
        let p = vec3(warp[x], warp[y], warp[z]).normalize() * a.radius;
        verts.push(m.verts.new(a.matrix.transform_point3(p)));
    };
    for z in 0..=n {
        if z == 0 || z == n {
            for y in 0..=n {
                for x in 0..=n {
                    vertex(x, y, z);
                }
            }
        } else {
            for x in 0..n {
                vertex(x, 0, z);
            }
            for y in 0..n {
                vertex(n, y, z);
            }
            for x in 0..n {
                vertex(n - x, n, z);
            }
            for y in 0..n {
                vertex(0, n - y, z);
            }
        }
    }
    let cap = (n + 1) * (n + 1);
    let vertex = |x, y, z| {
        verts[if z == 0 || z == n {
            (if z == 0 { 0 } else { verts.len() - cap }) + y * (n + 1) + x
        } else {
            cap + (z - 1) * 4 * n
                + if y == 0 {
                    x
                } else if x == n {
                    n + y
                } else if y == n {
                    3 * n - x
                } else {
                    4 * n - y
                }
        }]
    };
    let step = 0.25 / n as f32;
    for (side, base) in CUBE_UV.into_iter().enumerate() {
        let at = |i, j| match side {
            0 => vertex(0, j, i),
            1 => vertex(j, n, i),
            2 => vertex(n, n - j, i),
            3 => vertex(n - j, 0, i),
            4 => vertex(i, n - j, 0),
            _ => vertex(n - i, n - j, n),
        };
        for j in 0..n {
            for i in 0..n {
                let mut cell = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                let mut uv = quad(
                    Vec2::from(base) + step * vec2(i as f32, j as f32),
                    step,
                    step,
                );
                if (i < n / 2) != (j < n / 2) {
                    cell.rotate_left(1);
                    uv.rotate_left(1);
                }
                face(m, &cell, &uv, a.calc_uvs)?;
            }
        }
    }
    finish(m, verts)
}

/// Construct meridians directly, sharing both poles and the wrap edge.
/// IDs follow a stable meridian order instead of transient weld allocation order.
pub fn create_uvsphere(m: &mut BMesh, a: CreateUvsphereArgs) -> Result<PrimitiveResult> {
    validate(a.matrix, &[a.radius])?;
    let (u, v) = (a.u_segments, a.v_segments);
    if a.radius == 0. {
        let center = m.verts.new(a.matrix.transform_point3(Vec3::ZERO));
        return finish(m, vec![center]);
    }
    if u < 3 || v < 2 {
        return Err("nondegenerate UV spheres require u_segments >= 3, v_segments >= 2".into());
    }
    let mut verts = Vec::new();
    let mut point = |p: Vec3| verts.push(m.verts.new(a.matrix.transform_point3(a.radius * p)));
    point(Vec3::Z);
    for i in 0..u {
        for j in 1..v {
            let (r, z) = (PI * j as f32 / v as f32).sin_cos();
            point((around(i, u) * r).extend(z));
        }
        if i == 0 {
            point(-Vec3::Z);
        }
    }
    let id = |i: usize, j: usize| {
        let i = i % u;
        if i == 0 || j == 0 || j == v {
            verts[j]
        } else {
            verts[i * (v - 1) + j + 1]
        }
    };
    for i in 0..u {
        let left = (3 * u / 4 + u - i - 1) % u;
        let a_u = (left + 1) as f32 / u as f32;
        let b_u = left as f32 / u as f32;
        let mid = (a_u + b_u) * 0.5;
        for j in (1..=v).rev() {
            let low = 1. - j as f32 / v as f32;
            let high = 1. - (j - 1) as f32 / v as f32;
            let ids = [id(i, j), id(i, j - 1), id(i + 1, j - 1), id(i + 1, j)];
            if j == v {
                face(
                    m,
                    &ids[..3],
                    &[vec2(mid, 0.), vec2(a_u, high), vec2(b_u, high)],
                    a.calc_uvs,
                )?;
            } else if j == 1 {
                face(
                    m,
                    &[ids[0], ids[1], ids[3]],
                    &[vec2(a_u, low), vec2(mid, 1.), vec2(b_u, low)],
                    a.calc_uvs,
                )?;
            } else {
                face(
                    m,
                    &ids,
                    &[
                        vec2(a_u, low),
                        vec2(a_u, high),
                        vec2(b_u, high),
                        vec2(b_u, low),
                    ],
                    a.calc_uvs,
                )?;
            }
        }
    }
    finish(m, verts)
}

#[derive(Default)]
pub struct TranslateArgs {
    pub vec: Vec3,
    pub space: Mat4,
    pub verts: Vec<usize>,
    pub use_shapekey: bool,
}
#[derive(Default)]
pub struct ScaleArgs {
    pub vec: Vec3,
    pub space: Mat4,
    pub verts: Vec<usize>,
    pub use_shapekey: bool,
}
#[derive(Default)]
pub struct RotateArgs {
    pub cent: Vec3,
    pub matrix: Mat4,
    pub verts: Vec<usize>,
    pub space: Mat4,
    pub use_shapekey: bool,
}
#[derive(Default)]
pub struct TransformArgs {
    pub matrix: Mat4,
    pub space: Mat4,
    pub verts: Vec<usize>,
    pub use_shapekey: bool,
}
#[derive(Default)]
pub struct ReverseFacesArgs {
    pub faces: Vec<usize>,
    pub flip_multires: bool,
}

pub fn translate(m: &mut BMesh, a: TranslateArgs) -> Result<()> {
    transform(
        m,
        TransformArgs {
            matrix: Mat4::from_translation(a.vec),
            space: a.space,
            verts: a.verts,
            use_shapekey: a.use_shapekey,
        },
    )
}
pub fn scale(m: &mut BMesh, a: ScaleArgs) -> Result<()> {
    transform(
        m,
        TransformArgs {
            matrix: Mat4::from_scale(a.vec),
            space: a.space,
            verts: a.verts,
            use_shapekey: a.use_shapekey,
        },
    )
}
pub fn rotate(m: &mut BMesh, a: RotateArgs) -> Result<()> {
    let matrix = Mat4::from_translation(a.cent) * a.matrix * Mat4::from_translation(-a.cent);
    transform(
        m,
        TransformArgs {
            matrix,
            space: a.space,
            verts: a.verts,
            use_shapekey: a.use_shapekey,
        },
    )
}
pub fn transform(m: &mut BMesh, a: TransformArgs) -> Result<()> {
    if a.use_shapekey {
        return Err("shape keys are outside the static mesh API".into());
    }
    if !a.space.is_finite() || a.space.determinant() == 0. || !a.matrix.is_finite() {
        return Err("invalid transformation or singular space".into());
    }
    if a.verts.iter().any(|&v| !m.verts.contains(v)) {
        return Err("invalid vertex".into());
    }
    let matrix = a.space.inverse() * a.matrix * a.space;
    for id in a.verts {
        m.verts[id].co = matrix.transform_point3(m.verts[id].co);
    }
    m.normal_update();
    Ok(())
}
pub fn reverse_faces(m: &mut BMesh, a: ReverseFacesArgs) -> Result<()> {
    if a.flip_multires {
        return Err("multires grids are unsupported".into());
    }
    if a.faces.iter().any(|&f| !m.faces.contains(f)) {
        return Err("invalid face".into());
    }
    for id in a.faces {
        m.normal_flip(id);
    }
    m.normal_update();
    Ok(())
}

pub struct MirrorArgs<'a> {
    pub geom: Geometry,
    pub matrix: Mat4,
    pub merge_dist: f32,
    pub axis: &'a str,
    pub mirror_u: bool,
    pub mirror_v: bool,
    pub mirror_udim: bool,
    pub use_shapekey: bool,
}
impl Default for MirrorArgs<'_> {
    fn default() -> Self {
        Self {
            geom: Geometry::default(),
            matrix: Mat4::IDENTITY,
            merge_dist: 0.,
            axis: "X",
            mirror_u: false,
            mirror_v: false,
            mirror_udim: false,
            use_shapekey: false,
        }
    }
}
pub struct SymmetrizeArgs<'a> {
    pub input: Geometry,
    pub direction: &'a str,
    pub dist: f32,
    pub use_shapekey: bool,
}
impl Default for SymmetrizeArgs<'_> {
    fn default() -> Self {
        Self {
            input: Geometry::default(),
            direction: "-X",
            dist: 0.,
            use_shapekey: false,
        }
    }
}
pub struct MirrorResult {
    pub geom: Geometry,
}
pub struct SymmetrizeResult {
    pub geom: Geometry,
}

fn axis_index(axis: &str) -> Result<usize> {
    match axis {
        "X" => Ok(0),
        "Y" => Ok(1),
        "Z" => Ok(2),
        _ => Err(format!("expected X, Y or Z, got {axis}")),
    }
}

// A weld replaces incident edges and faces. Only unmodified originals keep
// their output selection, even if a replaced face retained its Rust slot.
fn reflect(m: &mut BMesh, a: MirrorArgs, centers: Vec<usize>, symmetric: bool) -> Result<Geometry> {
    use super::ops::{DuplicateArgs, WeldVertsArgs, duplicate, weld_verts};
    let axis = axis_index(a.axis)?;
    let mut scale_vec = Vec3::ONE;
    scale_vec[axis] = -1.0;
    let mut geom = if symmetric {
        a.geom.clone()
    } else {
        Geometry::default()
    };
    let dupe = duplicate(
        m,
        DuplicateArgs {
            geom: a.geom,
            ..Default::default()
        },
    )?;
    let new = dupe.geom;
    scale(
        m,
        ScaleArgs {
            vec: scale_vec,
            verts: new.verts.clone(),
            space: a.matrix,
            use_shapekey: false,
        },
    )?;
    for &f in &new.faces {
        if symmetric {
            m.normal_flip(f);
        }
        if a.mirror_u || a.mirror_v {
            for &corner in &m.faces[f].loops {
                for layer in 0..m.loops.layers.uv.len() {
                    let uv = &mut m.loops[corner][layer].uv;
                    let flip = |x: f32| {
                        if a.mirror_udim {
                            x.ceil() - x % 1.0
                        } else {
                            1.0 - x
                        }
                    };
                    if a.mirror_u {
                        uv.x = flip(uv.x);
                    }
                    if a.mirror_v {
                        uv.y = flip(uv.y);
                    }
                }
            }
        }
    }
    let targetmap: BTreeMap<_, _> = centers
        .into_iter()
        .filter_map(|v| dupe.vert_map.get(&v).map(|&id| (id, v)))
        .collect();
    geom.verts
        .extend(new.verts.into_iter().filter(|v| !targetmap.contains_key(v)));
    geom.edges.extend(
        new.edges
            .into_iter()
            .filter(|&e| !m.edges[e].verts.iter().any(|v| targetmap.contains_key(v))),
    );
    geom.faces.extend(
        new.faces
            .into_iter()
            .filter(|&f| !m.faces[f].verts.iter().any(|v| targetmap.contains_key(v))),
    );
    weld_verts(
        m,
        WeldVertsArgs {
            targetmap,
            ..Default::default()
        },
    )?;
    m.normal_update();
    Ok(geom)
}

pub fn mirror(m: &mut BMesh, a: MirrorArgs) -> Result<MirrorResult> {
    if a.use_shapekey {
        return Err("shape keys are unsupported".into());
    }
    if !a.matrix.is_finite() || a.matrix.determinant() == 0. || !a.merge_dist.is_finite() {
        return Err("invalid mirror space or distance".into());
    }
    let axis = axis_index(a.axis)?;
    let centers = a
        .geom
        .verts
        .iter()
        .copied()
        .filter(|&v| m.verts.contains(v) && m.verts[v].co[axis].abs() <= a.merge_dist)
        .collect();
    Ok(MirrorResult {
        geom: reflect(m, a, centers, false)?,
    })
}

pub fn symmetrize(m: &mut BMesh, a: SymmetrizeArgs) -> Result<SymmetrizeResult> {
    use super::utils::{BisectPlaneArgs, bisect_plane};
    if a.use_shapekey {
        return Err("shape keys are unsupported".into());
    }
    let axis = a.direction.strip_prefix('-').unwrap_or(a.direction);
    let mut plane_no = Vec3::ZERO;
    plane_no[axis_index(axis)?] = if a.direction.starts_with('-') {
        1.0
    } else {
        -1.0
    };
    let cut = bisect_plane(
        m,
        BisectPlaneArgs {
            geom: a.input,
            plane_no,
            dist: a.dist,
            clear_outer: true,
            use_snap_center: true,
            ..Default::default()
        },
    )?;
    let geom = reflect(
        m,
        MirrorArgs {
            geom: cut.geom,
            axis,
            ..Default::default()
        },
        cut.geom_cut.verts,
        true,
    )?;
    Ok(SymmetrizeResult { geom })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(m: &BMesh) -> Geometry {
        Geometry {
            verts: m.verts.iter().map(|v| v.id).collect(),
            edges: m.edges.iter().map(|e| e.id).collect(),
            faces: m.faces.iter().map(|f| f.id).collect(),
        }
    }

    #[test]
    fn cube_and_grid_match_reference() -> Result<()> {
        let mut m = BMesh::default();
        let uv = m.loops.layers.uv.verify();
        create_cube(
            &mut m,
            CreateCubeArgs {
                size: 2.0,
                calc_uvs: true,
                ..Default::default()
            },
        )?;
        assert_eq!(m.verts[2].co, vec3(-1., 1., -1.));
        assert_eq!(m.faces[4].verts, [2, 6, 4, 0]);
        assert_eq!(m.loops[m.faces[5].loops[2]][uv].uv, vec2(0.875, 0.75));
        assert_eq!(m.faces[0].normal, -Vec3::X);
        let grid = create_grid(
            &mut m,
            CreateGridArgs {
                x_segments: 3,
                y_segments: 2,
                size: 2.,
                calc_uvs: true,
                ..Default::default()
            },
        )?;
        assert_eq!(grid.verts.len(), 12);
        assert_eq!(m.faces[6].verts, [8, 9, 13, 12]);
        assert_eq!(m.loops[m.faces[11].loops[2]][uv].uv, Vec2::ONE);
        assert_eq!(m.verts[19].co, vec3(2., 2., 0.));
        Ok(())
    }

    #[test]
    fn cap_fans_and_tapered_cones() -> Result<()> {
        let mut m = BMesh::default();
        let uv = m.loops.layers.uv.verify();
        create_circle(
            &mut m,
            CreateCircleArgs {
                radius: 1.,
                segments: 4,
                cap_ends: true,
                cap_tris: true,
                calc_uvs: true,
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[3].verts, [0, 4, 1]);
        assert_eq!(m.edges.len(), 8);
        assert_eq!(m.loops[m.faces[0].loops[1]][uv].uv, vec2(0.5, 1.));
        m.clear();
        let uv = m.loops.layers.uv.verify();
        create_cone(
            &mut m,
            CreateConeArgs {
                radius1: 1.,
                radius2: 0.5,
                depth: 2.,
                segments: 4,
                cap_ends: true,
                calc_uvs: true,
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[2].verts, [3, 1, 7, 5]);
        assert_eq!(m.faces[5].verts, [0, 2, 4, 6]);
        assert_eq!(m.loops[m.faces[0].loops[2]][uv].uv, vec2(0.75, 1.));
        assert_eq!(m.edges.len(), 12);
        m.clear();
        create_cone(
            &mut m,
            CreateConeArgs {
                radius1: 1.,
                depth: 2.,
                segments: 4,
                cap_ends: true,
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[0].verts, [0, 4, 1]);
        assert_eq!(m.faces[2].verts, [0, 1, 2, 3]);
        assert_eq!(m.verts[4].co, Vec3::Z);
        Ok(())
    }

    #[test]
    fn sphere_seams_and_patch_order() -> Result<()> {
        let mut m = BMesh::default();
        let uv = m.loops.layers.uv.verify();
        create_quadsphere(
            &mut m,
            CreateQuadsphereArgs {
                segments: 3,
                radius: 1.,
                calc_uvs: true,
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[0].verts, [0, 16, 27, 4]);
        assert_eq!(m.faces[1].verts, [28, 39, 27, 16]);
        assert_eq!(m.faces[45].verts, [55, 54, 50, 51]);
        assert!(m.verts[5].co.distance(vec3(-0.23739, -0.23739, -0.94196)) < 0.00001);
        assert_eq!(m.loops[m.faces[0].loops[0]][uv].uv, vec2(0.375, 0.0));
        assert!(m.edges.iter().all(|e| e.is_contiguous(&m)));
        m.clear();
        let uv = m.loops.layers.uv.verify();
        create_uvsphere(
            &mut m,
            CreateUvsphereArgs {
                u_segments: 4,
                v_segments: 3,
                radius: 2.,
                calc_uvs: true,
                ..Default::default()
            },
        )?;
        assert_eq!((m.verts.len(), m.edges.len(), m.faces.len()), (10, 20, 12));
        assert_eq!(m.loops[m.faces[0].loops[0]][uv].uv, vec2(0.625, 0.0));
        assert!(
            m.faces
                .iter()
                .all(|f| f.normal.dot(f.calc_center_median(&m)) > 0.)
        );
        assert!(m.edges.iter().all(|e| e.is_contiguous(&m)));
        Ok(())
    }

    #[test]
    fn transformations_and_clip() -> Result<()> {
        let mut m = BMesh::default();
        let ids = create_vert(&mut m, CreateVertArgs { co: Vec3::X })?.vert;
        translate(
            &mut m,
            TranslateArgs {
                verts: ids.clone(),
                vec: Vec3::X,
                ..Default::default()
            },
        )?;
        rotate(
            &mut m,
            RotateArgs {
                cent: Vec3::X,
                matrix: Mat4::from_rotation_z(PI * 0.5),
                verts: ids,
                ..Default::default()
            },
        )?;
        assert!(m.verts[0].co.distance(vec3(1., 1., 0.)) < 1e-5);
        m.clear();
        create_cube(
            &mut m,
            CreateCubeArgs {
                size: 2.,
                ..Default::default()
            },
        )?;
        let input = all(&m);
        let result = symmetrize(
            &mut m,
            SymmetrizeArgs {
                input,
                ..Default::default()
            },
        )?;
        assert_eq!((m.verts.len(), m.edges.len(), m.faces.len()), (12, 20, 10));
        assert_eq!(
            result.geom.verts.len() + result.geom.edges.len() + result.geom.faces.len(),
            34
        );
        assert!(m.edges.iter().all(|e| e.is_contiguous(&m)));
        Ok(())
    }

    #[test]
    fn mirror_preserves_winding_and_reflects_uv() -> Result<()> {
        let mut m = BMesh::default();
        let uv = m.loops.layers.uv.verify();
        let ids = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y].map(|p| m.verts.new(p));
        m.faces_mut().new(&ids)?;
        m.loops[1][uv].uv = vec2(1.2, 0.3);
        let geom = all(&m);
        let mirrored = mirror(
            &mut m,
            MirrorArgs {
                geom,
                mirror_u: true,
                mirror_udim: true,
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[1].verts, [0, 5, 6, 3]);
        assert_eq!(mirrored.geom.verts.len(), 2);
        assert_eq!(mirrored.geom.edges.len(), 1);
        assert!(mirrored.geom.faces.is_empty());
        assert!(m.loops[m.faces[1].loops[1]][uv].uv.distance(vec2(1.8, 0.3)) < 1e-5);
        reverse_faces(
            &mut m,
            ReverseFacesArgs {
                faces: vec![1],
                ..Default::default()
            },
        )?;
        assert_eq!(m.faces[1].normal, Vec3::Z);
        Ok(())
    }
}
