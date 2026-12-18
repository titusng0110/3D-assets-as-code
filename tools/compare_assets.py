"""Compare freshly generated Rust exports to the original Blender 5.3.1 recipes.

Run from the checkout with uv run python tools/compare_assets.py [asset ...].
Both builds use temporary output directories. Only this oracle needs Python.
"""

import argparse
from contextlib import redirect_stdout
from hashlib import sha256
import io
import json
import math
from pathlib import Path
from runpy import run_path
import subprocess
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import bpy
from mathutils import Matrix
from mathutils.kdtree import KDTree
import numpy as np

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from lib import lod
from lib.glb import _scene_nodes, read_glb_json


def groups(path, binding):
    """Read both exporters' indexed primitives in world space, keyed by object and material."""
    raw = path.read_bytes()
    if sha256(raw).hexdigest() != binding["sha256"]:
        raise ValueError(f"Stale bindings for {path.name}")
    stream = io.BytesIO(raw)
    doc = read_glb_json(stream, len(raw))
    base = stream.tell() + 8

    def read(index):
        a = doc["accessors"][index]
        v = doc["bufferViews"][a["bufferView"]]
        offset = base + v.get("byteOffset", 0) + a.get("byteOffset", 0)
        size = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[a["type"]]
        dtype = np.dtype({5121: "u1", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]])
        stride = v.get("byteStride", size * dtype.itemsize)
        return np.ndarray((a["count"], size), dtype, raw, offset, (stride, dtype.itemsize))

    result = {}
    roots = doc["scenes"][doc.get("scene", 0)]["nodes"]
    for node, world in _scene_nodes(doc["nodes"], roots, Matrix.Identity(4)):
        if "mesh" not in node:
            continue
        mesh = node["mesh"]
        matrix = np.asarray(world)
        sections = doc["meshes"][mesh]["primitives"]
        for part, material in zip(sections, binding["bindings"][mesh], strict=True):
            key = (node["name"], material)
            if key in result:
                raise ValueError(f"Ambiguous repeated primitive {key}")
            attr = part["attributes"]
            points = read(attr["POSITION"]) @ matrix[:3, :3].T + matrix[:3, 3]
            normals = read(attr["NORMAL"]) @ np.linalg.inv(matrix[:3, :3])
            normals /= np.linalg.norm(normals, axis=1, keepdims=True)
            uv = read(attr["TEXCOORD_0"])
            indices = read(part["indices"]).ravel()
            data = np.column_stack((points, normals, uv))[np.unique(indices)]
            if len(indices) % 3 or not np.isfinite(data).all():
                raise ValueError(f"Malformed triangles or attributes in {key}")
            result[key] = (len(indices) // 3, data)
    return result


def directed_errors(source, target):
    # Tangents and UV seams split the same point differently in each exporter.
    # Match within a primitive and resolve coincident points as complete corners.
    tree = KDTree(len(target))
    for i, row in enumerate(target):
        tree.insert(row[:3], i)
    tree.balance()
    nearest = []
    for row in source:
        _, index, distance = tree.find(row[:3])
        candidates = tree.find_range(row[:3], distance + 1e-6)
        if len(candidates) > 1:
            index = min((item[1] for item in candidates),
                        key=lambda i: np.linalg.norm(row[3:] - target[i, 3:]))
        nearest.append(index)
    delta = source - target[nearest]
    lengths = lambda a: np.linalg.norm(a, axis=1).max()
    return (lengths(delta[:, :3]), lengths(delta[:, 6:]),
            math.degrees(2 * math.asin(min(1, lengths(delta[:, 3:6]) / 2))))


def compare(stem, reference, rust, verbose):
    def models(folder):
        with ZipFile(folder / f"{stem}.materials.zip") as archive:
            return json.loads(archive.read("manifest.json"))["models"]

    left, right = models(reference), models(rust)
    if left.keys() != right.keys():
        raise ValueError(f"{stem}: different levels {left.keys() ^ right.keys()}")
    all_errors = []
    count_errors = 0
    for name in sorted(left):
        a = groups(reference / name, left[name])
        b = groups(rust / name, right[name])
        if a.keys() != b.keys():
            raise ValueError(f"{name}: different object/material bindings {a.keys() ^ b.keys()}")
        errors = []
        for key in sorted(a):
            (na, x), (nb, y) = a[key], b[key]
            if na != nb:
                count_errors += 1
                print(f"  {name} {key}: {na} Blender triangles vs {nb} Rust")
            pos, uv, angle = np.maximum(directed_errors(x, y), directed_errors(y, x))
            bounds = max(abs(op(x[:, :3], axis=0) - op(y[:, :3], axis=0)).max()
                         for op in (np.min, np.max))
            errors.append((bounds, pos, uv, angle))
            if verbose:
                print(f"  {name} {key} {nb} triangles  {bounds:.6g} {pos:.6g} {uv:.6g} {angle:.6g}")
        all_errors.extend(errors)
        print(f"{name:30} {sum(t for t, _ in b.values()):8d} " +
              " ".join(f"{v:11.5g}" for v in np.max(errors, axis=0)))
    return count_errors, np.max(all_errors, axis=0)


def check_coverage(output, references):
    """Derive the required references from a fresh Rust build, never an old output folder."""
    suffix = ".materials.zip"
    generated = {path.name.removesuffix(suffix) for path in output.glob(f"*{suffix}")}
    if not generated:
        raise ValueError("Rust produced no asset packages")
    if missing := generated - references:
        raise ValueError(f"Missing Python reference recipes: {', '.join(sorted(missing))}")
    if missing := references - generated:
        raise ValueError(f"Missing Rust exports: {', '.join(sorted(missing))}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("assets", nargs="*", help="Asset stems. Defaults to all registered Rust recipes.")
    parser.add_argument("--verbose", action="store_true", help="Report every material on each object.")
    parser.add_argument("--strict", action="store_true", help="Also require UV and normal parity.")
    args = parser.parse_args()
    recipes = {p.stem: p for p in sorted((ROOT / "assets").glob("*.py"))}
    names = args.assets or list(recipes)
    if missing := set(args.assets) - recipes.keys():
        parser.error(f"Missing Python reference recipes: {', '.join(sorted(missing))}")
    if bpy.app.build_hash != b"6dba84d904e6":
        parser.error(f"Expected Blender 5.3.1 build 6dba84d904e6, got {bpy.app.build_hash!r}")
    with TemporaryDirectory() as tmp:
        # Never compare or replace the user's previous outputs.
        # No arguments means the whole Rust registry, even if a Python file is missing.
        subprocess.run(["cargo", "run", "--release", "--locked", "--manifest-path",
                        str(ROOT / "Cargo.toml"), "--", *args.assets], cwd=tmp, check=True,
                       stdout=subprocess.DEVNULL)
        rust = Path(tmp) / "output"
        try:
            check_coverage(rust, set(names))
        except ValueError as error:
            parser.error(str(error))
        lod.OUTPUT_DIR = Path(tmp) / "reference"
        for name in names:
            with redirect_stdout(io.StringIO()):
                run_path(str(recipes[name]), run_name="__main__")
        print("Worst bidirectional errors by level (Blender 5.3.1 vs Rust)")
        print(f"{'Model':30} {'Rust tris':>8}   bounds(m)    point(m)          UV normal(deg)")
        results = [compare(name, lod.OUTPUT_DIR, rust, args.verbose) for name in names]
        count = sum(n for n, _ in results)
        bounds, point, uv, angle = np.max([errors for _, errors in results], axis=0)
        print(f"{count} primitive count differences. Max bounds {bounds:.6g} m, "
              f"point {point:.6g} m, UV {uv:.6g}, normal {angle:.6g} degrees.")
        if count or max(bounds, point) > 1e-5 or (args.strict and (uv > 1e-4 or angle > 1)):
            raise SystemExit("Outside comparison tolerances")


if __name__ == "__main__":
    main()
