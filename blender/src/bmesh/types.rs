#![allow(clippy::new_ret_no_self)] // Blender sequence constructors return element handles.
//! Elements have stable slot IDs. Mutations involving multiple tables exclusively
//! borrow the mesh through its sequence editors. Removed slots remain invalid.
use crate::Result;
use glam::{Mat4, Vec2, Vec3};
use std::{
    collections::{HashMap, HashSet},
    ops::{Index, IndexMut},
};

#[derive(Debug, Default, Clone)]
pub struct BMesh {
    pub verts: BMVertSeq,
    pub edges: BMEdgeSeq,
    pub faces: BMFaceSeq,
    pub loops: BMLoopSeq,
}
#[derive(Debug, Default, Clone)]
pub struct BMVert {
    pub id: usize,
    pub index: isize,
    pub is_valid: bool,
    pub co: Vec3,
    pub normal: Vec3,
    pub link_edges: Vec<usize>,
    pub link_faces: Vec<usize>,
    pub link_loops: Vec<usize>,
}
#[derive(Debug, Default, Clone)]
pub struct BMEdge {
    pub id: usize,
    pub index: isize,
    pub is_valid: bool,
    pub verts: [usize; 2],
    pub link_faces: Vec<usize>,
    pub link_loops: Vec<usize>,
    pub seam: bool,
    pub smooth: bool,
}
#[derive(Debug, Default, Clone)]
pub struct BMFace {
    pub id: usize,
    pub index: isize,
    pub is_valid: bool,
    pub verts: Vec<usize>,
    pub edges: Vec<usize>,
    pub loops: Vec<usize>,
    pub normal: Vec3,
    pub material_index: usize,
    pub smooth: bool,
}
#[derive(Debug, Default, Clone)]
pub struct BMLoop {
    pub id: usize,
    pub index: isize,
    pub is_valid: bool,
    pub vert: usize,
    pub edge: usize,
    pub face: usize,
    pub link_loop_next: usize,
    pub link_loop_prev: usize,
    pub link_loop_radial_next: usize,
    pub link_loop_radial_prev: usize,
    uv: Vec<BMLoopUV>,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct BMLoopUV {
    pub uv: Vec2,
}
impl Index<usize> for BMLoop {
    type Output = BMLoopUV;
    fn index(&self, i: usize) -> &BMLoopUV {
        self.uv.get(i).unwrap_or(&BMLoopUV { uv: Vec2::ZERO })
    }
}
impl IndexMut<usize> for BMLoop {
    fn index_mut(&mut self, i: usize) -> &mut BMLoopUV {
        if self.uv.len() <= i {
            self.uv.resize(i + 1, Default::default())
        }
        &mut self.uv[i]
    }
}
#[derive(Clone, Default, Debug)]
pub struct UVLayers {
    names: Vec<String>,
    pub active: Option<usize>,
}
impl UVLayers {
    pub fn new(&mut self, name: &str) -> usize {
        let id = self.len();
        let mut key = name.to_string();
        let mut i = 0;
        while self.get(&key).is_some() {
            i += 1;
            key = format!("{name}.{i:03}")
        }
        self.names.push(key);
        self.active.get_or_insert(id);
        id
    }
    pub fn get(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|k| k == name)
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
    pub fn verify(&mut self) -> usize {
        self.active.unwrap_or_else(|| self.new("UVMap"))
    }
}
#[derive(Clone, Default, Debug)]
pub struct LoopLayers {
    pub uv: UVLayers,
}
// Never recycle a removed slot. References in per-vertex adjacency lists
// and typed operator results must survive index_update and unrelated edits.
macro_rules! seq {
    ($seq:ident, $item:ident, $($extra:tt)*) => {
        #[derive(Clone, Debug, Default)]
        pub struct $seq {
            slots: Vec<$item>,
            live: usize,
            $($extra)*
        }
        impl $seq {
            fn push(&mut self, item: $item) {
                self.slots.push(item);
                self.live += 1;
            }
            fn invalidate(&mut self, id: usize) {
                self.slots[id].is_valid = false;
                self.live -= 1;
            }
            pub fn contains(&self, id: usize) -> bool {
                self.slots.get(id).is_some_and(|v| v.is_valid)
            }
            pub fn len(&self) -> usize { self.live }
            pub fn capacity_slots(&self) -> usize { self.slots.len() }
            pub fn is_empty(&self) -> bool { self.live == 0 }
            pub fn iter(&self) -> impl DoubleEndedIterator<Item = &$item> {
                self.slots.iter().filter(|v| v.is_valid)
            }
            pub fn iter_mut(&mut self) -> impl DoubleEndedIterator<Item = &mut $item> {
                self.slots.iter_mut().filter(|v| v.is_valid)
            }
            /// Slot lookup is always available through the backing vector.
            pub fn ensure_lookup_table(&mut self) {}
            pub fn index_update(&mut self) {
                for (i, v) in self.iter_mut().enumerate() {
                    v.index = i as isize;
                }
            }
        }
        impl Index<usize> for $seq {
            type Output = $item;
            fn index(&self, i: usize) -> &$item { &self.slots[i] }
        }
        impl IndexMut<usize> for $seq {
            fn index_mut(&mut self, i: usize) -> &mut $item { &mut self.slots[i] }
        }
    };
}
seq!(BMVertSeq, BMVert,);
seq!(BMEdgeSeq, BMEdge, lookup: HashMap<[usize; 2], usize>);
seq!(BMFaceSeq, BMFace, lookup: HashMap<Vec<usize>, usize>);
seq!(BMLoopSeq, BMLoop, pub layers: LoopLayers);

fn key(mut pair: [usize; 2]) -> [usize; 2] {
    pair.sort_unstable();
    pair
}
fn fkey(v: &[usize]) -> Vec<usize> {
    let mut k = v.to_vec();
    k.sort_unstable();
    k
}
impl BMVertSeq {
    pub fn new(&mut self, co: Vec3) -> usize {
        let index = self.slots.len();
        self.push(BMVert {
            co,
            id: index,
            index: -1,
            is_valid: true,
            ..Default::default()
        });
        index
    }
}
impl BMFaceSeq {
    pub fn get(&self, vs: &[usize]) -> Option<usize> {
        self.lookup.get(&fkey(vs)).copied()
    }
}
impl BMEdgeSeq {
    pub fn get(&self, vs: [usize; 2]) -> Option<usize> {
        self.lookup.get(&key(vs)).copied()
    }
}
pub struct VertEdit<'a>(&'a mut BMesh);
pub struct EdgeEdit<'a>(&'a mut BMesh);
pub struct FaceEdit<'a>(&'a mut BMesh);
impl VertEdit<'_> {
    pub fn remove(&mut self, id: usize) -> Result<()> {
        let m = &mut self.0;
        if !m.verts.contains(id) {
            return Err("invalid vertex".into());
        }
        for e in m.verts[id].link_edges.clone() {
            m.edges_mut().remove(e)?
        }
        m.verts.invalidate(id);
        Ok(())
    }
}
impl EdgeEdit<'_> {
    pub fn new(&mut self, verts: [usize; 2]) -> Result<usize> {
        let m = &mut self.0;
        if verts[0] == verts[1]
            || verts.iter().any(|&v| !m.verts.contains(v))
            || m.edges.get(verts).is_some()
        {
            return Err("invalid or duplicate edge".into());
        }
        let index = m.edges.capacity_slots();
        m.edges.push(BMEdge {
            id: index,
            index: -1,
            verts,
            smooth: true,
            is_valid: true,
            ..Default::default()
        });
        m.edges.lookup.insert(key(verts), index);
        for v in verts {
            m.verts[v].link_edges.push(index)
        }
        Ok(index)
    }
    pub fn remove(&mut self, id: usize) -> Result<()> {
        let m = &mut self.0;
        if !m.edges.contains(id) {
            return Err("invalid edge".into());
        }
        for f in m.edges[id].link_faces.clone() {
            m.faces_mut().remove(f)?
        }
        let vs = m.edges[id].verts;
        for v in vs {
            m.verts[v].link_edges.retain(|&e| e != id)
        }
        m.edges.lookup.remove(&key(vs));
        m.edges.invalidate(id);
        Ok(())
    }
}
impl FaceEdit<'_> {
    pub fn new(&mut self, vs: &[usize]) -> Result<usize> {
        let m = &mut self.0;
        let n = vs.len();
        let k = fkey(vs);
        if n < 3
            || vs.iter().any(|&v| !m.verts.contains(v))
            || k.windows(2).any(|p| p[0] == p[1])
            || m.faces.lookup.contains_key(&k)
        {
            return Err(format!("invalid or duplicate face {vs:?}"));
        }
        let index = m.faces.capacity_slots();
        let start = m.loops.capacity_slots();
        let mut edges = Vec::with_capacity(n);
        let close = [vs[n - 1], vs[0]];
        if m.edges.get(close).is_none() {
            m.edges_mut().new(close)?;
        }
        for (i, &v) in vs.iter().enumerate() {
            let pair = [v, vs[(i + 1) % n]];
            let e = match m.edges.get(pair) {
                Some(e) => e,
                None => m.edges_mut().new(pair)?,
            };
            edges.push(e);
            let l = start + i;
            m.loops.push(BMLoop {
                id: l,
                index: -1,
                is_valid: true,
                vert: v,
                edge: e,
                face: index,
                link_loop_prev: start + (i + n - 1) % n,
                link_loop_next: start + (i + 1) % n,
                ..Default::default()
            });
            m.verts[v].link_faces.push(index);
            m.verts[v].link_loops.push(l);
            m.link_radial(e, l, index);
        }
        m.faces.lookup.insert(k, index);
        m.faces.push(BMFace {
            id: index,
            index: -1,
            verts: vs.to_vec(),
            edges,
            loops: (start..start + n).collect(),
            is_valid: true,
            ..Default::default()
        });
        Ok(index)
    }
    pub fn remove(&mut self, id: usize) -> Result<()> {
        let m = &mut self.0;
        if !m.faces.contains(id) {
            return Err("invalid face".into());
        }
        for l in m.faces[id].loops.clone() {
            let v = m.loops[l].vert;
            m.verts[v].link_faces.retain(|&x| x != id);
            m.verts[v].link_loops.retain(|&x| x != l);
            m.unlink_radial(l);
            m.loops.invalidate(l);
        }
        m.faces.lookup.remove(&fkey(&m.faces[id].verts));
        m.faces.invalidate(id);
        Ok(())
    }
}
impl BMesh {
    pub fn verts_mut(&mut self) -> VertEdit<'_> {
        VertEdit(self)
    }
    pub fn edges_mut(&mut self) -> EdgeEdit<'_> {
        EdgeEdit(self)
    }
    pub fn faces_mut(&mut self) -> FaceEdit<'_> {
        FaceEdit(self)
    }
    fn link_radial(&mut self, e: usize, l: usize, f: usize) {
        let edge = &mut self.edges[e];
        let first = edge.link_loops.first().copied().unwrap_or(l);
        let last = edge.link_loops.last().copied().unwrap_or(l);
        self.loops[l].link_loop_radial_prev = last;
        self.loops[l].link_loop_radial_next = first;
        self.loops[first].link_loop_radial_prev = l;
        self.loops[last].link_loop_radial_next = l;
        edge.link_faces.push(f);
        edge.link_loops.push(l)
    }
    fn unlink_radial(&mut self, l: usize) {
        let a = &self.loops[l];
        let (prev, next) = (a.link_loop_radial_prev, a.link_loop_radial_next);
        let edge = &mut self.edges[a.edge];
        edge.link_loops.retain(|&x| x != l);
        edge.link_faces.retain(|&x| x != a.face);
        self.loops[prev].link_loop_radial_next = next;
        self.loops[next].link_loop_radial_prev = prev;
    }
    pub fn copy(&self) -> Self {
        self.clone()
    }
    pub fn clear(&mut self) {
        *self = Self::default()
    }
    pub fn transform(&mut self, matrix: Mat4) {
        for v in self.verts.iter_mut() {
            v.co = matrix.transform_point3(v.co)
        }
    }
    pub fn normal_flip(&mut self, id: usize) {
        let f = &mut self.faces[id];
        f.verts[1..].reverse();
        f.loops[1..].reverse();
        f.edges.reverse();
        f.normal = -f.normal;
        let loops = f.loops.clone();
        for &l in &loops {
            self.unlink_radial(l)
        }
        for (i, &l) in loops.iter().enumerate() {
            let e = self.faces[id].edges[i];
            let a = &mut self.loops[l];
            a.edge = e;
            std::mem::swap(&mut a.link_loop_prev, &mut a.link_loop_next);
            self.link_radial(e, l, id)
        }
    }
    pub fn normal_update(&mut self) {
        for i in 0..self.faces.capacity_slots() {
            if self.faces.contains(i) {
                let n = self.faces[i].calc_normal(self);
                self.faces[i].normal = n
            }
        }
        for i in 0..self.verts.capacity_slots() {
            if self.verts.contains(i) {
                let n = self.verts[i].calc_normal(self);
                self.verts[i].normal = n
            }
        }
    }
    pub fn calc_loop_triangles(&self) -> Result<Vec<[usize; 3]>> {
        let mut out = Vec::new();
        for f in self.faces.iter() {
            let vs = f
                .verts
                .iter()
                .map(|&v| self.verts[v].co)
                .collect::<Vec<_>>();
            for tri in crate::mathutils::geometry::triangulate_polygon(&vs)? {
                out.push(tri.map(|i| f.loops[i]))
            }
        }
        Ok(out)
    }
}
impl BMesh {
    pub(crate) fn replace_edge(&mut self, id: usize, pair: [usize; 2]) -> Result<()> {
        if !self.edges.contains(id)
            || pair[0] == pair[1]
            || pair.iter().any(|&v| !self.verts.contains(v))
            || self.edges.get(pair).is_some_and(|e| e != id)
        {
            return Err("invalid replacement edge".into());
        }
        let old = self.edges[id].verts;
        for v in old {
            self.verts[v].link_edges.retain(|&e| e != id)
        }
        for v in pair {
            self.verts[v].link_edges.push(id)
        }
        self.edges.lookup.remove(&key(old));
        self.edges.lookup.insert(key(pair), id);
        self.edges[id].verts = pair;
        Ok(())
    }
    pub(crate) fn replace_face(&mut self, id: usize, vs: &[usize]) -> Result<()> {
        if !self.faces.contains(id)
            || vs.len() < 3
            || vs.iter().any(|&v| !self.verts.contains(v))
            || fkey(vs).windows(2).any(|p| p[0] == p[1])
            || self.faces.get(vs).is_some_and(|f| f != id)
        {
            return Err("invalid replacement face".into());
        }
        let old = self.faces[id].clone();
        self.faces_mut().remove(id)?;
        let tmp = self.faces_mut().new(vs)?;
        let mut f = self.faces.slots.pop().unwrap();
        f.id = id;
        f.index = old.index;
        f.material_index = old.material_index;
        f.smooth = old.smooth;
        for &l in &f.loops {
            let lp = &mut self.loops[l];
            lp.face = id;
            if let Some(i) = old.verts.iter().position(|&v| v == lp.vert) {
                let src = old.loops[i];
                self.loops[l].uv = self.loops[src].uv.clone()
            }
        }
        for &v in vs {
            *self.verts[v].link_faces.last_mut().unwrap() = id
        }
        for &e in &f.edges {
            *self.edges[e].link_faces.last_mut().unwrap() = id
        }
        debug_assert_eq!(tmp, self.faces.capacity_slots());
        self.faces.lookup.insert(fkey(vs), id);
        self.faces[id] = f;
        Ok(())
    }
    pub fn calc_volume(&self, signed: bool) -> Result<f32> {
        let mut v = 0.;
        for tri in self.calc_loop_triangles()? {
            let [a, b, c] = tri.map(|l| self.verts[self.loops[l].vert].co);
            v += a.dot(b.cross(c)) / 6.
        }
        Ok(if signed { v } else { v.abs() })
    }
}
fn angle(a: Vec3, b: Vec3) -> f32 {
    a.cross(b).length().atan2(a.dot(b))
}
impl BMVert {
    pub fn is_wire(&self) -> bool {
        !self.link_edges.is_empty() && self.link_faces.is_empty()
    }
    pub fn is_boundary(&self, m: &BMesh) -> bool {
        self.link_edges.iter().any(|&e| m.edges[e].is_boundary())
    }
    pub fn is_manifold(&self, m: &BMesh) -> bool {
        if self.link_faces.is_empty()
            || self
                .link_edges
                .iter()
                .any(|&e| !matches!(m.edges[e].link_faces.len(), 1 | 2))
        {
            return false;
        }
        let count = self
            .link_edges
            .iter()
            .filter(|&&e| m.edges[e].is_boundary())
            .count();
        if count != 0 && count != 2 {
            return false;
        }
        let mut seen = HashSet::new();
        let mut stack = vec![self.link_faces[0]];
        while let Some(f) = stack.pop() {
            if seen.insert(f) {
                for &e in &m.faces[f].edges {
                    if m.edges[e].verts.contains(&self.id) {
                        stack.extend(m.edges[e].link_faces.iter().copied())
                    }
                }
            }
        }
        seen.len() == self.link_faces.len()
    }
    pub fn calc_normal(&self, m: &BMesh) -> Vec3 {
        let sum = self
            .link_loops
            .iter()
            .map(|&id| {
                let l = &m.loops[id];
                m.faces[l.face].normal * l.calc_angle(m)
            })
            .sum::<Vec3>();
        sum.try_normalize()
            .unwrap_or_else(|| self.co.normalize_or_zero())
    }
    pub fn normal_update(&mut self, m: &BMesh) {
        self.normal = self.calc_normal(m)
    }
    pub fn calc_edge_angle(&self, m: &BMesh) -> Result<f32> {
        let [a, b] = self.link_edges[..] else {
            return Err("vertex needs exactly two edges".into());
        };
        let delta = |e: usize| m.verts[m.edges[e].other_vert(self.id).unwrap()].co - self.co;
        Ok(angle(delta(a), -delta(b)))
    }
    pub fn calc_shell_factor(&self, m: &BMesh) -> f32 {
        let mut t = 0.;
        let mut w = 0.;
        for &l in &self.link_loops {
            let lp = &m.loops[l];
            let a = lp.calc_angle(m);
            let d = self.normal.dot(m.faces[lp.face].normal).abs();
            t += a * if d > 1e-6 { d.recip() } else { 1. };
            w += a
        }
        if w == 0. { 1. } else { t / w }
    }
}
impl BMEdge {
    pub fn is_wire(&self) -> bool {
        self.link_faces.is_empty()
    }
    pub fn is_boundary(&self) -> bool {
        self.link_faces.len() == 1
    }
    pub fn is_manifold(&self) -> bool {
        self.link_faces.len() == 2
    }
    pub fn is_contiguous(&self, m: &BMesh) -> bool {
        self.is_manifold() && m.loops[self.link_loops[0]].vert != m.loops[self.link_loops[1]].vert
    }
    pub fn is_convex(&self, m: &BMesh) -> bool {
        !self.is_manifold() || self.calc_face_angle_signed(m).is_ok_and(|a| a >= 0.)
    }
    pub fn other_vert(&self, v: usize) -> Option<usize> {
        if self.verts[0] == v {
            Some(self.verts[1])
        } else if self.verts[1] == v {
            Some(self.verts[0])
        } else {
            None
        }
    }
    pub fn calc_length(&self, m: &BMesh) -> f32 {
        m.verts[self.verts[0]]
            .co
            .distance(m.verts[self.verts[1]].co)
    }
    pub fn calc_face_angle(&self, m: &BMesh) -> Result<f32> {
        Ok(self.calc_face_angle_signed(m)?.abs())
    }
    pub fn calc_face_angle_signed(&self, m: &BMesh) -> Result<f32> {
        let [a, b] = self.link_faces[..] else {
            return Err("edge needs exactly two faces".into());
        };
        let l = &m.loops[self.link_loops[0]];
        let dir = m.verts[m.loops[l.link_loop_next].vert].co - m.verts[l.vert].co;
        let (x, y) = (m.faces[a].normal, m.faces[b].normal);
        let theta = angle(x, y);
        Ok(if x.cross(y).dot(dir) < 0. {
            -theta
        } else {
            theta
        })
    }
    pub fn calc_tangent(&self, m: &BMesh, l: usize) -> Result<Vec3> {
        if !self.link_loops.contains(&l) {
            return Err("loop must be on edge".into());
        }
        let a = &m.loops[l];
        let b = &m.loops[a.link_loop_next];
        Ok(m.faces[a.face]
            .normal
            .cross(m.verts[b.vert].co - m.verts[a.vert].co)
            .normalize_or_zero())
    }
}
impl BMFace {
    fn points<'a>(&'a self, m: &'a BMesh) -> impl Iterator<Item = Vec3> + 'a {
        self.verts.iter().map(|&v| m.verts[v].co)
    }
    fn area_vector(&self, m: &BMesh) -> Vec3 {
        let base = m.verts[self.verts[0]].co;
        self.verts[1..]
            .windows(2)
            .map(|w| (m.verts[w[0]].co - base).cross(m.verts[w[1]].co - base))
            .sum()
    }
    pub fn calc_normal(&self, m: &BMesh) -> Vec3 {
        self.area_vector(m).normalize_or_zero()
    }
    pub fn normal_update(&mut self, m: &BMesh) {
        self.normal = self.calc_normal(m)
    }
    pub fn normal_flip(&self, m: &mut BMesh) {
        m.normal_flip(self.id)
    }
    pub fn calc_area(&self, m: &BMesh) -> f32 {
        self.area_vector(m).length() * 0.5
    }
    pub fn calc_perimeter(&self, m: &BMesh) -> f32 {
        self.edges.iter().map(|&e| m.edges[e].calc_length(m)).sum()
    }
    pub fn calc_center_median(&self, m: &BMesh) -> Vec3 {
        self.points(m).sum::<Vec3>() / self.verts.len() as f32
    }
    pub fn calc_center_bounds(&self, m: &BMesh) -> Vec3 {
        (self.points(m).reduce(Vec3::min).unwrap() + self.points(m).reduce(Vec3::max).unwrap())
            * 0.5
    }
    pub fn calc_center_median_weighted(&self, m: &BMesh) -> Vec3 {
        let len = self.calc_perimeter(m);
        if len == 0. {
            return Vec3::ZERO;
        }
        self.edges
            .iter()
            .map(|&i| {
                let e = &m.edges[i];
                let [a, b] = e.verts.map(|v| m.verts[v].co);
                (a + b) * a.distance(b)
            })
            .sum::<Vec3>()
            / (2. * len)
    }
}
impl BMLoop {
    fn span(&self, m: &BMesh) -> [Vec3; 2] {
        [self.link_loop_next, self.link_loop_prev]
            .map(|l| m.verts[m.loops[l].vert].co - m.verts[self.vert].co)
    }
    pub fn is_convex(&self, m: &BMesh) -> bool {
        let [a, b] = self.span(m);
        a.cross(b).dot(m.faces[self.face].normal) >= 0.
    }
    pub fn calc_angle(&self, m: &BMesh) -> f32 {
        let [a, b] = self.span(m);
        angle(a, b)
    }
    pub fn calc_normal(&self, m: &BMesh) -> Vec3 {
        let [a, b] = self.span(m);
        b.cross(a)
            .try_normalize()
            .unwrap_or(m.faces[self.face].normal)
    }
    pub fn calc_tangent(&self, m: &BMesh) -> Vec3 {
        let [a, b] = self.span(m);
        let v = (a.normalize_or_zero() + b.normalize_or_zero()).normalize_or_zero();
        if self.is_convex(m) { v } else { -v }
    }
}
