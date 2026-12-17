"""Exercise material reassembly on a small exported asset."""

from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from assets.barrel import build_barrel
from lib.export import reset_scene, write_glb
from lib.glb import read_glb_json
from lib.package import write_package
from preview import assemble


class PreviewTests(TestCase):
    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory()))
        self.path = root / "barrel_lod4.glb"
        reset_scene()
        build_barrel(4)
        part = write_glb(self.path)
        package = root / "barrel.materials.zip"
        write_package(package, {self.path.name: part})
        self.archive = self.enterContext(ZipFile(package))
        self.manifest = json.loads(self.archive.read("manifest.json"))

    def test_restores_shared_textures_without_modifying_exports(self):
        original = self.path.read_bytes()
        data = assemble(self.path, self.manifest, self.archive)
        doc = read_glb_json(BytesIO(data), len(data))
        slots = [doc["materials"][p["material"]] for p in doc["meshes"][0]["primitives"]]
        self.assertEqual([m["name"] for m in slots], self.manifest["models"][self.path.name]["bindings"][0])
        by_name = {m["name"]: m for m in slots}
        self.assertEqual(by_name["Oak"]["normalTexture"], by_name["Dark oak"]["normalTexture"])
        self.assertNotEqual(by_name["Oak"]["normalTexture"], by_name["Iron"]["normalTexture"])
        self.assertEqual(self.path.read_bytes(), original)
        self.assertEqual(self.manifest, json.loads(self.archive.read("manifest.json")))

    def test_rejects_stale_bindings(self):
        self.manifest["models"][self.path.name]["sha256"] = "0" * 64
        with self.assertRaisesRegex(ValueError, "stale"):
            assemble(self.path, self.manifest, self.archive)
