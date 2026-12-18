//! Reference cases evaluated with bpy 5.3.1, build 6dba84d904e6.
use super::{Matrix, QuaternionExt, VectorExt, bvhtree::BVHTree, geometry::*};
use glam::{Quat, Vec2, Vec3};

#[test]
fn vector_axes_and_rotations() {
    let v = Vec3::new(1., 2., 3.);
    assert_eq!(v.orthogonal(), Vec3::new(3., 3., -3.));
    assert_eq!(Vec3::ONE.orthogonal(), Vec3::new(1., 1., -2.));
    let q = v.to_track_quat('Z', 'Y');
    assert!((q * Vec3::Z - v.normalize()).length() < 1e-5);
    assert!((q.dot(Quat::from_xyzw(0.0723, 0.3064, 0.9238, 0.2181)).abs() - 1.0).abs() < 1e-4);
    assert!((Vec3::Z.to_track_quat('Z', 'Y') * Vec3::X + Vec3::X).length() < 1e-5);
    assert!((v.rotation_difference(-v) * v + v).length() < 1e-5);
    assert_eq!(Vec3::ZERO.normalized(), Vec3::ZERO);
    assert!(Vec3::ZERO.angle(v).is_err());
}

#[test]
fn matrix_order_and_quaternion_inverse() {
    let q = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let m = Matrix::LocRotScale(Some(Vec3::X), Some(q), Some(Vec3::splat(2.)));
    assert!((m * Vec3::X - Vec3::new(1., 2., 0.)).length() < 1e-5);
    assert!((m.inverted().unwrap() * (m * Vec3::ONE) - Vec3::ONE).length() < 1e-5);
    assert!((Quat::from(m.to_quaternion().unwrap()).dot(q) - 1.).abs() < 1e-5);
    assert!(Matrix::Scale(0., 3, None).unwrap().inverted().is_err());
    let q = Quat::from_xyzw(2., 0., 0., 0.);
    assert_eq!(q.inverted().to_array(), [-0.5, 0., 0., 0.]);
    assert_eq!(q.to_matrix().y_axis, Vec3::Y * (-7.));
}

#[test]
fn bezier_and_geometry() {
    let curve = interpolate_bezier(Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y, 3).unwrap();
    assert!(interpolate_bezier(Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y, 1).is_err());
    assert_eq!(curve, vec![Vec3::ZERO, Vec3::new(0.75, 0.5, 0.), Vec3::Y]);
    let pts = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y, Vec2::splat(0.5)];
    assert_eq!(convex_hull_2d(&pts), vec![0, 1, 2, 3]);
    assert_eq!(
        intersect_point_tri_2d(Vec2::X, Vec2::ZERO, Vec2::X, Vec2::Y),
        1
    );
    let p = Vec3::new(0.1, 0.2, 1.);
    assert_eq!(
        intersect_ray_tri(Vec3::ZERO, Vec3::X, Vec3::Y, -Vec3::Z, p, true),
        Some(p - Vec3::Z)
    );
}

#[test]
fn bvh_polygon_hits_nearest_and_misses() {
    let points = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y];
    let faces = [[0, 1, 2, 3]];
    assert!(BVHTree::FromPolygons(&points, &faces, true, 0.).is_err());
    let tree = BVHTree::FromPolygons(&points, &faces, false, 0.).unwrap();
    let origin = Vec3::new(0.5, 0.5, 1.);
    assert_eq!(
        tree.ray_cast(origin, -2. * Vec3::Z, 2.),
        Some((origin - Vec3::Z, Vec3::Z, 0, 1.))
    );
    assert_eq!(tree.ray_cast(origin, -Vec3::Z, 1.), None);
    assert_eq!(
        tree.find_nearest(origin, 2.),
        Some((origin - Vec3::Z, Vec3::Z, 0, 1.))
    );
    assert_eq!(tree.find_nearest_range(origin, 2.).len(), 2);
    assert!(tree.overlap(&tree).is_empty());
    let vertical = BVHTree::FromPolygons(
        &[origin, origin - Vec3::Z * 2., Vec3::X],
        &[[0, 1, 2]],
        true,
        0.,
    )
    .unwrap();
    assert_eq!(tree.overlap(&vertical), vec![(0, 0)]);
}
#[test]
fn bvh_partition_and_polygon_indices() {
    let mut points = vec![];
    let mut faces = vec![];
    for i in 0..30 {
        let v = Vec3::Z * (i as f32);
        points.extend([v, v + Vec3::X, v + Vec3::Y]);
        faces.push([3 * i, 3 * i + 1, 3 * i + 2]);
    }
    let tree = BVHTree::FromPolygons(&points, &faces, true, 0.).unwrap();
    let p = Vec3::new(0.2, 0.2, 22.75);
    assert_eq!(tree.ray_cast(p, Vec3::Z, 1.).unwrap().2, 23);
    assert_eq!(tree.ray_cast(p, -Vec3::Z, 1.).unwrap().2, 22);
    assert_eq!(tree.find_nearest(p, 1.).unwrap().2, 23);
    assert_eq!(tree.find_nearest_range(p, 1.).len(), 2);
}

#[test]
fn cdt_nested_boundaries() {
    let p = [
        Vec2::ZERO,
        Vec2::X,
        Vec2::ONE,
        Vec2::Y,
        Vec2::splat(0.2),
        Vec2::new(0.7, 0.2),
        Vec2::splat(0.7),
        Vec2::new(0.2, 0.7),
    ];
    let faces = [vec![0, 1, 2, 3], vec![4, 5, 6, 7]];
    let (v, e, f, _, oe, of) = delaunay_2d_cdt(&p, &[], &faces, 1, 1e-5).unwrap();
    assert_eq!((v.len(), e.len(), f.len()), (8, 17, 10));
    assert_eq!(of.iter().filter(|ids| ids.as_slice() == [0]).count(), 8);
    assert_eq!(of.iter().filter(|ids| ids.as_slice() == [0, 1]).count(), 2);
    let mut ids = oe.into_iter().flatten().collect::<Vec<_>>();
    ids.sort();
    assert_eq!(ids, (4..12).collect::<Vec<_>>());
    let (_, _, f, _, _, _) = delaunay_2d_cdt(&p, &[], &faces, 2, 1e-5).unwrap();
    assert_eq!(f.len(), 8);
    let (_, _, f, ov, oe, _) = delaunay_2d_cdt(&p[0..4], &[[0, 2], [1, 3]], &[], 0, 1e-5).unwrap();
    assert_eq!(f.len(), 4);
    assert!(ov[4].is_empty());
    assert_eq!(oe.iter().filter(|ids| !ids.is_empty()).count(), 4);
}

#[test]
fn polygon_corner_order() {
    let tess = |p: &[(f32, f32)]| {
        triangulate_polygon(
            &p.iter()
                .map(|&(x, y)| Vec3::new(x, y, 0.))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    assert_eq!(
        tess(&[(0., 0.), (1., 0.), (1., 1.), (0., 1.)]),
        [[0, 1, 2], [0, 2, 3]]
    );
    assert_eq!(
        tess(&[(0., 0.), (0.2, 0.5), (1., 1.), (0., 1.)]),
        [[0, 1, 3], [1, 2, 3]]
    );
    assert_eq!(
        tess(&[(0., 0.), (1., 0.), (1., 1.), (0.6, 0.3), (0., 1.)]),
        [[1, 2, 3], [3, 4, 0], [0, 1, 3]]
    );
    assert_eq!(
        tess(&[(0., 0.), (1., 0.), (2., 1.), (0.9, 1.7), (0., 1.)]),
        [[4, 0, 1], [1, 2, 3], [1, 3, 4]]
    );
    assert_eq!(
        tess(&[(0., 0.), (1., 0.), (2., 0.), (2., 1.), (0., 1.)]),
        [[4, 0, 1], [1, 2, 3], [1, 3, 4]]
    );
    assert_eq!(
        tess(&[(0., 0.), (1., 0.), (2., 0.), (3., 0.), (4., 0.), (5., 0.)]),
        [[5, 0, 1], [2, 3, 4], [4, 5, 1], [1, 2, 4]]
    );
    assert_eq!(
        tess(&[
            (0., 0.),
            (3., 0.),
            (3., 3.),
            (2., 3.),
            (2., 1.),
            (1., 1.),
            (1., 3.),
            (0., 3.)
        ]),
        [
            [1, 2, 3],
            [1, 3, 4],
            [6, 7, 0],
            [1, 4, 5],
            [5, 6, 0],
            [0, 1, 5]
        ]
    );
}

#[test]
fn plane_line_and_point_queries() {
    let [o, x, y, z] = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z];
    let p = Vec3::new(0.25, 0.5, 10.);
    assert_eq!(intersect_point_tri(p, o, x, y), Some(p - 10. * z));
    assert_eq!(intersect_point_tri(x + y, o, x, y), None);
    assert_eq!(
        intersect_plane_plane(x, 2. * x, y, 3. * y),
        Some((x + y, z))
    );
    assert_eq!(intersect_line_plane(-z, 2. * z, o, z, true), Some(o));
    assert_eq!(distance_point_to_plane(2. * z, o, 3. * z), 2.);
    assert_eq!(intersect_point_line(o, x, x), (x, 0.));
    assert_eq!(
        intersect_point_line_segment(4. * x + 3. * y, o, x),
        (x, 18_f32.sqrt())
    );
    assert_eq!(intersect_line_line(o, x, z, y + z), Some((o, z)));
    assert_eq!(intersect_line_line(o, x, z, x + z), None);
    assert_eq!(area_tri(o, x, y), 0.5);
    assert_eq!(volume_tetrahedron(o, x, z, y), 1. / 6.);
    let transformed = barycentric_transform(z, o, x, y, o, 4. * x, 3. * y);
    assert!(transformed.abs_diff_eq(z * 12_f32.sqrt(), 1e-6));
    let planes = [x, -x, y, -y, z, -z].map(|n| n.extend(-1.));
    let (points, ids) = points_in_planes(&planes, 1e-4, 1e-6);
    assert_eq!(points.len(), 8);
    assert_eq!(ids, [0, 1, 2, 3, 4, 5]);
    assert_eq!(points[0], Vec3::ONE);
    assert_eq!(points[7], -Vec3::ONE);
}

#[test]
fn circle_and_sphere_return_order() {
    let [o, x, y] = [Vec2::ZERO, Vec2::X, Vec2::Y];
    assert_eq!(
        intersect_line_sphere_2d(-2. * x, 2. * x, o, 1., true),
        (Some(x), Some(-x))
    );
    assert_eq!(
        intersect_line_sphere_2d(-2. * x + y, 2. * x + y, o, 1., true),
        (Some(y), None)
    );
    assert_eq!(
        intersect_line_sphere_2d(-2. * x, o, o, 1., true),
        (None, Some(-x))
    );
    assert_eq!(
        intersect_line_sphere_2d(-2. * x, o, o, 1., false),
        (Some(x), Some(-x))
    );
    assert_eq!(
        intersect_sphere_sphere_2d(o, 1., 2. * y, 1.),
        (Some(y), Some(y))
    );
    assert_eq!(intersect_sphere_sphere_2d(o, 1., o, 1.), (None, None));
    let (a, b) = intersect_sphere_sphere_2d(o, 1., x, 1.);
    assert!(a.unwrap().abs_diff_eq(Vec2::new(0.5, -0.8660254), 1e-6));
    assert!(b.unwrap().abs_diff_eq(Vec2::new(0.5, 0.8660254), 1e-6));
    assert_eq!(intersect_line_line_2d(o, x, 2. * x - y, 2. * x + y), None);
    assert_eq!(intersect_point_quad_2d(x, o, x, x + y, y), 1);
    assert!(intersect_tri_tri_2d(o, x, y, x + y, x, y));
}

#[test]
fn minimum_area_fit_and_packing() {
    let points = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    assert_eq!(box_fit_2d(&points), std::f32::consts::FRAC_PI_2);
    assert!(
        (box_fit_2d(&[Vec2::new(-1., 1.), Vec2::new(1., -1.)]) + std::f32::consts::FRAC_PI_4).abs()
            < 1e-6
    );
    let mut boxes = [[0., 0., 3., 1.], [0., 0., 2., 3.], [0., 0., 1., 2.]];
    assert_eq!(box_pack_2d(&mut boxes), Ok((3., 4.)));
    assert_eq!(
        boxes.map(|[x, y, _, _]| [x, y]),
        [[0., 3.], [0., 0.], [2., 0.]]
    );
    let mut boxes = [[0., 0., 1., 1.]; 6];
    assert_eq!(box_pack_2d(&mut boxes), Ok((3., 3.)));
    assert_eq!(
        boxes.map(|[x, y, _, _]| [x, y]),
        [[0., 0.], [0., 1.], [1., 0.], [1., 1.], [0., 2.], [2., 0.]]
    );
    let mut boxes = [
        [0., 0., 1., 1.],
        [0., 0., 1., 2.],
        [0., 0., 2., 1.],
        [0., 0., 2., 2.],
    ];
    assert_eq!(box_pack_2d(&mut boxes), Ok((3., 3.)));
    assert_eq!(
        boxes.map(|[x, y, _, _]| [x, y]),
        [[2., 2.], [2., 0.], [0., 2.], [0., 0.]]
    );
}

#[test]
fn native_blender_vectors_and_quaternions() {
    use super::{Quaternion, Vector};
    let mut v = Vector::new([1.0, 2., 3., 4.]);
    assert_eq!(v.w, 4.);
    assert_eq!(v.length_squared(), 30.);
    v.normalize();
    assert_eq!(v.w, 4.);
    assert!((v.x - 1. / 14_f32.sqrt()).abs() < 1e-6);
    assert_eq!(Vector::new([1., 0.]).cross(Vector::new([0., 1.])), 1.);
    let mut x = Vector::new([2., 0., 0.]);
    x[0] = 1.;
    assert_eq!(x.reflect(2. * x), -x);
    let mut q = Quaternion::new([0., 2., 0., 0.]);
    assert_eq!(q[1], 2.);
    q.normalize();
    assert_eq!(q[1], 1.);
    assert_eq!(q * Vector::new([0., 1., 0.]), Vector::new([0., -1., 0.]));
    assert_eq!(q.to_matrix() * x, x);
    assert_eq!(q * q.inverted(), Quaternion::default());
    let v = Vector::new([1., 2., 3.]);
    for (track, up, expected) in [
        ("-Z", 'Y', [0.3063929, 0.9237624, -0.2180707, -0.0723295]),
        ("Z", 'Y', [0.2180707, 0.0723295, 0.3063928, 0.9237624]),
        ("X", 'Y', [0.3708516, 0.7043434, 0.0624532, 0.602_054]),
        ("Y", 'Z', [0.8698511, 0.4365462, -0.1030546, -0.205_344]),
    ] {
        let q = v.to_track_quat(track, up).unwrap();
        for i in 0..4 {
            assert!((q[i] - expected[i]).abs() < 1e-6, "{track} {q:?}");
        }
    }
    assert!(v.to_track_quat("Z", 'Z').is_err());
}

#[test]
fn sphere_cast_handles_faces_edges_and_corners() {
    let b =
        BVHTree::FromPolygons(&[Vec3::ZERO, Vec3::X, Vec3::Y], &[[0, 1, 2]], true, 0.1).unwrap();
    for (x, y, t) in [
        (0.2, 0.2, 0.9),
        (-0.05, 0.1, 0.91339785),
        (-0.05, -0.05, 0.92928934),
    ] {
        let hit = b.ray_cast(Vec3::new(x, y, 1.), -Vec3::Z, 2.).unwrap();
        assert!((hit.3 - t).abs() < 1e-6, "{hit:?}");
    }
}

#[test]
fn quaternion_slerp_preserves_blender_hemisphere() {
    use super::Quaternion;
    let q = Quaternion::new([0., 2., 0., 0.]);
    let half = q.slerp(Quaternion::default(), 0.5).unwrap();
    assert!((half.w - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
    assert!((half.x - std::f32::consts::SQRT_2).abs() < 1e-6);
    let neg = Quaternion::new([-1., 0., 0., 0.]);
    assert_eq!(Quaternion::default().slerp(neg, 0.5).unwrap(), neg);
    assert!(q.slerp(neg, 2.).is_err());
}

#[test]
fn matrix_construction_and_axes() {
    use std::f32::consts::FRAC_PI_2;
    let xy = Matrix::Rotation(FRAC_PI_2, 2, None).unwrap();
    assert!((xy * Vec2::X).abs_diff_eq(Vec2::Y, 1e-6));
    let y = Matrix::Rotation(FRAC_PI_2, 3, "Y").unwrap();
    assert!((y * Vec3::X).abs_diff_eq(-Vec3::Z, 1e-6));
    let x = Matrix::Rotation(FRAC_PI_2, 4, 'X').unwrap();
    assert!((x * Vec3::Y).abs_diff_eq(Vec3::Z, 1e-6));
    assert_eq!(
        x,
        Matrix::Rotation(FRAC_PI_2, 4, Some(2. * Vec3::X)).unwrap()
    );
    assert_eq!(Matrix::Rotation(1., 3, Vec3::ZERO), Matrix::Identity(3));
    assert!(Matrix::Rotation(1., 3, "-X").is_err());
    assert!(Matrix::Rotation(1., 4, None).is_err());
    assert!(Matrix::Identity(5).is_err());
    assert!(xy.to_quaternion().is_err());
    assert!(Matrix::new(&[&[1., 2.], &[0.]]).is_err());
    let q = x.to_quaternion().unwrap();
    assert!((Matrix::from(q) * Vec3::Y).abs_diff_eq(Vec3::Z, 1e-6));
    assert_eq!(Matrix::LocRotScale(None, None, None), Matrix::default());
    let mut m = Matrix::new(&[&[1., 2.], &[3., 4.]]).unwrap();
    assert_eq!(m * Vec2::X, Vec2::new(1., 3.));
    m.transpose();
    assert_eq!(m * Vec2::X, Vec2::new(1., 2.));
    m.invert().unwrap();
    assert_eq!(m * Vec2::new(1., 2.), Vec2::X);
}

#[test]
fn sweep_contours_and_holes() {
    let square = vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
    let xyz = |line: &Vec<Vec2>| line.iter().map(|p| p.extend(0.)).collect::<Vec<Vec3>>();
    assert_eq!(
        tessellate_polygon(&[xyz(&square)]).unwrap(),
        [[1, 2, 3], [1, 3, 0]]
    );
    assert_eq!(
        tessellate_polygon(std::slice::from_ref(&square)).unwrap(),
        [[0, 3, 2], [0, 2, 1]]
    );
    let concave = vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::new(0.6, 0.3), Vec2::Y];
    assert_eq!(
        tessellate_polygon(&[xyz(&concave)]).unwrap(),
        [[1, 2, 3], [3, 4, 0], [1, 3, 0]]
    );
    let inner = square
        .iter()
        .map(|&v| v * 0.5 + Vec2::splat(0.25))
        .collect();
    assert_eq!(
        tessellate_polygon(&[xyz(&square), xyz(&inner)]).unwrap(),
        [
            [1, 2, 6],
            [6, 2, 3],
            [6, 3, 7],
            [7, 3, 0],
            [1, 6, 5],
            [4, 7, 0],
            [1, 5, 4],
            [1, 4, 0]
        ]
    );
}

// BVHTree.FromPolygons + ray_cast in Blender 5.3.1, including parallel slab boundaries.
#[test]
fn bvh_oblique_and_boundary_hits_across_partitions() {
    let mut points = vec![];
    let mut faces = vec![];
    for i in 0..7 {
        let v = Vec3::Z * (i as f32);
        points.extend([v, v + 2. * Vec3::X, v + 2. * Vec3::Y]);
        faces.push([3 * i, 3 * i + 1, 3 * i + 2]);
    }
    let tree = BVHTree::FromPolygons(&points, &faces, true, 0.).unwrap();
    let p = Vec3::new(0., 0.5, 8.);
    assert_eq!(tree.ray_cast(p, -Vec3::Z, 2.), None);
    assert_eq!(
        tree.ray_cast(p, -Vec3::Z, 2.01),
        Some((p - 2. * Vec3::Z, Vec3::Z, 6, 2.))
    );
    assert_eq!(tree.ray_cast(p - 0.001 * Vec3::X, -Vec3::Z, 10.), None);
    let (hit, normal, face, distance) = tree.ray_cast(p, Vec3::new(1., 0., -2.), 10.).unwrap();
    assert!(hit.distance(Vec3::new(1., 0.5, 6.)) < 1e-6);
    assert_eq!((normal, face), (Vec3::Z, 6));
    assert!((distance - 5f32.sqrt()).abs() < 1e-6);
}
