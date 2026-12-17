"""Exercise the LOD build through real headless GLB exports."""

from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
from runpy import run_path
from struct import pack_into, unpack_from
from tempfile import TemporaryDirectory
from unittest import TestCase, mock

from lib import lod
from lib.glb import glb_stats, layout_signature, read_glb_json


ASSET = """
import os
import bpy
from lib.materials import pbr_material

def build(level):
    center = 0.55 if os.environ.get('PYTHONHASHSEED') == '179' else 0.45
    vertices = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)]
    faces = [(0, 1, 2, 3)]
    if level == 0:
        vertices.append((CENTER, 0.5, 0))
        faces = [(i, (i + 1) % 4, 4) for i in range(4)]
    mesh = bpy.data.meshes.new('Test prop')
    mesh.from_pydata(vertices, [], faces)
    mesh.materials.append(pbr_material("Stone", "775533"))
    obj = bpy.data.objects.new('Test prop', mesh)
    bpy.context.scene.collection.objects.link(obj)
    ROOT_EDIT
    RIG_EDIT
"""

RIG = """armature = bpy.data.objects.new('Rig', bpy.data.armatures.new('Rig'))
    bpy.context.scene.collection.objects.link(armature)
    bpy.context.view_layer.objects.active = armature
    armature.select_set(True)
    bpy.ops.object.mode_set(mode='EDIT')
    bone = armature.data.edit_bones.new('Root')
    bone.tail = (TURN, 0, 1)
    bpy.ops.object.mode_set(mode='OBJECT')
    obj.parent = armature
    modifier = obj.modifiers.new('Skin', 'ARMATURE')
    modifier.object = armature
    group = obj.vertex_groups.new(name='Root')
    group.add(list(range(len(vertices))), 1, 'REPLACE')"""


class LODTests(TestCase):
    def setUp(self):
        temporary = self.enterContext(TemporaryDirectory())
        self.script = Path(temporary) / "test_prop.py"
        self.output = Path(temporary) / "output"
        self.enterContext(mock.patch.object(lod, "OUTPUT_DIR", self.output))
        self.console = self.enterContext(redirect_stdout(StringIO()))

    def build(self, *, center="0.5", root_edit="pass", rig_edit="pass", verify_repeat=False):
        self.script.write_text(ASSET.replace("CENTER", center).replace("ROOT_EDIT", root_edit)
                               .replace("RIG_EDIT", rig_edit))
        return lod.export_lods(self.script, run_path(str(self.script))["build"], levels=(0, 4),
                               verify_repeat=verify_repeat)

    def test_keeps_only_selected_levels_and_reports_exported_counts(self):
        self.output.mkdir()
        (self.output / "test_prop_lod2.glb").write_bytes(b"previous build")
        first, last = self.build()
        self.assertEqual(set(self.output.iterdir()), {first, last, self.output / "test_prop.materials.zip"})
        self.assertEqual((glb_stats(first).triangles, glb_stats(last).triangles), (4, 2))
        self.assertEqual(glb_stats(first).bounds, glb_stats(last).bounds)
        self.assertEqual(self.console.getvalue().count("skipped"), 3)

    def test_rejects_over_budget_before_publishing(self):
        self.output.mkdir()
        previous = self.output / "test_prop_lod0.glb"
        previous.write_bytes(b"previous build")
        with mock.patch.object(lod, "TRIANGLE_BUDGETS", (3, *lod.TRIANGLE_BUDGETS[1:])):
            with self.assertRaisesRegex(ValueError, "4 triangles"):
                self.build()
        self.assertEqual(previous.read_bytes(), b"previous build")
        self.assertEqual(list(self.output.iterdir()), [previous])

    def test_detects_geometry_dependent_on_hash_seed(self):
        with self.assertRaisesRegex(ValueError, "fresh Python process"):
            self.build(center="center", verify_repeat=True)
        self.assertEqual(list(self.output.iterdir()), [])

    def test_rejects_material_drift_between_lods(self):
        with self.assertRaisesRegex(ValueError, "differs between levels"):
            self.build(root_edit='mesh.materials[0].node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = level / 4')
        self.assertEqual(list(self.output.iterdir()), [])

    def test_rejects_package_drift_without_replacing_previous_build(self):
        self.output.mkdir()
        previous = self.output / "test_prop.materials.zip"
        previous.write_bytes(b"good")
        with self.assertRaisesRegex(ValueError, r"materials.zip: Output changed"):
            self.build(verify_repeat=True, root_edit='mesh.materials[0].node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = center')
        self.assertEqual(previous.read_bytes(), b"good")
        self.assertEqual(list(self.output.iterdir()), [previous])

    def test_rejects_pivot_drift(self):
        with self.assertRaisesRegex(ValueError, "root transform"):
            self.build(root_edit="obj.location.x = 1 if level else 0")

    def test_checks_rig_in_exported_glbs(self):
        base, lower = self.build(rig_edit=RIG.replace("TURN", "0"))
        signature = layout_signature(base)
        self.assertTrue(signature[1])
        self.assertEqual(signature, layout_signature(lower))
        with self.assertRaisesRegex(ValueError, "skeleton differs"):
            self.build(rig_edit=RIG.replace("TURN", "level / 4"))

    def test_layout_signature_detects_inverse_bind_changes_independently(self):
        base, lower = self.build(rig_edit=RIG.replace("TURN", "0"))
        raw = bytearray(lower.read_bytes())
        with lower.open("rb") as glb:
            doc = read_glb_json(glb, len(raw))
            binary_start = glb.tell() + 8
        accessor = doc["accessors"][doc["skins"][0]["inverseBindMatrices"]]
        view = doc["bufferViews"][accessor["bufferView"]]
        offset = binary_start + view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
        pack_into("<f", raw, offset, unpack_from("<f", raw, offset)[0] + 0.125)
        lower.write_bytes(raw)
        self.assertNotEqual(layout_signature(base), layout_signature(lower))
