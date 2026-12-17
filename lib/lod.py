"""Build and validate procedural LOD families from independent Blender scenes."""

from hashlib import file_digest
import os
from pathlib import Path
from runpy import run_path
from struct import unpack
import subprocess
import sys
from tempfile import TemporaryDirectory

from lib.export import OUTPUT_DIR, glb_stats, node_transform, read_glb_json, reset_scene, write_glb


TRIANGLE_BUDGETS = (100_000, 33_000, 10_000, 3_300, 1_000)
ALL_LEVELS = tuple(range(len(TRIANGLE_BUDGETS)))


def lod_filename(name, level):
    return f"{name}_lod{level}.glb"


def build_files(name, build, directory, levels):
    for level in levels:
        reset_scene()
        build(level)
        write_glb(directory / lod_filename(name, level))


def layout_signature(path):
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
            return tuple(round(value, 6) for row in node_transform(nodes[index]) for value in row)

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


def validate_level(path, level, stats, base_layout, base_bounds):
    budget = TRIANGLE_BUDGETS[level]
    if not 0 < stats.triangles <= budget:
        raise ValueError(f"{path.name}: {stats.triangles:,} triangles; expected 1–{budget:,} for LOD{level}")
    if layout_signature(path) != base_layout:
        raise ValueError(f"{path.name}: root transform or skeleton differs from LOD0")
    low, high = base_bounds
    for axis, name in enumerate("XYZ"):
        tolerance = max(0.005, 0.03 * (high[axis] - low[axis]))
        if any(abs(candidate[axis] - reference[axis]) > tolerance
               for candidate, reference in zip(stats.bounds, base_bounds, strict=True)):
            raise ValueError(f"{path.name}: {name} bounds differ from LOD0 by more than {tolerance:.3f} m")


def digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def export_lods(script, build, *, levels=ALL_LEVELS):
    """Publish the selected levels after validating bounds, budgets and repeatability."""
    script = Path(script).resolve()
    name = script.stem
    levels = tuple(levels)
    if not levels or levels[0] != 0 or levels != tuple(sorted(set(levels))) or any(i not in ALL_LEVELS for i in levels):
        raise ValueError("Pass increasing LOD indices starting at LOD0; omit any redundant levels")

    OUTPUT_DIR.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=OUTPUT_DIR) as temporary:
        staging = Path(temporary)
        build_files(name, build, staging, levels)
        paths = {level: staging / lod_filename(name, level) for level in levels}
        stats = {level: glb_stats(path) for level, path in paths.items()}
        base_layout = layout_signature(paths[0])
        for level, path in paths.items():
            validate_level(path, level, stats[level], base_layout, stats[0].bounds)

        replay = staging / "repeat"
        replay.mkdir()
        seed = "6451" if os.environ.get("PYTHONHASHSEED") == "179" else "179"
        result = subprocess.run(
            [sys.executable, "-m", "lib.lod", str(script), build.__name__, str(replay), *map(str, levels)],
            cwd=Path(__file__).resolve().parents[1], env={**os.environ, "PYTHONHASHSEED": seed},
            text=True, capture_output=True,
        )
        if result.returncode:
            raise RuntimeError(f"LOD repeat build failed for {name}\n{result.stdout}{result.stderr}")
        for path in paths.values():
            if digest(path) != digest(replay / path.name):
                raise ValueError(f"{path.name}: GLB changed on a fresh Python process")

        for path in paths.values():
            path.replace(OUTPUT_DIR / path.name)
        for level in set(ALL_LEVELS) - set(levels):
            (OUTPUT_DIR / lod_filename(name, level)).unlink(missing_ok=True)

    print(f"\n{name} LOD build\n")
    print(f"{'LOD':<5} {'Triangles':>10} {'Ceiling':>10} {'Materials':>10} {'Bytes':>12}  {'SHA-256 repeat':<14}  File")
    for level in ALL_LEVELS:
        if level not in stats:
            print(f"LOD{level:<2} {'—':>10} {TRIANGLE_BUDGETS[level]:>10,} {'—':>10} {'—':>12}  skipped")
            continue
        row = stats[level]
        print(f"LOD{level:<2} {row.triangles:>10,} {TRIANGLE_BUDGETS[level]:>10,} {row.materials:>10,} "
              f"{row.bytes:>12,}  {'match':<14}  {OUTPUT_DIR / paths[level].name}")
    return tuple(OUTPUT_DIR / path.name for path in paths.values())


if __name__ == "__main__":
    script, builder, destination, *levels = sys.argv[1:]
    build_files(Path(script).stem, run_path(script)[builder], Path(destination), tuple(map(int, levels)))
