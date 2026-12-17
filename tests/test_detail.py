"""Geometric mask behaviour, packing and the temporary preview representation."""

from io import BytesIO
import json
from math import pi
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

import bpy
import bmesh
import numpy as np

from lib.detail import bake_detail, edge_wear
from lib.export import reset_scene, write_glb
from lib.geometry import add_box, bevel_edges
from lib.glb import read_glb_json
from lib.materials import pbr_material
from lib.package import write_package
from preview import assemble


class EdgeTests(TestCase):
    def setUp(self):
        self.mesh = bmesh.new()
        self.addCleanup(self.mesh.free)
        self.box = add_box(self.mesh, (0, 0, 0), (1, 1, 1), 2)
        self.edge = self.mesh.edges.get((self.box[4], self.box[5]))

    def test_selected_bevel_keeps_material_width_and_other_component(self):
        other = add_box(self.mesh, (4, 0, 0), (1, 1, 1), 3)
        face = other[0].link_faces[0]
        coords = [tuple(v.co) for v in face.verts]
        faces = bevel_edges(self.mesh, [self.edge], .1)
        self.assertEqual(len(faces), 1)
        self.assertEqual(faces[0].material_index, 2)
        self.assertEqual({round(v.co.z, 3) for v in faces[0].verts}, {.4, .5})
        self.assertEqual([tuple(v.co) for v in face.verts], coords)
        self.assertTrue(all(e.is_contiguous for e in self.mesh.edges))

    def test_multisegment_bevel_returns_live_faces(self):
        faces = bevel_edges(self.mesh, [self.edge], .02, segments=3)
        self.assertEqual(len(faces), 3)
        self.assertTrue(all(f.is_valid and f.calc_area() > 0 for f in faces))

    def test_invalid_bevel_does_not_mutate(self):
        foreign = bmesh.new()
        self.addCleanup(foreign.free)
        add_box(foreign, (0, 0, 0), (1, 1, 1), 0)
        for edges in ([], [self.edge]*2, [next(iter(foreign.edges))], [self.box[0]]):
            with self.assertRaises(ValueError):
                bevel_edges(self.mesh, edges, .01)
        for width, count in ((0, 1), (-1, 1), (float("nan"), 1), (.1, 0), (.1, 1.5)):
            with self.assertRaises(ValueError):
                bevel_edges(self.mesh, [self.edge], width, segments=count)
        self.assertEqual(len(self.mesh.verts), 8)

    def test_signed_angle_and_threshold(self):
        self.assertTrue(any(edge_wear(self.mesh, [self.edge], .1)))
        self.assertFalse(any(edge_wear(self.mesh, [self.edge], .1, min_angle=.75*pi)))
        # Reverse the two faces to turn the same ridge into a valley.
        for face in list(self.edge.link_faces):
            face.normal_flip()
        self.assertFalse(any(edge_wear(self.mesh, [self.edge], .1)))

    def test_wear_follows_connected_edges_only(self):
        near = add_box(self.mesh, (0, 0, 1.01), (1, 1, 1), 1)
        weights = edge_wear(self.mesh, [self.edge], 2, strength=.6, variation=0)
        self.assertAlmostEqual(weights[self.box[4].index], .6)
        self.assertAlmostEqual(weights[self.box[0].index], .3)
        self.assertFalse(any(weights[v.index] for v in near))
        short = edge_wear(self.mesh, [self.edge], .5)
        self.assertEqual(short[self.box[0].index], 0)
        self.assertEqual(short, edge_wear(self.mesh, [self.edge], .5))
        self.assertTrue(all(0 <= x <= 1 for x in short))
        self.assertNotEqual(short[4], short[5])


def plane(name, radius):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata([(x*radius, y*radius, 0) for x, y in ((-1,-1), (1,-1), (1,1), (-1,1))],
                     [], [(0, 1, 2, 3)])
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    return obj


class ExposureTests(TestCase):
    def setUp(self):
        reset_scene()
        self.floor = plane("Sample", .1)

    def test_exposed_plane_and_transformed_occluder(self):
        floor = self.floor
        self.assertEqual(bake_detail([floor], 1)[floor], [1]*4)
        roof = plane("Roof", 3)
        roof.location.z = .1
        objects = [floor, roof]
        self.assertEqual(bake_detail(objects, .05)[floor], [1]*4)
        result = bake_detail(objects, 1, samples=24)
        self.assertTrue(all(0 <= value < .3 for value in result[floor]))
        self.assertEqual(result[roof], [1]*4)
        self.assertEqual(result, bake_detail(objects, 1, samples=24))
        roof.location.x = 5
        self.assertEqual(bake_detail(objects, 1)[floor], [1]*4)

    def test_invalid_parameters(self):
        for kwargs in (dict(samples=0), dict(samples=1.5), dict(strength=1.1), dict(bias=0),
                       dict(bias=1), dict(wear={self.floor: [0]*3}), dict(wear={self.floor: [2]*4})):
            with self.assertRaises(ValueError):
                bake_detail([self.floor], 1, **kwargs)

    def test_packed_masks_and_linear_preview_tint(self):
        floor = self.floor
        floor.data.materials.append(pbr_material("Paint", "FF0000", wear_color="00FF00", opacity=.6))
        bake_detail([floor], 1, wear={floor: [1]*4})
        root = Path(self.enterContext(TemporaryDirectory()))
        path = root / "paint_lod0.glb"
        write_package(root / "paint.materials.zip", {path.name: write_glb(path)})

        def read(data, key):
            stream = BytesIO(data)
            doc = read_glb_json(stream, len(data))
            attr = doc["meshes"][0]["primitives"][0]["attributes"]
            acc = doc["accessors"][attr[key]]
            self.assertEqual((acc["componentType"], acc["type"], acc["normalized"]), (5121, "VEC4", True))
            view = doc["bufferViews"][acc["bufferView"]]
            offset = stream.tell()+8+view.get("byteOffset", 0)
            pixels = np.frombuffer(data, "u1", acc["count"]*4, offset).reshape(-1, 4)
            return doc, pixels

        geometry, masks = read(path.read_bytes(), "_DETAIL")
        self.assertNotIn("materials", geometry)
        self.assertTrue((masks == [255, 255, 0, 255]).all())
        with ZipFile(root / "paint.materials.zip") as archive:
            manifest = json.loads(archive.read("manifest.json"))
            doc, colors = read(assemble(path, manifest, archive), "COLOR_0")
        self.assertTrue((colors == [0, 255, 0, 255]).all())
        self.assertAlmostEqual(doc["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"][3], .6)
