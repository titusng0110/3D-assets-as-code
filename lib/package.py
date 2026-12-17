"""Split Blender's material bindings out of GLBs into a shared static asset package."""

from hashlib import sha256
import json
from struct import pack
from zipfile import ZipFile, ZipInfo

import bpy
import numpy as np

from lib.baking import bake
from lib.glb import GLB_HEADER, read_glb_json
from surfaces import FINISHES


def _prepare_geometry(doc, binary):
    """Accumulate UV derivatives in index order. Blender's parallel tangent reduction
    can round the same vertex differently between builds on large meshes.
    """
    def offset(index):
        accessor = doc["accessors"][index]
        view = doc["bufferViews"][accessor["bufferView"]]
        return view.get("byteOffset", 0) + accessor.get("byteOffset", 0)

    def array(index, width):
        accessor = doc["accessors"][index]
        dtype = {5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[accessor["componentType"]]
        return np.frombuffer(binary, dtype, accessor["count"] * width, offset(index)).reshape(-1, width)

    data = bytearray(binary)
    for mesh in doc.get("meshes", []):
        for prim in mesh["primitives"]:
            attr = prim["attributes"]
            if "_DETAIL" in attr:
                # One aligned vertex word. R = accessibility, G = wear, BA = 0, 255.
                index = attr["_DETAIL"]
                accessor = doc["accessors"][index]
                packed = array(index, 1).astype("<u4")
                start = offset(index)
                data[start:start+packed.nbytes] = (packed | 0xff000000).tobytes()
                accessor.update(componentType=5121, normalized=True, type="VEC4")
            tri = array(prim["indices"], 1).reshape(-1, 3)
            # Bevel can emit replacement faces in pointer order. Stabilise the
            # triangle list before accumulating tangents, preserving winding.
            start = offset(prim["indices"])
            tri = tri[np.lexsort(tri.T[::-1])]
            data[start:start+tri.nbytes] = tri.tobytes()
            if "TEXCOORD_0" not in attr:
                continue
            pos = array(attr["POSITION"], 3).astype(float)
            uv = array(attr["TEXCOORD_0"], 2).astype(float)
            normal = array(attr["NORMAL"], 3).astype(float)
            a, b, c = tri.T
            e1, e2 = pos[b] - pos[a], pos[c] - pos[a]
            u1, v1 = (uv[b] - uv[a]).T
            u2, v2 = (uv[c] - uv[a]).T
            sign = np.sign(u1*v2 - u2*v1)[:, None]
            tangent, bitangent = np.zeros_like(pos), np.zeros_like(pos)
            for indices in tri.T:
                np.add.at(tangent, indices, sign * (e1*v2[:, None] - e2*v1[:, None]))
                np.add.at(bitangent, indices, sign * (e2*u1[:, None] - e1*u2[:, None]))
            tangent -= normal * np.sum(normal*tangent, axis=1, keepdims=True)
            flat = np.linalg.norm(tangent, axis=1) < 1e-10
            axis = np.eye(3)[np.argmin(abs(normal[flat]), axis=1)]
            tangent[flat] = np.cross(normal[flat], axis)
            tangent /= np.linalg.norm(tangent, axis=1, keepdims=True)
            handed = np.sum(np.cross(normal, tangent)*bitangent, axis=1)
            values = np.column_stack((tangent, np.where(handed < 0, -1, 1))).astype("<f4")
            if not np.isfinite(values).all():
                raise ValueError("Invalid tangent frame")
            attr["TANGENT"] = len(doc["accessors"])
            doc["accessors"].append({"bufferView": len(doc["bufferViews"]), "componentType": 5126,
                                     "count": len(pos), "type": "VEC4"})
            doc["bufferViews"].append({"buffer": 0, "byteOffset": len(data),
                                       "byteLength": values.nbytes, "target": 34962})
            data.extend(values.tobytes())
    doc["buffers"][0]["byteLength"] = len(data)
    return pack("<I4s", len(data), b"BIN\0") + data


def separate(path):
    """Keep primitive order intact. Return the detached appearance."""
    with path.open("rb") as stream:
        doc = read_glb_json(stream, path.stat().st_size)
        binary = _prepare_geometry(doc, stream.read()[8:])
    if any(doc.get(k) for k in ("textures", "images", "samplers")):
        raise ValueError("Author maps in the material package only")
    materials = doc.pop("materials", [])
    for mat in materials:
        source = bpy.data.materials[mat["name"]]
        if "wearColor" in source:
            mat["wearColor"] = list(source["wearColor"])
        surface = source.get("surface")
        if surface:
            mat["surface"] = surface
    bindings = []
    for mesh in doc.get("meshes", []):
        slots = []
        for prim in mesh["primitives"]:
            index = prim.pop("material", None)
            if index is None:
                raise ValueError("Missing material binding")
            if "surface" in materials[index] and not {"TEXCOORD_0", "TANGENT"} <= prim["attributes"].keys():
                raise ValueError("Textured primitive needs UV0 and tangents")
            slots.append(materials[index]["name"])
        bindings.append(slots)
    for key in ("extensionsUsed", "extensionsRequired"):
        keep = [e for e in doc.pop(key, []) if not e.startswith("KHR_materials_")]
        if keep:
            doc[key] = keep
    data = json.dumps(doc, separators=(",", ":")).encode()
    data += b" " * (-len(data) % 4)
    header = GLB_HEADER.pack(b"glTF", 2, 20 + len(data) + len(binary), len(data), b"JSON")
    path.write_bytes(header + data + binary)
    return materials, {"sha256": sha256(header + data + binary).hexdigest(), "bindings": bindings}


def write_package(path, parts):
    """Join per-LOD bindings by stable material name and bake each used finish once."""
    materials = {}
    models = {}
    for filename, (palette, model) in parts.items():
        models[filename] = model
        for material in palette:
            name = material["name"]
            if materials.setdefault(name, material) != material:
                raise ValueError(f"Material {name} differs between levels")
    if not materials:
        raise ValueError("A static asset needs a material package")
    surfaces = {}
    with ZipFile(path, "w") as archive:
        for key in sorted({m["surface"] for m in materials.values() if "surface" in m}):
            info, images = bake(key, FINISHES[key])
            surfaces[key] = info
            for kind, pixels in images.items():
                archive.writestr(ZipInfo(info["maps"][kind]["file"]), pixels)
        manifest = {"version": 1, "models": models, "materials": materials, "surfaces": surfaces}
        archive.writestr(ZipInfo("manifest.json"), json.dumps(manifest, sort_keys=True, indent=2, allow_nan=False))
