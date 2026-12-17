"""Render a comparison sheet from a built static model and its material ZIP."""

import argparse
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import re
from struct import pack
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import bpy
from mathutils import Vector
import numpy as np
from PIL import Image, ImageDraw, ImageFont

from lib.export import OUTPUT_DIR, reset_scene
from lib.glb import GLB_HEADER, glb_stats, read_glb_json


VIEWS = {"Three-quarter": (4, -6, 3), "Front": (0, -1, 0),
         "Side": (1, 0, 0), "Back": (0, 1, 0)}


def assemble(path, manifest, archive):
    """Build a temporary glTF for Blender using the same bindings as index.html."""
    model = manifest["models"].get(path.name)
    if not model or model["sha256"] != sha256(path.read_bytes()).hexdigest():
        raise ValueError(f"Missing or stale material bindings for {path.name}. Rebuild the asset.")
    with path.open("rb") as stream:
        doc = read_glb_json(stream, path.stat().st_size)
        stream.read(8)
        binary = bytearray(stream.read())
    if any(key in doc for key in ("materials", "textures", "images")) or "uri" in doc["buffers"][0]:
        raise ValueError(f"Expected geometry-only export for {path.name}")
    extensions = set(doc.get("extensionsUsed", []))
    textures = {}
    indices = {}
    doc["materials"] = []

    def texture(tile, role):
        filename = tile["maps"][role]["file"]
        if filename not in textures:
            image = archive.read(filename)
            view = {"buffer": 0, "byteOffset": len(binary), "byteLength": len(image)}
            binary.extend(image)
            binary.extend(bytes(-len(binary) % 4))
            doc["bufferViews"].append(view)
            doc.setdefault("images", []).append({"bufferView": len(doc["bufferViews"])-1, "mimeType": "image/png"})
            doc.setdefault("textures", []).append({"source": len(doc["images"])-1})
            textures[filename] = len(doc["textures"])-1
        extensions.add("KHR_texture_transform")
        transform = {"scale": tile["scale"], "offset": tile["offset"]}
        return {"index": textures[filename], "texCoord": tile["texCoord"],
                "extensions": {"KHR_texture_transform": transform}}

    def material(name, attributes):
        # Only the temporary preview interprets the two masks as vertex colour.
        index = attributes.pop("_DETAIL", None)
        spec = manifest["materials"][name]
        worn = spec.get("wearColor")
        key = (name, index is not None)
        if index is not None:
            attributes["COLOR_0"] = index
            accessor = doc["accessors"][index]
            view = doc["bufferViews"][accessor["bufferView"]]
            offset = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
            rgba = np.frombuffer(binary, "u1", accessor["count"]*4, offset).reshape(-1, 4)
            light = rgba[:, :1].astype(float)
            if worn is not None:
                base = np.asarray(spec.get("pbrMetallicRoughness", {}).get("baseColorFactor", [1]*4)[:3])
                light = light * (base + (worn-base)*(rgba[:, 1:2]/255))
            rgba[:, :3] = np.rint(light)
            del rgba
        if key in indices:
            return indices[key]
        mat = deepcopy(spec)
        if mat.pop("wearColor", None) is not None and index is not None:
            mat.setdefault("pbrMetallicRoughness", {}).setdefault("baseColorFactor", [1]*4)[:3] = [1]*3
        extensions.update(mat.get("extensions", {}))
        if "surface" in mat:
            tile = manifest["surfaces"][mat.pop("surface")]
            maps = tile["maps"]
            pbr = mat.setdefault("pbrMetallicRoughness", {})
            if "base_color" in maps:
                pbr["baseColorTexture"] = texture(tile, "base_color")
            if "normal" in maps:
                mat["normalTexture"] = dict(texture(tile, "normal"), scale=tile["normalStrength"])
            channels = maps.get("ormh", {}).get("channels", "")
            if "R" in channels:
                mat["occlusionTexture"] = texture(tile, "ormh")
            if "G" in channels or "B" in channels:
                pbr["metallicRoughnessTexture"] = texture(tile, "ormh")
            if "emission" in maps:
                mat["emissiveTexture"] = texture(tile, "emission")
        indices[key] = len(doc["materials"])
        doc["materials"].append(mat)
        return indices[key]

    for mesh, slots in zip(doc["meshes"], model["bindings"], strict=True):
        for primitive, name in zip(mesh["primitives"], slots, strict=True):
            primitive["material"] = material(name, primitive["attributes"])
    if extensions:
        doc["extensionsUsed"] = sorted(extensions)
    doc["buffers"][0]["byteLength"] = len(binary)
    data = json.dumps(doc, separators=(",", ":")).encode()
    data += b" " * (-len(data) % 4)
    header = GLB_HEADER.pack(b"glTF", 2, 28 + len(data) + len(binary), len(data), b"JSON")
    return header + data + pack("<I4s", len(binary), b"BIN\0") + binary


def frames(scene):
    """Fit each angle once to projected vertices of the finest selected LOD."""
    points = []
    for obj in scene.objects:
        if obj.type == "MESH":
            xyz = np.empty(len(obj.data.vertices)*3, dtype=np.float32)
            obj.data.vertices.foreach_get("co", xyz)
            matrix = np.asarray(obj.matrix_world)
            points.append(xyz.reshape(-1, 3) @ matrix[:3, :3].T + matrix[:3, 3])
    vertices = np.vstack(points)
    distance = np.linalg.norm(np.ptp(vertices, axis=0))*2
    for direction in VIEWS.values():
        rotation = Vector(direction).to_track_quat("Z", "Y")
        local = vertices @ np.asarray(rotation.to_matrix())
        center = Vector((local.min(axis=0) + local.max(axis=0))/2)
        center.z += distance
        yield rotation, rotation @ center, np.ptp(local[:, :2], axis=0).max()*1.13, distance


def studio(scene, size, samples):
    scene.render.engine = "CYCLES"
    scene.cycles.samples = samples
    scene.cycles.use_denoising = True
    scene.render.resolution_x = scene.render.resolution_y = size
    scene.render.resolution_percentage = 100
    scene.render.film_transparent = True
    scene.world = bpy.data.worlds.new("Studio")
    scene.world.color = (.28, .31, .38)
    for direction, power, colour in (
        ((-4, -5, 7), 3.5, (1, .91, .8)),
        ((5, -3, 2), 1.6, (.75, .86, 1)),
        ((1, 4, 4), 3, (.86, .94, 1)),
    ):
        sun = bpy.data.lights.new("Sun", "SUN")
        sun.energy, sun.color, sun.angle = power, colour, .35
        light = bpy.data.objects.new("Light", sun)
        scene.collection.objects.link(light)
        light.rotation_euler = Vector(direction).to_track_quat("Z", "Y").to_euler()
    camera = bpy.data.objects.new("Camera", bpy.data.cameras.new("Ortho"))
    scene.collection.objects.link(camera)
    scene.camera = camera
    camera.data.type = "ORTHO"
    return camera


def preview(asset, levels=None, size=384, samples=4):
    if not re.fullmatch(r"[\w-]+", asset):
        raise ValueError("Pass an asset stem such as barrel")
    with ZipFile(OUTPUT_DIR / f"{asset}.materials.zip") as archive, TemporaryDirectory() as temp:
        manifest = json.loads(archive.read("manifest.json"))
        if manifest["version"] != 1:
            raise ValueError("Unsupported material package version")
        if levels is None:
            levels = [i for i in range(5) if f"{asset}_lod{i}.glb" in manifest["models"]]
        if not levels:
            raise ValueError("No matching LODs in package")
        levels = sorted(set(levels))
        margin = 10
        step = size + margin
        sheet = Image.new("RGB", (step*len(VIEWS)+margin, 42+len(levels)*(step+28)), "#151c23")
        font = ImageFont.load_default(size=15)
        draw = ImageDraw.Draw(sheet)
        for col, title in enumerate(VIEWS):
            draw.text((margin+col*step, 12), title, fill="#dae6ee", font=font)
        for row, level in enumerate(levels):
            path = OUTPUT_DIR / f"{asset}_lod{level}.glb"
            combined = Path(temp) / "model.glb"
            combined.write_bytes(assemble(path, manifest, archive))
            reset_scene()
            if bpy.ops.import_scene.gltf(filepath=str(combined)) != {"FINISHED"}:
                raise RuntimeError(f"Could not import {path.name}")
            scene = bpy.context.scene
            if row == 0:
                cameras = list(frames(scene))
            camera = studio(scene, size, samples)
            top = 42 + row*(step+28)
            label = f"{asset}   /   LOD{level}   /   {glb_stats(path).triangles:,} triangles"
            draw.text((margin, top), label, font=font, fill="#8ed8ce")
            for col, (rotation, position, scale, distance) in enumerate(cameras):
                camera.rotation_euler = rotation.to_euler()
                camera.location = position
                camera.data.ortho_scale = scale
                camera.data.clip_start, camera.data.clip_end = distance*.01, distance*2
                scene.render.filepath = str(Path(temp) / "view.png")
                bpy.ops.render.render(write_still=True)
                with Image.open(scene.render.filepath) as render:
                    tile = Image.new("RGB", render.size, "#2b343f")
                    tile.paste(render, mask=render.getchannel("A"))
                    sheet.paste(tile, (margin+col*step, top+26))
    output = OUTPUT_DIR / f"{asset}.preview.png"
    sheet.save(output)
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("asset", help="Asset stem, e.g. barrel")
    parser.add_argument("--levels", nargs="+", type=int, choices=range(5))
    parser.add_argument("--size", type=int, default=384, help="Pixels per square view")
    parser.add_argument("--samples", type=int, default=4, help="Cycles samples per pixel")
    args = parser.parse_args()
    if not 96 <= args.size <= 2048 or args.samples < 1:
        parser.error("Use --size 96 to 2048 and a positive --samples count.")
    print(preview(**vars(args)))
