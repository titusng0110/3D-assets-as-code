"""Read geometry statistics, scene transforms and skin signatures from Blender GLBs."""

from dataclasses import dataclass
import json
from math import inf
from pathlib import Path
from struct import Struct, unpack
from typing import BinaryIO

import bpy  # Load mathutils in standalone Python.
from mathutils import Matrix, Quaternion, Vector


GLB_HEADER = Struct("<4sIII4s")
POSITION = Struct("<3f")


@dataclass(frozen=True)
class GLBStats:
    triangles: int
    materials: int
    bytes: int
    bounds: tuple[tuple[float, ...], tuple[float, ...]] | None


def _node_transform(node):
    if "matrix" in node:
        values = node["matrix"]
        return Matrix([values[row::4] for row in range(4)])
    x, y, z, w = node.get("rotation", (0, 0, 0, 1))
    return Matrix.LocRotScale(
        Vector(node.get("translation", (0, 0, 0))),
        Quaternion((w, x, y, z)),
        Vector(node.get("scale", (1, 1, 1))),
    )


def _scene_nodes(nodes, indices, parent):
    """Yield each node with its world transform in glTF coordinates."""
    for index in indices:
        node = nodes[index]
        world = parent @ _node_transform(node)
        yield node, world
        yield from _scene_nodes(nodes, node.get("children", ()), world)


def read_glb_json(glb: BinaryIO, size: int) -> dict:
    """Read the JSON chunk, leaving the stream at the BIN chunk header."""
    header = glb.read(GLB_HEADER.size)
    if len(header) != GLB_HEADER.size:
        raise ValueError("Truncated GLB header")
    magic, version, length, json_size, chunk = GLB_HEADER.unpack(header)
    if (magic, version, length, chunk) != (b"glTF", 2, size, b"JSON") or json_size > size - GLB_HEADER.size:
        raise ValueError("Invalid GLB header or JSON chunk length")
    return json.loads(glb.read(json_size))


def glb_stats(path: Path) -> GLBStats:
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

        for node, world in _scene_nodes(nodes, scene.get("nodes", ()), Matrix.Identity(4)):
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


def layout_signature(path: Path) -> tuple:
    """Compare exported roots, ordered joint hierarchies and inverse bind matrices."""
    with path.open("rb") as stream:
        document = read_glb_json(stream, path.stat().st_size)
        binary_start = stream.tell() + 8
        nodes = document.get("nodes", ())
        parents = {child: i for i, node in enumerate(nodes) for child in node.get("children", ())}

        def node_path(index):
            parent = parents.get(index)
            return (*node_path(parent), nodes[index].get("name", "")) if parent is not None else (nodes[index].get("name", ""),)

        def transform(index):
            return tuple(round(value, 6) for row in _node_transform(nodes[index]) for value in row)

        scene = document["scenes"][document.get("scene", 0)]
        roots = tuple(sorted((node_path(i), transform(i)) for i in scene.get("nodes", ())))
        skins = set()
        for skin in document.get("skins", ()):
            joints = tuple((node_path(i), transform(i)) for i in skin["joints"])
            root = node_path(skin["skeleton"]) if "skeleton" in skin else None
            inverse_binds = ()
            if "inverseBindMatrices" in skin:
                accessor = document["accessors"][skin["inverseBindMatrices"]]
                view = document["bufferViews"][accessor["bufferView"]]
                stream.seek(binary_start + view.get("byteOffset", 0) + accessor.get("byteOffset", 0))
                count = accessor["count"] * 16
                inverse_binds = tuple(round(value, 6) for value in unpack(f"<{count}f", stream.read(count * 4)))
            skins.add((root, joints, inverse_binds))
    return roots, frozenset(skins)
