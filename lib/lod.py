"""Build and validate procedural LOD families from independent Blender scenes."""

from hashlib import file_digest
import os
from pathlib import Path
from runpy import run_path
import subprocess
import sys
from tempfile import TemporaryDirectory

from lib.export import OUTPUT_DIR, reset_scene, write_glb
from lib.package import write_package
from lib.glb import glb_stats, layout_signature


TRIANGLE_BUDGETS = (100_000, 33_000, 10_000, 3_300, 1_000)
ALL_LEVELS = tuple(range(len(TRIANGLE_BUDGETS)))


def _lod_filename(name, level):
    return f"{name}_lod{level}.glb"


def _build_files(name, build, directory, levels):
    parts = {}
    for level in levels:
        reset_scene()
        build(level)
        path = directory / _lod_filename(name, level)
        parts[path.name] = write_glb(path)
    write_package(directory / f"{name}.materials.zip", parts)


def _validate_level(path, level, stats, base_layout, base_bounds):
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


def _digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def export_lods(script, build, *, levels=ALL_LEVELS, verify_repeat=False):
    """Publish the selected levels after validating bounds, budgets and optional repeatability."""
    script = Path(script).resolve()
    name = script.stem
    levels = tuple(levels)
    if not levels or levels[0] != 0 or levels != tuple(sorted(set(levels))) or any(i not in ALL_LEVELS for i in levels):
        raise ValueError("Pass increasing LOD indices starting at LOD0; omit any redundant levels")

    OUTPUT_DIR.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=OUTPUT_DIR) as temporary:
        staging = Path(temporary)
        _build_files(name, build, staging, levels)
        paths = {level: staging / _lod_filename(name, level) for level in levels}
        stats = {level: glb_stats(path) for level, path in paths.items()}
        base_layout = layout_signature(paths[0])
        for level, path in paths.items():
            _validate_level(path, level, stats[level], base_layout, stats[0].bounds)

        package = staging / f"{name}.materials.zip"
        outputs = [*paths.values(), package]
        if verify_repeat:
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
            for path in outputs:
                if _digest(path) != _digest(replay / path.name):
                    raise ValueError(f"{path.name}: Output changed on a fresh Python process")

        package_size = package.stat().st_size
        for path in outputs:
            path.replace(OUTPUT_DIR / path.name)
        for level in ALL_LEVELS:
            if level not in levels:
                (OUTPUT_DIR / _lod_filename(name, level)).unlink(missing_ok=True)

    print(f"Material package: {OUTPUT_DIR / package.name} ({package_size:,} bytes)")
    print(f"\n{name} LOD build\n")
    print(f"{'LOD':<5} {'Triangles':>10} {'Ceiling':>10} {'Bytes':>12}  File")
    for level in ALL_LEVELS:
        if level not in stats:
            print(f"LOD{level:<2} {'—':>10} {TRIANGLE_BUDGETS[level]:>10,} {'—':>12}  skipped")
            continue
        row = stats[level]
        print(f"LOD{level:<2} {row.triangles:>10,} {TRIANGLE_BUDGETS[level]:>10,} "
              f"{row.bytes:>12,}  {OUTPUT_DIR / paths[level].name}")
    return tuple(OUTPUT_DIR / path.name for path in paths.values())


if __name__ == "__main__":
    script, builder, destination, *levels = sys.argv[1:]
    _build_files(Path(script).stem, run_path(script)[builder], Path(destination), tuple(map(int, levels)))
