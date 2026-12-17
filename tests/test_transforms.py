"""Behavioral checks for frames, BMesh reflections, and world-space pivots."""

from math import pi
from unittest import TestCase

import bpy
import bmesh
from mathutils import Matrix, Vector

from lib.export import reset_scene
from lib.geometry import add_box, mesh_object
from lib.transforms import align_axis, local_frame, mirror_geometry, set_pivot, transform_vertices


class TransformTests(TestCase):
    def setUp(self):
        self.mesh = bmesh.new()
        self.addCleanup(self.mesh.free)

    def assert_vector(self, actual, expected, delta=1e-5):
        self.assertLess((Vector(actual) - Vector(expected)).length, delta)

    def assert_rotation(self, matrix, direction):
        self.assertAlmostEqual(matrix.determinant(), 1, places=5)
        self.assert_vector(matrix.col[2], Vector(direction).normalized())
        for i, column in enumerate(matrix.transposed()):
            self.assertAlmostEqual(column.length, 1, places=6)
            for j in range(i):
                self.assertAlmostEqual(column.dot(matrix.col[j]), 0, places=6)

    def test_alignment_covers_cardinal_and_arbitrary_directions(self):
        for direction in ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1), (1, 2, 3)):
            with self.subTest(direction=direction):
                self.assert_rotation(align_axis(direction), direction)

    def test_up_hint_projection_and_deterministic_parallel_fallback(self):
        direction = Vector((1, 2, 3)).normalized()
        up = Vector((1, 1, 0))
        matrix = align_axis(direction, up)
        self.assert_vector(matrix.col[1], (up - direction * up.dot(direction)).normalized())
        self.assert_vector(align_axis((0, 0, 2)).col[1], (1, 0, 0))
        self.assert_vector(align_axis((0, 0, -2)).col[1], (1, 0, 0))
        self.assert_vector(align_axis((0, 0, 1), (0, 1e-8, 1)).col[1], (1, 0, 0))

    def test_translated_local_frame_round_trip(self):
        frame = local_frame((1, 2, 3), (1, 0, 0))
        self.assert_vector(frame @ Vector((0, 0, 2)), (3, 2, 3))
        point = Vector((-3, 4, 1))
        self.assert_vector(frame.inverted() @ (frame @ point), point)

    def test_invalid_frames_and_vertex_matrix(self):
        for bad in ((0, 0, 0), (0, 0, float("inf")), (0, 1)):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                align_axis(bad)
        with self.assertRaisesRegex(ValueError, "up_hint"):
            align_axis((0, 0, 1), (0, 0, 0))
        with self.assertRaisesRegex(ValueError, "origin"):
            local_frame((0, 0, float("nan")), (0, 0, 1))
        vertex = self.mesh.verts.new((1, 0, 0))
        with self.assertRaisesRegex(ValueError, "matrix"):
            transform_vertices([vertex], Matrix.Identity(2))
        self.assert_vector(vertex.co, (1, 0, 0))

    def test_transform_vertices_deduplicates_in_first_seen_order(self):
        a, b, other = [self.mesh.verts.new((i, 0, 0)) for i in (0, 1, 2)]
        self.assertEqual(transform_vertices([b, a, b], Matrix.Translation((0, 1, 0))), [b, a])
        transform_vertices([a], Matrix.Rotation(pi / 2, 3, "Z"))
        self.assert_vector(a.co, (-1, 0, 0))
        self.assert_vector(b.co, (1, 1, 0))
        self.assert_vector(other.co, (2, 0, 0))

    def test_mirror_copies_geometry_and_reverses_winding_on_all_axes(self):
        corners = add_box(self.mesh, (1, 2, 3), (1, 2, 3), 4, smooth=True)
        original = [v.co.copy() for v in corners]
        faces = list(self.mesh.faces)
        for i, axis in enumerate("XYZ"):
            vertices, edges, copy = mirror_geometry(self.mesh, [*corners, *faces], axis=axis, offset=5)
            self.assertEqual((len(vertices), len(edges), len(copy)), (8, 12, 6))
            self.assertEqual([v.co for v in corners], original)
            for vertex, point in zip(vertices, original, strict=True):
                expected = point.copy()
                expected[i] = 10 - point[i]
                self.assert_vector(vertex.co, expected)
            self.assertTrue(all(edge.is_contiguous and edge.is_manifold for edge in edges))
            for before, after in zip(faces, copy, strict=True):
                self.assertTrue(after.smooth)
                self.assertEqual(after.material_index, before.material_index)
                expected = before.normal.copy()
                expected[i] *= -1
                self.assert_vector(after.normal, expected)
        self.assertAlmostEqual(self.mesh.calc_volume(signed=True), 24.0, places=5)

    def test_mirror_loose_edges_and_explicit_in_place_selection(self):
        a, b, c = [self.mesh.verts.new(point) for point in ((1, 0, 0), (2, 0, 0), (1, 1, 0))]
        face = self.mesh.faces.new((a, b, c))
        with self.assertRaisesRegex(ValueError, "unselected"):
            mirror_geometry(self.mesh, [a, b], duplicate=False)
        self.assert_vector(a.co, (1, 0, 0))
        vertices, _, faces = mirror_geometry(self.mesh, [face], duplicate=False)
        self.assertEqual(faces, [face])
        self.assertEqual(set(vertices), {a, b, c})
        self.assert_vector(a.co, (-1, 0, 0))
        loose = self.mesh.verts.new((3, 0, 0))
        standalone = self.mesh.verts.new((3, 1, 0))
        edge = self.mesh.edges.new((loose, standalone))
        self.assertEqual(tuple(map(len, mirror_geometry(self.mesh, [edge]))), (2, 1, 0))
        self.assertEqual(tuple(map(len, mirror_geometry(self.mesh, [standalone]))), (1, 0, 0))
        with self.assertRaisesRegex(ValueError, "axis"):
            mirror_geometry(self.mesh, [face], axis="bad")

    def make_object(self):
        reset_scene()
        add_box(self.mesh, (0, 0, 0), (1, 2, 3), 0)
        return mesh_object("Mesh", self.mesh, [])

    def test_pivot_preserves_world_geometry_with_scaled_rotated_parent(self):
        obj = self.make_object()
        parent = bpy.data.objects.new("Parent", None)
        bpy.context.scene.collection.objects.link(parent)
        parent.rotation_euler = (0.5, -0.5, 0.2)
        parent.location = (3, -2, 1)
        parent.scale = (3, 0.75, 2)
        obj.parent = parent
        obj.matrix_parent_inverse = Matrix.Translation((0.4, -0.3, 0.9))
        obj.rotation_euler = (1, 0.6, -0.8)
        obj.scale = (0.5, 2, 1)
        obj.location = (0.3, -0.4, 1.3)
        obj.delta_location = (0.2, -0.1, 1)
        bpy.context.view_layer.update()
        original = [obj.matrix_world @ v.co for v in obj.data.vertices]
        linear = obj.matrix_world.to_3x3()
        target = (1.2, 3, -2.2)
        set_pivot(obj, target)
        self.assert_vector(obj.matrix_world.translation, target)
        for before, vertex in zip(original, obj.data.vertices, strict=True):
            self.assert_vector(obj.matrix_world @ vertex.co, before)
        for current, old in zip(obj.matrix_world.to_3x3().col, linear.col, strict=True):
            self.assert_vector(current, old)

    def test_set_pivot_keeps_shared_mesh_owners_and_rejects_hierarchy_or_singularity(self):
        obj = self.make_object()
        shared = bpy.data.objects.new("Shared", obj.data)
        bpy.context.scene.collection.objects.link(shared)
        before = [vertex.co.copy() for vertex in shared.data.vertices]
        set_pivot(obj, (1, 2, 3))
        self.assertIsNot(obj.data, shared.data)
        self.assertEqual([vertex.co for vertex in shared.data.vertices], before)
        shared.parent = obj
        with self.assertRaisesRegex(ValueError, "children"):
            set_pivot(obj, (0, 0, 0))
        shared.parent = None
        obj.scale.x = 0
        with self.assertRaisesRegex(ValueError, "invertible"):
            set_pivot(obj, (0, 0, 0))
