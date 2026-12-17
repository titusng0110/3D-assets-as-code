"""Headless Blender scene setup and GLB serialization."""

from pathlib import Path

import bpy

from lib.package import separate


OUTPUT_DIR = Path(__file__).resolve().parents[1] / "output"


def reset_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    units = bpy.context.scene.unit_settings
    units.system = "METRIC"
    units.length_unit = "METERS"
    units.scale_length = 1.0


def write_glb(path):
    for obj in bpy.context.scene.objects:
        if obj.type != "MESH" or not obj.data.materials:
            continue
        mesh = obj.data
        # Repeatable box projection in local metres, independent of LOD tessellation.
        uv = mesh.uv_layers[0] if mesh.uv_layers else mesh.uv_layers.new(name="UVMap")
        for face in mesh.polygons:
            if any(uv.data[i].uv.length_squared for i in face.loop_indices):
                continue  # Preserve authored islands, including the flow of individual locks.
            axis = max(range(3), key=lambda i: abs(face.normal[i]))
            u, v = ((1, 2), (0, 2), (0, 1))[axis]
            sign = (-1 if axis == 1 else 1) * (1 if face.normal[axis] >= 0 else -1)
            for i in face.loop_indices:
                co = mesh.vertices[mesh.loops[i].vertex_index].co
                uv.data[i].uv = (sign * co[u], co[v])
    result = bpy.ops.export_scene.gltf(
        filepath=str(path),
        export_format="GLB",
        use_active_scene=True,
        export_animations=False,
        export_yup=True,
        export_vertex_color='NONE',
        export_attributes=True,
    )
    if result != {"FINISHED"}:
        raise RuntimeError(f"GLB export failed for {path.name}")
    return separate(path)
