//! Point containment after projection onto the face plane.
use super::types::{BMFace, BMesh};
use glam::{Vec2, Vec3};

/// The face holds indices, so its owning mesh supplies the corner positions.
/// As in BMesh, update the face normal after editing vertices.
pub fn intersect_face_point(bm: &BMesh, face: &BMFace, point: Vec3) -> bool {
    if !face.is_valid || face.verts.len() < 3 || face.normal == Vec3::ZERO {
        return false;
    }
    let n = face.normal;
    let x = Vec3::Z
        .cross(n)
        .try_normalize()
        .unwrap_or(Vec3::X * n.z.signum());
    let y = n.cross(x);
    let project = |p: Vec3| Vec2::new(x.dot(p - point), y.dot(p - point));
    let mut a = project(bm.verts[*face.verts.last().unwrap()].co);
    let mut inside = false;
    for &v in &face.verts {
        let b = project(bm.verts[v].co);
        if (a.y > 0.0) != (b.y > 0.0) && a.x - a.y * (b.x - a.x) / (b.y - a.y) > 0.0 {
            inside = !inside;
        }
        a = b;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projected_point_and_half_open_edges() {
        let mut mesh = crate::bmesh::new();
        let vs = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y].map(|co| mesh.verts.new(co));
        let id = mesh.faces_mut().new(&vs).unwrap();
        mesh.normal_update();
        let contains = |p| intersect_face_point(&mesh, &mesh.faces[id], p);
        assert!(contains(Vec3::new(0.25, 0.5, 12.)));
        assert!(contains(Vec3::ZERO));
        assert!(!contains(Vec3::new(1., 0.5, 0.)));
        assert!(!contains(Vec3::new(0.5, 1., 0.)));
        assert!(!contains(Vec3::new(0.5, -0.1, -2.)));
    }
}
