"""Headless scene setup and GLB export."""

import json
from math import inf
from dataclasses import dataclass
from pathlib import Path
from struct import Struct
from tempfile import TemporaryDirectory

import bpy
from mathutils import Matrix, Quaternion, Vector


OUTPUT_DIR = Path(__file__).resolve().parents[1] / "output"
GLB_HEADER = Struct("<4sIII4s")
POSITION = Struct("<3f")


@dataclass(frozen=True)
class GLBStats:
    triangles: int
    materials: int
    bytes: int
    bounds: tuple[tuple[float, ...], tuple[float, ...]] | None


def reset_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    units = bpy.context.scene.unit_settings
    units.system = "METRIC"
    units.length_unit = "METERS"
    units.scale_length = 1.0


def node_transform(node):
    if "matrix" in node:
        values = node["matrix"]
        return Matrix([values[row::4] for row in range(4)])
    x, y, z, w = node.get("rotation", (0, 0, 0, 1))
    return Matrix.LocRotScale(
        Vector(node.get("translation", (0, 0, 0))),
        Quaternion((w, x, y, z)),
        Vector(node.get("scale", (1, 1, 1))),
    )


def scene_nodes(nodes, indices, parent):
    """Yield each node with its world transform in glTF coordinates."""
    for index in indices:
        node = nodes[index]
        world = parent @ node_transform(node)
        yield node, world
        yield from scene_nodes(nodes, node.get("children", ()), world)


def read_glb_json(glb, size):
    """Read the JSON chunk, leaving the stream at the BIN chunk header."""
    magic, version, length, json_size, chunk = GLB_HEADER.unpack(glb.read(GLB_HEADER.size))
    if (magic, version, length, chunk) != (b"glTF", 2, size, b"JSON"):
        raise ValueError(f"Invalid GLB header in {glb.name}")
    return json.loads(glb.read(json_size))


def glb_stats(path):
    """Measure the geometry and world bounds in a GLB from Blender's exporter."""
    triangles = 0
    minimum = [inf, inf, inf]
    maximum = [-inf, -inf, -inf]
    size = path.stat().st_size
    with path.open("rb") as glb:
        document = read_glb_json(glb, size)
        binary_start = glb.tell() + 8  # Skip the BIN chunk header.
        scene = document["scenes"][document.get("scene", 0)]
        nodes = document.get("nodes", ())
        accessors = document.get("accessors", ())

        for node, world in scene_nodes(nodes, scene.get("nodes", ()), Matrix.Identity(4)):
            if "mesh" not in node:
                continue
            for primitive in document["meshes"][node["mesh"]]["primitives"]:
                position = accessors[primitive["attributes"]["POSITION"]]
                elements = accessors[primitive["indices"]] if "indices" in primitive else position
                mode = primitive.get("mode", 4)
                if mode == 4:  # Triangles
                    triangles += elements["count"] // 3
                elif mode in (5, 6):  # Triangle strip or fan
                    triangles += elements["count"] - 2

                view = document["bufferViews"][position["bufferView"]]
                stride = view.get("byteStride", POSITION.size)
                offset = view.get("byteOffset", 0) + position.get("byteOffset", 0)
                count = position["count"]
                glb.seek(binary_start + offset)
                vertices = glb.read((count - 1) * stride + POSITION.size)
                for i in range(count):
                    point = world @ Vector(POSITION.unpack_from(vertices, i * stride))
                    for axis, value in enumerate(point):
                        minimum[axis] = min(minimum[axis], value)
                        maximum[axis] = max(maximum[axis], value)

    bounds = None if minimum[0] == inf else (tuple(minimum), tuple(maximum))
    return GLBStats(triangles, len(document.get("materials", ())), size, bounds)


def glb_report(path):
    stats = glb_stats(path)
    bounds = "empty"
    if stats.bounds is not None:
        low, high = [
            ", ".join(f"{round(value, 3) or 0.0:.3f}" for value in corner)
            for corner in stats.bounds
        ]
        bounds = f"min ({low}), max ({high})"
    return (
        f"Triangles: {stats.triangles:,}\n"
        f"Materials: {stats.materials:,}\n"
        f"Bytes: {stats.bytes:,}\n"
        f"Bounds (metres, glTF Y-up): {bounds}"
    )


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


def export_glb(name):
    OUTPUT_DIR.mkdir(exist_ok=True)
    destination = OUTPUT_DIR / f"{name}.glb"
    with TemporaryDirectory(dir=OUTPUT_DIR) as directory:
        staging = Path(directory) / destination.name
        write_glb(staging)
        report = glb_report(staging)
        staging.replace(destination)
    print(report)
    return destination
