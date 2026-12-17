# 3D Assets as Code

Generate game assets and procedural levels of detail with Blender’s Python API. Install [uv](https://docs.astral.sh/uv/), then run the asset you want from the repo root.

```sh
uv run python assets/barrel.py
uv run python assets/hunters_hut.py
uv run python assets/woolly_mammoth.py
uv run python assets/jedi_knight.py
```

`uv` provisions Python 3.13 and installs the locked dependencies on the first run. The [bpy 5.3.1 wheel](https://pypi.org/project/bpy/5.3.1/#files) is available for Apple Silicon macOS 13+, Linux x86-64 with glibc 2.28+, and Windows x86-64 or ARM64. The script needs no Blender GUI or separate Blender install.

Each build writes `output/<asset>_lod<N>.glb` for the levels shown below. The shared pipeline checks triangle budgets, dimensions, pivots, and rig compatibility, and compares GLB hashes after rebuilding in a fresh Python process. The summary table reports triangles, materials, bytes and repeat results.

| Asset | Exported levels |
| --- | --- |
| `barrel` | LOD0, LOD4 |
| `hunters_hut` | LOD0, LOD2, LOD3, LOD4 |
| `woolly_mammoth` | LOD0 through LOD4 |
| `jedi_knight` | LOD0, LOD3, LOD4 |

Open `index.html` in your browser and use **Open GLB** or drop a `.glb` file onto the page. Select or drop multiple levels of the same asset together to reveal the LOD selector. It shows the current triangle count and keeps the camera in place as you switch. Drag to orbit and scroll to zoom. The viewer loads Google’s `<model-viewer>` from a CDN and reads your files locally. It works without a web server or frontend build.

For a new asset, define a `build_asset(level)` function in `assets/<name>.py` and call `export_lods(Path(__file__), build_asset, levels=(0, 4))` at the entry point, choosing the tuple for your asset. Use the barrel as a compact example. The ceilings for LOD0 through LOD4 are **100,000, 33,000, 10,000, 3,300, and 1,000 triangles**. Use the detail needed for the asset’s silhouette and screen size, and include only levels with useful geometry reductions. See [AGENTS.md](AGENTS.md) for the modelling and validation conventions.

Run the test suite with `uv run python -m unittest discover -s tests`. Commit source, tests, documentation, and the dependency lockfile. Git ignores generated `output/` files, the virtual environment, and bytecode caches.

## License

This project is available under the [MIT License](LICENSE).
