"""Topology, winding and dimensional checks on real BMesh primitives."""

from math import pi, tau
from unittest import TestCase

import bpy
import bmesh
from mathutils import Matrix, Quaternion, Vector

from lib import geometry as g
from lib.export import reset_scene
from lib.materials import pbr_material


class GeometryTests(TestCase):
    def setUp(self):
        self.mesh = bmesh.new()
        self.addCleanup(self.mesh.free)

    def assert_solid(self, vertices, faces, triangles):
        self.mesh.normal_update()
        self.assertEqual(len(self.mesh.verts), vertices)
        self.assertEqual(len(self.mesh.faces), faces)
        self.assertEqual(sum(len(face.verts) - 2 for face in self.mesh.faces), triangles)
        self.assertTrue(all(edge.is_manifold and edge.is_contiguous for edge in self.mesh.edges))
        self.assertTrue(all(face.calc_area() > 0 for face in self.mesh.faces))
        self.assertGreater(self.mesh.calc_volume(signed=True), 0)

    def assert_vector(self, actual, expected, delta=1e-5):
        self.assertLess((Vector(actual) - Vector(expected)).length, delta)

    def test_explicit_ring_order_and_bridge_seam(self):
        angles = [0, pi / 2, pi, 3 * pi / 2]
        first = g.add_ring(self.mesh, angles, (1, 2, 1, 2), 0)
        second = g.add_ring(self.mesh, angles, (1, 2, 1, 2), 1)
        walls = g.bridge_rings(self.mesh, first, second)
        self.assert_vector(first[1].co, (0, 2, 0))
        self.assertEqual(list(walls[-1].verts), [first[-1], first[0], second[0], second[-1]])
        self.assertEqual(len(self.mesh.faces), 4)
        self.assertTrue(all(len(face.verts) == 4 for face in walls))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            g.bridge_rings(self.mesh, first, second)
        with self.assertRaisesRegex(ValueError, "equal"):
            g.bridge_rings(self.mesh, first[:-1], second)
        self.assertEqual(len(self.mesh.faces), 4)

    def test_close_loft_caps_wall_order_and_materials(self):
        angles = [i * tau / 5 for i in range(5)]
        rings = [g.add_ring(self.mesh, angles, [1] * 5, z) for z in (0, 1, 2)]
        start, rows, end = g.close_loft(self.mesh, rings, 1, start_material=2, end_material=3, smooth=True)
        self.assert_solid(15, 12, 26)
        self.assertEqual(list(rows[1][0].verts), [rings[1][0], rings[1][1], rings[2][1], rings[2][0]])
        self.assertEqual((start.material_index, end.material_index), (2, 3))
        self.assertFalse(start.smooth or end.smooth)
        self.assertTrue(all(face.smooth and face.material_index == 1 for row in rows for face in row))
        self.assertLess(start.normal.z, -0.99)
        self.assertGreater(end.normal.z, 0.99)

    def test_rotated_box_preserves_dimensions_and_center(self):
        center = Vector((3, -1, 2))
        rotation = Quaternion(Vector((1, 2, 3)).normalized(), 0.65)
        vertices = g.add_box(self.mesh, center, (2, 4, 6), 7, rotation=rotation)
        self.assert_solid(8, 6, 12)
        self.assert_vector(vertices[0].co, center + rotation @ Vector((-1, -2, -3)))
        self.assertAlmostEqual(self.mesh.calc_volume(), 48, places=4)
        self.assertTrue(all(face.material_index == 7 and not face.smooth for face in self.mesh.faces))

    def test_box_and_beam_append_without_touching_existing_geometry(self):
        box = g.add_box(self.mesh, (0, 0, 0), (1, 1, 1), 2, smooth=True)
        before = [vertex.co.copy() for vertex in box]
        start, end = g.add_beam(self.mesh, (2, 2, 0), (2, 2, 3), 1, 2, 3, roll=pi / 3)
        self.assert_solid(16, 12, 24)
        self.assertEqual([vertex.co for vertex in box], before)
        self.assert_vector(sum((vertex.co for vertex in start), Vector((0, 0, 0))) / 4, (2, 2, 0))
        self.assert_vector(sum((vertex.co for vertex in end), Vector((0, 0, 0))) / 4, (2, 2, 3))
        self.assertAlmostEqual((start[1].co - start[0].co).length, 1, places=5)
        self.assertAlmostEqual((start[2].co - start[1].co).length, 2, places=5)
        self.assertEqual(sum(face.smooth for face in self.mesh.faces), 6)

    def test_tapered_oriented_cylinder_with_phase(self):
        start, end = Vector((1, 2, 3)), Vector((3, 4, 6))
        axis = (end - start).normalized()
        lower, upper = g.add_cylinder(self.mesh, start, end, 2, 4, end_radius=1,
                                      sides=8, phase=pi / 4, start_material=2, end_material=3)
        self.assert_solid(16, 10, 28)
        for ring, center, radius in ((lower, start, 2), (upper, end, 1)):
            self.assert_vector(sum((v.co for v in ring), Vector((0, 0, 0))) / 8, center)
            for vertex in ring:
                self.assertAlmostEqual((vertex.co - center).dot(axis), 0, places=5)
                self.assertAlmostEqual((vertex.co - center).length, radius, places=5)
        caps = [face for face in self.mesh.faces if len(face.verts) == 8]
        self.assertEqual({face.material_index for face in caps}, {2, 3})
        self.assertGreater((lower[1].co - lower[0].co).cross(lower[2].co - lower[1].co).dot(axis), 0)

    def test_curved_tube_retains_centres_radii_and_frame_continuity(self):
        path = [(0, 0, 0), (0, 0, 1), (0.7, 0, 1.7), (1.6, 0, 1.8)]
        radii = (0.3, 0.25, 0.2, 0.15)
        rings = g.add_tube(self.mesh, path, radii, sides=10, material=1, smooth=True)
        self.assert_solid(40, 32, 76)
        axes = []
        for ring, point, radius in zip(rings, path, radii, strict=True):
            self.assert_vector(sum((v.co for v in ring), Vector((0, 0, 0))) / 10, point)
            for vertex in ring:
                self.assertAlmostEqual((vertex.co - Vector(point)).length, radius, places=5)
            axes.append((ring[0].co - Vector(point)).normalized())
        self.assertTrue(all(a.dot(b) > 0.75 for a, b in zip(axes[:-1], axes[1:], strict=True)))
        self.assertEqual(sum(face.smooth for face in self.mesh.faces), 30)

    def test_concave_panel_winds_outward_and_keeps_independent_faces(self):
        outline = [(0, 0, 0), (2, 0, 0), (2, 0, 2), (1, 0, 1), (0, 0, 2)]
        front, back = g.add_panel(self.mesh, outline[::-1], (0.3, 0.5, 0), 1, back_material=2, side_material=3)
        self.assert_solid(10, 7, 16)
        for a, b, point in zip(front, back, outline[::-1], strict=True):
            self.assert_vector(a.co, point)
            self.assert_vector(b.co - a.co, (0.3, 0.5, 0))
        caps = {face.material_index: face for face in self.mesh.faces if len(face.verts) == 5}
        self.assertLess(caps[1].normal.y, -0.99)
        self.assertGreater(caps[2].normal.y, 0.99)
        self.assertEqual(sum(face.material_index == 3 for face in self.mesh.faces), 5)

    def test_ellipsoid_orientation_semi_axes_and_smooth_faces(self):
        center = Vector((2, 3, 4))
        vertices = g.add_ellipsoid(self.mesh, center, (1, 2, 3), 6, axis=(1, 0, 0),
                                    subdivisions=2, smooth=True)
        self.assert_solid(42, 80, 80)
        self.assertEqual(set(vertices), set(self.mesh.verts))
        for vertex in vertices:
            x, y, z = vertex.co - center
            self.assertAlmostEqual((x / 3) ** 2 + (y / 2) ** 2 + z ** 2, 1, places=5)
        self.assertTrue(all(face.smooth and face.material_index == 6 for face in self.mesh.faces))

    def test_elliptical_loft_with_descending_order_and_radial_step(self):
        rings = g.add_loft(self.mesh, ((2, 0.1, 0, 0.5, 0.4), (1, 0, 0, 0.5, 0.5),
                                       (1, 0, 0, 1, 1), (0, 0, 0, 1, 1)), 8, 1)
        self.assert_solid(32, 26, 60)
        self.assert_vector(rings[0][0].co, (0.6, 0, 2))
        self.assert_vector(rings[1][2].co, (0, 0.5, 1))
        self.assert_vector(rings[-1][0].co, (1, 0, 0))

    def test_lathe_poles_and_axis_reversal(self):
        rings = g.add_lathe(self.mesh, ((2, 0), (1, 1), (-1, 1), (-2, 0)), 3, origin=(4, 0, 0),
                           axis=(1, 0, 0), sides=6, smooth=True)
        self.assert_solid(14, 18, 24)
        self.assertEqual([len(ring) for ring in rings], [1, 6, 6, 1])
        self.assert_vector(rings[0][0].co, (6, 0, 0))
        self.assert_vector(rings[-1][0].co, (2, 0, 0))
        self.assertEqual(sum(len(face.verts) == 3 for face in self.mesh.faces), 12)
        self.assertTrue(all(face.smooth and face.material_index == 3 for face in self.mesh.faces))

    def test_open_lathe_step_has_two_boundary_loops(self):
        rings = g.add_lathe(self.mesh, ((-1, 2), (0, 2), (0, 1), (1, 1)), 0,
                           sides=7, caps=False)
        self.assertEqual(len(rings), 4)
        self.assertEqual(len(self.mesh.faces), 21)
        self.assertEqual(sum(edge.is_boundary for edge in self.mesh.edges), 14)
        self.assertTrue(all(face.calc_area() > 0 for face in self.mesh.faces))

    def test_capped_lathe_preserves_flat_end_caps(self):
        g.add_lathe(self.mesh, ((0, 1), (1, 2), (2, 0)), 0, sides=8, smooth=True)
        self.assert_solid(17, 17, 30)
        cap, = [face for face in self.mesh.faces if not face.smooth]
        self.assertEqual(len(cap.verts), 8)
        self.assertLess(cap.normal.z, -0.99)

    def test_reversed_lathe_keeps_the_same_phase_ray(self):
        first = g.add_lathe(self.mesh, ((0, 1), (1, 1)), 0, sides=6, phase=pi / 3)
        second = g.add_lathe(self.mesh, ((3, 1), (2, 1)), 0, sides=6, phase=pi / 3)
        self.assert_vector(first[0][0].co.xy, second[0][0].co.xy)
        self.assert_solid(24, 16, 40)

    def test_torus_manifold_ring_counts_and_section_dimensions(self):
        rings = g.add_torus(self.mesh, (1, 2, 3), 2, 0.5, 4, axis=(1, 0, 0),
                           major_segments=10, minor_segments=8)
        self.assert_solid(80, 80, 160)
        self.assertEqual([len(ring) for ring in rings], [8] * 10)
        for ring in rings:
            center = sum((v.co for v in ring), Vector((0, 0, 0))) / 8
            self.assertAlmostEqual((center - Vector((1, 2, 3))).length, 2, places=5)
            self.assertAlmostEqual(center.x, 1, places=5)
            for vertex in ring:
                self.assertAlmostEqual((vertex.co - center).length, 0.5, places=5)

    def test_polygon_direction_interpolates_the_chord_periodically(self):
        angle = 0.27 * pi / 2
        for turns in (-3, -1, 0, 2, 6):
            point = g.polygon_direction(angle + turns * tau, 4)
            self.assertAlmostEqual(point[0], 0.73, places=12)
            self.assertAlmostEqual(point[1], 0.27, places=12)
        self.assertLess(Vector(point).length, 1)

    def test_profile_sampling_interpolates_parameters_without_geometry(self):
        stations = [(0, 1, 2), (2, 3, 6), (3, 4, 8)]
        self.assertEqual(g.sample_profile(stations, 0.5), (1.5, 3.0))
        self.assertEqual(g.sample_profile(stations, 2), (3.0, 6.0))
        self.assertEqual(g.sample_profile(stations, 3), (4.0, 8.0))
        with self.assertRaisesRegex(ValueError, "outside"):
            g.sample_profile(stations, 4)
        self.assertEqual(len(self.mesh.verts), 0)

    def test_invalid_primitives_leave_mesh_untouched(self):
        candidates = [
            lambda: g.add_ring(self.mesh, (0, 1, tau), (1, 1, 1), 0),
            lambda: g.add_ring(self.mesh, (0, 1, 2), (1, 1), 0),
            lambda: g.add_ring(self.mesh, (0, pi / 2, pi), (1, float("nan"), 1), 0),
            lambda: g.add_box(self.mesh, (0, 0, 0), (1, -1, 1), 0),
            lambda: g.add_box(self.mesh, (0, 0, 0), (1, 1, 1), 0, rotation=Matrix.Diagonal((2, 1, 1))),
            lambda: g.add_cylinder(self.mesh, (0, 0, 0), (0, 0, 0), 1, 0),
            lambda: g.add_cylinder(self.mesh, (0, 0, 0), (0, 0, 1), 1, 0, sides=2),
            lambda: g.add_cylinder(self.mesh, (0, 0, 0), (0, 0, 1), 1, -1),
            lambda: g.add_beam(self.mesh, (0, 0, 0), (0, 0, 1), 1, 1, 0, up_hint=(0, 0, 0)),
            lambda: g.add_tube(self.mesh, ((0, 0, 0), (0, 0, 1), (0, 0, 0)), (1, 1, 1), sides=5, material=0),
            lambda: g.add_tube(self.mesh, ((0, 0, 0), (0, 0, 1)), (1,), sides=5, material=0),
            lambda: g.add_ellipsoid(self.mesh, (0, 0, 0), (1, 1, 1), 0, subdivisions=0),
            lambda: g.add_ellipsoid(self.mesh, (0, 0, 0), (1, 1, 1), 0, axis=(0, 0, 0)),
            lambda: g.add_panel(self.mesh, ((0, 0, 0), (2, 0, 0), (0, 2, 0)), (1, 0, 0), 0),
            lambda: g.add_panel(self.mesh, ((0, 0, 0), (2, 0, 0), (0, 2, 0)), (0, 0, 0), 0),
            lambda: g.add_panel(self.mesh, ((0, 0, 0), (2, 2, 0), (2, 0, 0), (0, 2, 0)), (0, 0, 1), 0),
            lambda: g.close_loft(self.mesh, (), 0),
            lambda: g.add_loft(self.mesh, ((0, 0, 0, 1, 1),) * 2 + ((1, 0, 0, 1, 1),), 6, 0),
            lambda: g.add_lathe(self.mesh, ((0, 1), (1, 0), (2, 1)), 0),
            lambda: g.add_lathe(self.mesh, ((0, 1), (0, 1), (1, 1)), 0),
            lambda: g.add_torus(self.mesh, (0, 0, 0), 1, 1, 0),
            lambda: g.add_torus(self.mesh, (0, 0, 0), 2, 1, 0, minor_segments=2),
            lambda: g.polygon_direction(float("inf"), 4),
            lambda: g.polygon_direction(0, 2),
        ]
        for index, make in enumerate(candidates):
            with self.subTest(case=index), self.assertRaises(ValueError):
                make()
            self.assertEqual((len(self.mesh.verts), len(self.mesh.faces)), (0, 0))

    def test_mesh_object_assigns_slots_and_places_pivot(self):
        reset_scene()
        mats = [pbr_material("A", "FFFFFF"), pbr_material("B", "000000")]
        g.add_box(self.mesh, (0, 0, 1), (2, 2, 2), 1)
        obj = g.mesh_object("Test box", self.mesh, mats, pivot=(0, 0, 1))
        self.assertTrue(self.mesh.is_valid)
        self.assertEqual(list(obj.data.materials), mats)
        self.assertTrue(all(face.material_index == 1 for face in obj.data.polygons))
        self.assert_vector(obj.matrix_world.translation, (0, 0, 1))
        self.assertAlmostEqual(min((obj.matrix_world @ v.co).z for v in obj.data.vertices), 0, places=5)
        with self.assertRaisesRegex(ValueError, "material"):
            g.mesh_object("Bad slot", self.mesh, mats[:1])
