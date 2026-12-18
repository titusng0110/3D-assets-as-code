//! Owned static mesh buffers, in Blender local coordinates (metres, Z up).
use crate::{
    Result,
    bmesh::types::BMesh,
    mathutils::{bvhtree::BVHTree, geometry::triangulate_polygon},
};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use std::collections::BTreeMap;

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub diffuse_color: Vec4,
    pub metallic: f32,
    pub roughness: f32,
    pub emission_color: Vec3,
    pub emission_strength: f32,
    pub use_backface_culling: bool,
    pub surface: Option<String>,
    pub wear_color: Option<Vec3>,
}
#[derive(Default, Clone, Debug)]
pub struct MeshVertex {
    pub co: Vec3,
    pub normal: Vec3,
}
#[derive(Default, Clone, Debug)]
pub struct MeshEdge {
    pub vertices: [usize; 2],
    pub use_seam: bool,
    pub use_edge_sharp: bool,
}
#[derive(Default, Clone, Debug)]
pub struct MeshPolygon {
    pub vertices: Vec<usize>,
    pub material_index: usize,
    pub normal: Vec3,
    pub use_smooth: bool,
    pub loop_start: usize,
    pub loop_total: usize,
}
#[derive(Default, Clone, Debug)]
pub struct MeshLoop {
    pub vertex_index: usize,
    pub edge_index: usize,
    pub tangent: Vec3,
    pub bitangent_sign: f32,
}
#[derive(Default, Clone, Debug)]
pub struct MeshLoopTriangle {
    pub vertices: [usize; 3],
    pub loops: [usize; 3],
    pub polygon_index: usize,
}
#[derive(Default, Clone, Debug)]
pub struct Mesh {
    pub vertices: Vec<MeshVertex>,
    pub edges: Vec<MeshEdge>,
    pub polygons: Vec<MeshPolygon>,
    pub loops: Vec<MeshLoop>,
    pub loop_triangles: Vec<MeshLoopTriangle>,
    pub materials: Vec<Material>,
    pub uv_layers: Vec<Vec<Vec2>>,
    /// Resolved shading normals, rebuilt by update().
    pub corner_normals: Vec<Vec3>,
    /// Empty until authored. Zero entries use the computed corner normal.
    pub custom_normals: Vec<Vec3>,
    pub detail: Vec<[u8; 4]>,
    pub attributes: BTreeMap<String, Vec<f32>>,
    pub color_attributes: BTreeMap<String, Vec<Vec4>>,
}
#[derive(Clone, Debug)]
pub struct Object {
    pub name: String,
    pub data: Mesh,
    pub location: Vec3,
    pub rotation_quaternion: Quat,
    pub scale: Vec3,
}
impl Default for Object {
    fn default() -> Self {
        Self {
            name: String::new(),
            data: Mesh::default(),
            location: Vec3::ZERO,
            rotation_quaternion: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}
impl BMesh {
    pub fn to_mesh(&self, mesh: &mut Mesh) -> Result<()> {
        let mut out = Mesh {
            uv_layers: vec![Vec::new(); self.loops.layers.uv.len()],
            ..Default::default()
        };
        let mut vi = vec![0; self.verts.capacity_slots()];
        let mut ei = vec![0; self.edges.capacity_slots()];
        for v in self.verts.iter() {
            vi[v.id] = out.vertices.len();
            out.vertices.push(MeshVertex {
                co: v.co,
                normal: v.normal,
            })
        }
        for e in self.edges.iter() {
            ei[e.id] = out.edges.len();
            out.edges.push(MeshEdge {
                vertices: e.verts.map(|v| vi[v]),
                use_seam: e.seam,
                use_edge_sharp: !e.smooth,
            })
        }
        for f in self.faces.iter() {
            out.polygons.push(MeshPolygon {
                vertices: f.verts.iter().map(|&v| vi[v]).collect(),
                material_index: f.material_index,
                normal: f.normal,
                use_smooth: f.smooth,
                loop_start: out.loops.len(),
                loop_total: f.loops.len(),
            });
            for &l in &f.loops {
                let lp = &self.loops[l];
                out.loops.push(MeshLoop {
                    vertex_index: vi[lp.vert],
                    edge_index: ei[lp.edge],
                    ..Default::default()
                });
                for (i, uv) in out.uv_layers.iter_mut().enumerate() {
                    uv.push(lp[i].uv)
                }
            }
        }
        out.update()?;
        out.materials = std::mem::take(&mut mesh.materials);
        *mesh = out;
        Ok(())
    }
}
impl Mesh {
    pub fn copy(&self) -> Self {
        self.clone()
    }
    pub fn from_pydata(
        &mut self,
        vertices: &[Vec3],
        edges: &[[usize; 2]],
        faces: &[Vec<usize>],
    ) -> Result<()> {
        let mut m = crate::bmesh::new();
        for &v in vertices {
            m.verts.new(v);
        }
        for &e in edges {
            m.edges_mut().new(e)?;
        }
        for f in faces {
            m.faces_mut().new(f)?;
        }
        m.to_mesh(self)
    }
    pub fn calc_loop_triangles(&mut self) -> Result<()> {
        self.loop_triangles.clear();
        for (i, f) in self.polygons.iter().enumerate() {
            let points = f
                .vertices
                .iter()
                .map(|&v| self.vertices[v].co)
                .collect::<Vec<_>>();
            for tri in triangulate_polygon(&points)? {
                self.loop_triangles.push(MeshLoopTriangle {
                    polygon_index: i,
                    loops: tri.map(|j| f.loop_start + j),
                    vertices: tri.map(|j| f.vertices[j]),
                })
            }
        }
        Ok(())
    }
    pub fn update(&mut self) -> Result<()> {
        if self.validate() {
            return Err("invalid mesh connectivity or coordinates".into());
        }
        for v in &mut self.vertices {
            v.normal = Vec3::ZERO
        }
        for f in &mut self.polygons {
            let n = f.vertices.len();
            let a = self.vertices[f.vertices[0]].co;
            f.normal = f.vertices[1..]
                .windows(2)
                .map(|w| (self.vertices[w[0]].co - a).cross(self.vertices[w[1]].co - a))
                .sum::<Vec3>()
                .normalize_or_zero();
            for (i, &v) in f.vertices.iter().enumerate() {
                let x = self.vertices[f.vertices[(i + 1) % n]].co - self.vertices[v].co;
                let y = self.vertices[f.vertices[(i + n - 1) % n]].co - self.vertices[v].co;
                self.vertices[v].normal += f.normal * x.cross(y).length().atan2(x.dot(y));
            }
        }
        for v in &mut self.vertices {
            v.normal = v
                .normal
                .try_normalize()
                .unwrap_or_else(|| v.co.normalize_or_zero())
        }
        self.update_corner_normals();
        self.calc_loop_triangles()
    }
    pub fn validate(&self) -> bool {
        self.vertices.iter().any(|v| !v.co.is_finite())
            || self
                .edges
                .iter()
                .any(|e| e.vertices.iter().any(|&i| i >= self.vertices.len()))
            || self.polygons.iter().any(|f| {
                f.vertices.len() < 3
                    || f.loop_total != f.vertices.len()
                    || f.loop_start + f.loop_total > self.loops.len()
                    || f.vertices.iter().any(|&v| v >= self.vertices.len())
            })
            || self
                .loops
                .iter()
                .any(|l| l.vertex_index >= self.vertices.len() || l.edge_index >= self.edges.len())
            || (!self.custom_normals.is_empty() && self.custom_normals.len() != self.loops.len())
            || self.uv_layers.iter().any(|uv| uv.len() != self.loops.len())
    }
    pub fn validate_material_indices(&mut self) -> bool {
        let mut changed = false;
        for f in &mut self.polygons {
            if f.material_index >= self.materials.len().max(1) {
                f.material_index = 0;
                changed = true
            }
        }
        changed
    }
    pub fn transform(&mut self, matrix: Mat4) -> Result<()> {
        if !self.custom_normals.is_empty() {
            let linear = glam::Mat3::from_mat4(matrix);
            if linear.determinant() == 0. {
                return Err("cannot transform authored normals with a singular matrix".into());
            }
            let normal_matrix = linear.inverse().transpose();
            for n in &mut self.custom_normals {
                *n = (normal_matrix * *n).normalize_or_zero();
            }
        }
        for v in &mut self.vertices {
            v.co = matrix.transform_point3(v.co)
        }
        self.update()
    }
    pub fn flip_normals(&mut self) -> Result<()> {
        for f in &mut self.polygons {
            f.vertices[1..].reverse();
            let range = f.loop_start..f.loop_start + f.loop_total;
            let ls = &mut self.loops[range.clone()];
            ls[1..].reverse();
            let mut prev = ls[0].edge_index;
            for l in ls.iter_mut().rev() {
                std::mem::swap(&mut l.edge_index, &mut prev)
            }
            if !self.custom_normals.is_empty() {
                self.custom_normals[range.clone()][1..].reverse();
            }
            for uv in &mut self.uv_layers {
                uv[range.clone()][1..].reverse()
            }
        }
        self.update()
    }
    pub fn free_tangents(&mut self) {
        for l in &mut self.loops {
            l.tangent = Vec3::ZERO;
            l.bitangent_sign = 0.
        }
    }
    pub fn calc_tangents(&mut self) -> Result<()> {
        if self.uv_layers.is_empty() {
            return Err("UV layer required for tangents".into());
        }
        if self.loop_triangles.is_empty() {
            return Ok(());
        }
        bevy_mikktspace::generate_tangents(self).map_err(|e| format!("MikkTSpace: {e:?}"))
    }
    pub fn normals_split_custom_set(&mut self, normals: &[Vec3]) -> Result<()> {
        if normals.len() != self.loops.len() || normals.iter().any(|n| !n.is_finite()) {
            return Err("need one finite normal per corner".into());
        }
        self.custom_normals.resize(self.loops.len(), Vec3::ZERO);
        // A zero input preserves the current normal, including an existing override.
        for (out, n) in self.custom_normals.iter_mut().zip(normals) {
            if let Some(v) = n.try_normalize() {
                *out = v
            }
        }
        self.update_corner_normals();
        Ok(())
    }
    pub fn normals_split_custom_set_from_vertices(&mut self, normals: &[Vec3]) -> Result<()> {
        if normals.len() != self.vertices.len() {
            return Err("need one normal per vertex".into());
        }
        self.normals_split_custom_set(
            &self
                .loops
                .iter()
                .map(|l| normals[l.vertex_index])
                .collect::<Vec<_>>(),
        )
    }
}
impl bevy_mikktspace::Geometry for Mesh {
    fn num_faces(&self) -> usize {
        self.loop_triangles.len()
    }
    fn num_vertices_of_face(&self, _: usize) -> usize {
        3
    }
    fn position(&self, f: usize, v: usize) -> [f32; 3] {
        self.vertices[self.loop_triangles[f].vertices[v]]
            .co
            .to_array()
    }
    fn normal(&self, f: usize, v: usize) -> [f32; 3] {
        self.corner_normals[self.loop_triangles[f].loops[v]].to_array()
    }
    fn tex_coord(&self, f: usize, v: usize) -> [f32; 2] {
        self.uv_layers[0][self.loop_triangles[f].loops[v]].to_array()
    }
    fn set_tangent(&mut self, t: Option<bevy_mikktspace::TangentSpace>, f: usize, v: usize) {
        let idx = self.loop_triangles[f].loops[v];
        let l = &mut self.loops[idx];
        let [x, y, z, w] = t.unwrap_or_default().tangent_encoded();
        l.tangent = Vec3::new(x, y, z).try_normalize().unwrap_or(Vec3::X);
        l.bitangent_sign = w;
    }
}
impl Object {
    pub fn matrix_basis(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation_quaternion, self.location)
    }
    pub fn matrix_world(&self) -> Mat4 {
        self.matrix_basis()
    }
    pub fn bound_box(&self) -> [Vec3; 8] {
        let Some(min) = self.data.vertices.iter().map(|v| v.co).reduce(Vec3::min) else {
            return [Vec3::splat(-1.); 8];
        };
        let max = self
            .data
            .vertices
            .iter()
            .map(|v| v.co)
            .reduce(Vec3::max)
            .unwrap();
        [0, 1, 3, 2, 4, 5, 7, 6].map(|i| {
            Vec3::new(
                if i & 4 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 1 == 0 { min.z } else { max.z },
            )
        })
    }
    fn tree(&self) -> Result<BVHTree> {
        BVHTree::FromPolygons(
            &self.data.vertices.iter().map(|v| v.co).collect::<Vec<_>>(),
            &self
                .data
                .loop_triangles
                .iter()
                .map(|t| t.vertices)
                .collect::<Vec<_>>(),
            true,
            0.,
        )
    }
    fn hit(&self, h: Option<(Vec3, Vec3, usize, f32)>) -> (bool, Vec3, Vec3, isize) {
        h.map(|(p, n, i, _)| {
            (
                true,
                p,
                n,
                self.data.loop_triangles[i].polygon_index as isize,
            )
        })
        .unwrap_or((false, Vec3::ZERO, Vec3::ZERO, -1))
    }
    pub fn ray_cast(
        &self,
        origin: Vec3,
        direction: Vec3,
        distance: f32,
    ) -> Result<(bool, Vec3, Vec3, isize)> {
        Ok(self.hit(self.tree()?.ray_cast(origin, direction, distance)))
    }
    pub fn closest_point_on_mesh(
        &self,
        origin: Vec3,
        distance: f32,
    ) -> Result<(bool, Vec3, Vec3, isize)> {
        Ok(self.hit(self.tree()?.find_nearest(origin, distance)))
    }
}

impl Mesh {
    fn edge_users(&self) -> Vec<Vec<usize>> {
        let mut users = vec![vec![]; self.edges.len()];
        for (i, f) in self.polygons.iter().enumerate() {
            for l in &self.loops[f.loop_start..f.loop_start + f.loop_total] {
                users[l.edge_index].push(i)
            }
        }
        users
    }
    pub fn set_sharp_from_angle(&mut self, angle: f32) -> Result<()> {
        if !(0.0..=std::f32::consts::PI).contains(&angle) {
            return Err("expected angle in [0, pi]".into());
        }
        for (e, users) in self.edge_users().into_iter().enumerate() {
            self.edges[e].use_edge_sharp = match users[..] {
                [a, b] => self.polygons[a].normal.dot(self.polygons[b].normal) < angle.cos(),
                _ => false,
            }
        }
        for f in &mut self.polygons {
            f.use_smooth = true
        }
        self.update()
    }
    pub fn calc_smooth_groups(&self, use_bitflags: bool) -> Result<(Vec<u32>, usize)> {
        let users = self.edge_users();
        let mut ids = vec![0; self.polygons.len()];
        let mut total = 0;
        for start in 0..ids.len() {
            if ids[start] != 0 {
                continue;
            }
            let mut todo = vec![start];
            let mut group = vec![];
            let mut taken = 0u32;
            while let Some(f) = todo.pop() {
                if ids[f] != 0 {
                    continue;
                }
                ids[f] = u32::MAX;
                group.push(f);
                let p = &self.polygons[f];
                for l in &self.loops[p.loop_start..p.loop_start + p.loop_total] {
                    let adj = &users[l.edge_index];
                    for &other in adj {
                        if ids[other] != 0 {
                            if ids[other] != u32::MAX {
                                taken |= ids[other]
                            }
                            continue;
                        }
                        if adj.len() == 2
                            && !self.edges[l.edge_index].use_edge_sharp
                            && p.use_smooth
                            && self.polygons[other].use_smooth
                        {
                            todo.push(other)
                        }
                    }
                }
            }
            let id = if use_bitflags {
                let n = taken.trailing_ones();
                total = total.max(n as usize + 1);
                1u32.checked_shl(n)
                    .ok_or("more than 32 adjacent smoothing groups")?
            } else {
                total += 1;
                total as u32
            };
            for f in group {
                ids[f] = id
            }
        }
        Ok((ids, total))
    }
    // Each fan is a set of smooth corners at one vertex. Joining at edges
    // rather than vertices keeps sharp creases and disconnected fans separate.
    fn update_corner_normals(&mut self) {
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i]
            }
            i
        }
        let mut parents: Vec<_> = (0..self.loops.len()).collect();
        let mut ends: Vec<Option<[usize; 2]>> = vec![None; self.edges.len()];
        let mut weights = vec![Vec3::ZERO; self.loops.len()];
        let users = self.edge_users();
        for p in &self.polygons {
            for k in 0..p.loop_total {
                let i = p.loop_start + k;
                let j = p.loop_start + (k + 1) % p.loop_total;
                let prev = p.loop_start + (k + p.loop_total - 1) % p.loop_total;
                let pt = |idx: usize| self.vertices[self.loops[idx].vertex_index].co;
                let (x, y) = (pt(j) - pt(i), pt(prev) - pt(i));
                weights[i] = p.normal * x.cross(y).length().atan2(x.dot(y));
                let e = self.loops[i].edge_index;
                if !p.use_smooth || self.edges[e].use_edge_sharp || users[e].len() != 2 {
                    continue;
                }
                let pair = if self.loops[i].vertex_index == self.edges[e].vertices[0] {
                    [i, j]
                } else {
                    [j, i]
                };
                if let Some([a, b]) = ends[e] {
                    for (s, t) in [(a, pair[0]), (b, pair[1])] {
                        let u = root(&mut parents, s);
                        parents[u] = root(&mut parents, t);
                    }
                } else {
                    ends[e] = Some(pair)
                }
            }
        }
        let mut sums = vec![Vec3::ZERO; parents.len()];
        for (i, &w) in weights.iter().enumerate() {
            sums[root(&mut parents, i)] += w
        }
        self.corner_normals = (0..parents.len())
            .map(|i| {
                if let Some(&n) = self.custom_normals.get(i)
                    && n != Vec3::ZERO
                {
                    return n;
                }
                sums[root(&mut parents, i)]
                    .try_normalize()
                    .unwrap_or(self.vertices[self.loops[i].vertex_index].normal)
            })
            .collect();
    }
}
