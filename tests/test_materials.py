"""Validate PBR settings against Blender and the serialized glTF material."""

from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase

import bpy
import bmesh

from lib.export import reset_scene, write_glb
from lib.geometry import add_box, mesh_object
from lib.glb import read_glb_json
from lib.materials import pbr_material


class MaterialTests(TestCase):
    def setUp(self):
        reset_scene()

    def test_base_srgb_and_numeric_settings(self):
        material = pbr_material("Paint", "#800AFF", metallic=0.4, roughness=0.25)
        plain = pbr_material("Paint plain", "800aFF", metallic=0.4, roughness=0.25)
        inputs = material.node_tree.nodes["Principled BSDF"].inputs
        self.assertEqual(tuple(material.diffuse_color), tuple(plain.diffuse_color))
        self.assertAlmostEqual(material.diffuse_color[0], 0.2158605001, places=7)
        self.assertAlmostEqual(material.diffuse_color[1], 10 / 255 / 12.92, places=7)
        self.assertEqual(tuple(material.diffuse_color), tuple(inputs["Base Color"].default_value))
        self.assertAlmostEqual(inputs["Metallic"].default_value, 0.4, places=6)
        self.assertEqual(inputs["Roughness"].default_value, 0.25)
        self.assertTrue(material.use_backface_culling)

    def test_emission_defaults_and_transparency_settings(self):
        material = pbr_material("Glow", "#199966", emission_strength=2, opacity=0.25, double_sided=True)
        inputs = material.node_tree.nodes["Principled BSDF"].inputs
        self.assertEqual(tuple(inputs["Emission Color"].default_value)[:3], tuple(material.diffuse_color)[:3])
        self.assertEqual(inputs["Emission Strength"].default_value, 2)
        self.assertEqual(inputs["Alpha"].default_value, 0.25)
        self.assertEqual(material.diffuse_color[3], 0.25)
        self.assertEqual(material.surface_render_method, "BLENDED")
        self.assertFalse(material.use_backface_culling)

    def test_invalid_inputs_do_not_create_materials(self):
        for invalid in (
            {"color": "abc"}, {"color": "12 3456"}, {"color": "#12xyef"}, {"color": "##123456"},
            {"metallic": -0.01}, {"roughness": 1.01}, {"opacity": float("inf")},
            {"opacity": -1}, {"emission_strength": -1}, {"emission_strength": float("nan")},
            {"metallic": float("nan")}, {"roughness": float("inf")}, {"emission_color": "11223344"},
        ):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                pbr_material("Invalid material", **{"color": "123456", **invalid})
            self.assertNotIn("Invalid material", bpy.data.materials)

    def test_glb_serializes_material_defaults_alpha_sidedness_and_emission(self):
        with TemporaryDirectory() as directory:
            path = Path(directory) / "materials.glb"
            mesh = bmesh.new()
            try:
                add_box(mesh, (0, 0, 0), (1, 1, 1), 0)
                add_box(mesh, (2, 0, 0), (1, 1, 1), 1)
                add_box(mesh, (4, 0, 0), (1, 1, 1), 2)
                mesh_object("Swatches", mesh, [
                    pbr_material("Opaque", "80AA00", metallic=0.25, roughness=0.6),
                    pbr_material("Glass", "FFFFFF", opacity=0.35, double_sided=True),
                    pbr_material("Light", "F00000", emission_color="#80FF00", emission_strength=3),
                ])
                write_glb(path)
                with path.open("rb") as stream:
                    document = read_glb_json(stream, path.stat().st_size)
            finally:
                mesh.free()
        materials = {material["name"]: material for material in document["materials"]}
        opaque, glass, light = (materials[name] for name in ("Opaque", "Glass", "Light"))
        self.assertEqual(opaque.get("alphaMode", "OPAQUE"), "OPAQUE")
        self.assertFalse(opaque.get("doubleSided", False))
        self.assertAlmostEqual(opaque["pbrMetallicRoughness"]["baseColorFactor"][0], 0.2158605, places=7)
        self.assertAlmostEqual(opaque["pbrMetallicRoughness"]["roughnessFactor"], 0.6, places=6)
        self.assertEqual(opaque["pbrMetallicRoughness"]["metallicFactor"], 0.25)
        self.assertEqual(glass["alphaMode"], "BLEND")
        self.assertTrue(glass["doubleSided"])
        self.assertAlmostEqual(glass["pbrMetallicRoughness"]["baseColorFactor"][3], 0.35, places=6)
        self.assertEqual(light["extensions"]["KHR_materials_emissive_strength"]["emissiveStrength"], 3)
        self.assertAlmostEqual(light["emissiveFactor"][0], 0.2158605, places=7)
        self.assertEqual(light["emissiveFactor"][1:], [1, 0])
