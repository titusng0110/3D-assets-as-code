"""Headless Blender scene setup and GLB serialization."""

from pathlib import Path

import bpy


OUTPUT_DIR = Path(__file__).resolve().parents[1] / "output"


def reset_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    units = bpy.context.scene.unit_settings
    units.system = "METRIC"
    units.length_unit = "METERS"
    units.scale_length = 1.0


def write_glb(path):
    result = bpy.ops.export_scene.gltf(
        filepath=str(path),
        export_format="GLB",
        use_active_scene=True,
        export_animations=False,
        export_yup=True,
    )
    if result != {"FINISHED"}:
        raise RuntimeError(f"GLB export failed for {path.name}")
