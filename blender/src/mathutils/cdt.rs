use glam::Vec2;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{HashMap, VecDeque};

/// Positions, edges, faces and the three corresponding input-ID tables.
pub type Cdt = (
    Vec<Vec2>,
    Vec<[usize; 2]>,
    Vec<Vec<usize>>,
    Vec<Vec<usize>>,
    Vec<Vec<usize>>,
    Vec<Vec<usize>>,
);

fn inside(vertices: &[Vec2], face: &[usize], p: Vec2) -> bool {
    let mut inside = false;
    for (&i, &j) in face.iter().zip(face.iter().cycle().skip(1)) {
        let a = vertices[i];
        let b = vertices[j];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

/// 0 = full hull, 1 = bounded triangles, 2 = bounded triangles without holes.
/// The returned edge IDs use the per-face stride in Blender 5.3.1.
pub fn delaunay_2d_cdt(
    vert_coords: &[Vec2],
    edges: &[[usize; 2]],
    faces: &[Vec<usize>],
    output_type: u8,
    epsilon: f32,
) -> Result<Cdt, String> {
    if output_type > 2 {
        return Err("only triangular CDT output modes 0, 1 and 2 are supported".into());
    }
    if !epsilon.is_finite() || epsilon <= 0.0 {
        return Err("invalid CDT epsilon".into());
    }
    if faces.iter().any(|f| f.len() < 3) {
        return Err("face must have at least three corners".into());
    }
    if edges
        .iter()
        .flatten()
        .chain(faces.iter().flatten())
        .any(|&i| i >= vert_coords.len())
    {
        return Err("invalid CDT vertex index".into());
    }
    let mut mesh = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
    let mut handles: Vec<spade::handles::FixedVertexHandle> = vec![];
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut orig_verts: Vec<Vec<usize>> = vec![];
    for (id, &v) in vert_coords.iter().enumerate() {
        let pt = Point2::new(v.x as f64, v.y as f64);
        if !v.is_finite() {
            return Err("non-finite CDT coordinates".into());
        }
        let x = (v.x / epsilon).floor() as i64;
        let y = (v.y / epsilon).floor() as i64;
        let mut nearby = None;
        'cell: for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(prev) = cells.get(&(x.saturating_add(dx), y.saturating_add(dy))) {
                    for &i in prev {
                        if v.distance_squared(vert_coords[i]) < epsilon * epsilon {
                            nearby = Some(handles[i]);
                            break 'cell;
                        }
                    }
                }
            }
        }
        if nearby.is_none() {
            cells.entry((x, y)).or_default().push(id);
        }
        let h = match nearby {
            Some(h) => h,
            None => mesh.insert(pt).map_err(|e| format!("CDT vertex: {e}"))?,
        };
        handles.push(h);
        if h.index() == orig_verts.len() {
            orig_verts.push(vec![])
        }
        orig_verts[h.index()].push(id);
    }

    let mut constraints: Vec<_> = edges.iter().copied().enumerate().collect();
    let stride = faces
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or_default()
        .max(edges.len());
    for (id, face) in faces.iter().enumerate() {
        for (i, &v) in face.iter().enumerate() {
            constraints.push(((id + 1) * stride + i, [v, face[(i + 1) % face.len()]]));
        }
    }
    for &(_, [a, b]) in &constraints {
        if handles[a] != handles[b] {
            mesh.add_constraint_and_split(handles[a], handles[b], |point| point);
        }
    }
    let vertices: Vec<_> = mesh
        .vertices()
        .map(|v| Vec2::new(v.position().x as f32, v.position().y as f32))
        .collect();
    orig_verts.resize_with(vertices.len(), Vec::new);
    let mut adjacent = vec![vec![]; mesh.num_inner_faces() + 1];
    for edge in mesh.undirected_edges() {
        let e = edge.as_directed();
        let a = e.face().index();
        let b = e.rev().face().index();
        let cost = usize::from(edge.is_constraint_edge());
        adjacent[a].push((b, cost));
        adjacent[b].push((a, cost));
    }
    // 0/1 BFS across the dual graph counts crossings from the unbounded face.
    let mut depth = vec![usize::MAX; adjacent.len()];
    let mut queue = VecDeque::from([0]);
    depth[0] = 0;
    while let Some(id) = queue.pop_front() {
        for &(other, cost) in &adjacent[id] {
            if depth[id] + cost < depth[other] {
                depth[other] = depth[id] + cost;
                if cost == 0 {
                    queue.push_front(other)
                } else {
                    queue.push_back(other)
                }
            }
        }
    }
    let keep = |id: usize| {
        id != 0
            && match output_type {
                0 => true,
                1 => depth[id] > 0,
                _ => depth[id] % 2 == 1,
            }
    };
    let mut out_edges = vec![];
    let mut orig_edges = vec![];
    let mut ids: HashMap<[usize; 2], Vec<usize>> = HashMap::new();
    for &(id, [i, j]) in &constraints {
        let mut pair = [handles[i].index(), handles[j].index()];
        pair.sort_unstable();
        ids.entry(pair).or_default().push(id);
    }
    for edge in mesh.undirected_edges() {
        let e = edge.as_directed();
        if !edge.is_constraint_edge() && !keep(e.face().index()) && !keep(e.rev().face().index()) {
            continue;
        }
        let pair = edge.vertices().map(|v| v.index());
        out_edges.push(pair);
        let mut src = vec![];
        if edge.is_constraint_edge() {
            let mut key = pair;
            key.sort_unstable();
            // A crossed or subdivided constraint can have several parent segments.
            if let Some(direct) = ids.get(&key) {
                src.extend_from_slice(direct);
            }
            for &(id, [a, b]) in &constraints {
                if src.contains(&id) {
                    continue;
                }
                let u = vertices[handles[a].index()];
                let d = vertices[handles[b].index()] - u;
                if d.length_squared() > 0.0
                    && pair.iter().all(|&index| {
                        let delta = vertices[index] - u;
                        let t = (delta.dot(d) / d.length_squared()).clamp(0.0, 1.0);
                        (delta - t * d).length() <= epsilon
                    })
                {
                    src.push(id);
                }
            }
            src.sort_unstable();
        }
        orig_edges.push(src);
    }
    let mut out_faces = vec![];
    let mut orig_faces = vec![];
    for tri in mesh.inner_faces() {
        if !keep(tri.index()) {
            continue;
        }
        let corners = tri.vertices().map(|v| v.index());
        let center = corners.map(|i| vertices[i]).into_iter().sum::<Vec2>() / 3.0;
        let src = faces
            .iter()
            .enumerate()
            .filter_map(|(id, f)| inside(vert_coords, f, center).then_some(id))
            .collect();
        out_faces.push(corners.to_vec());
        orig_faces.push(src);
    }
    Ok((
        vertices, out_edges, out_faces, orig_verts, orig_edges, orig_faces,
    ))
}
