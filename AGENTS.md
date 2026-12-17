# Asset conventions

- Keep each asset in one runnable `assets/<name>.py` script. Build it entirely in Python with `bpy`, `bmesh` and `mathutils`. Import `bpy` first so it initializes the bundled modules. Put reusable geometry, materials and GLB export code in `lib/`.
- Use one Blender unit per metre and Z-up in source. Put a grounded prop’s origin at the centre of its footprint on Z=0, or choose a pivot suited to the asset’s use. The exporter converts to glTF’s Y-up convention.
- Keep triangle counts appropriate to the screen size and silhouette. Use clean faces and outward normals, with intentional flat or smooth shading. Use glTF-compatible Principled BSDF materials and add UVs for textured assets. Keep material slots and mesh parts purposeful.
- For natural-language feedback, edit the named asset’s procedural source. Apply shared design changes consistently across its LODs. Preserve the established scale, pivot, output name and visual choices outside the request. Update a shared helper when the change applies across assets.

## Level of detail

**These triangle budgets are upper limits, never targets.** Use only the geometry an asset needs for its intended screen size and silhouette. Leave unused budget available and skip redundant levels, especially for simple assets.

| Level | Maximum triangles |
| --- | ---: |
| LOD0 | 100,000 |
| LOD1 | 33,000 |
| LOD2 | 10,000 |
| LOD3 | 3,300 |
| LOD4 | 1,000 |

- Use `lib.lod.export_lods(Path(__file__), build_asset, levels=(0, 4))` in an asset’s entry point, replacing the example tuple with the levels it needs. Define `build_asset(level)` at module scope and let the pipeline reset the scene. Keep inputs in code, build in stable order, and use local random generators with explicit seeds.
- The ceilings in `lib/lod.py` apply to exported scene triangles. Keep LOD0 and select the lower levels that offer a useful reduction in detail. Use increasing global level numbers in `output/<name>_lod<N>.glb`, even when there are gaps. The barrel uses LOD0 and LOD4, the hut adds LOD2 and LOD3, and the mammoth uses all five. A successful build clears stale generated siblings for omitted levels.
- Use one source of truth for major proportions and construction. Preserve LOD0 when adding lower levels to an existing asset. Simplify by reducing profile stations, segments, feature density and material complexity. Keep identifying silhouettes and features at the coarsest level. Use procedural geometry simplification in place of general-purpose decimation.
- Preserve Z-up source orientation, the ground contact, and the same named scene roots, transforms and pivot. For a rigged asset, reuse the named skeleton, joint order, rest transforms and inverse bind matrices at every level. Retain suitable skin weights on simplified geometry. The build checks exported roots and skins and allows each world bounds coordinate to vary from LOD0 by up to 3% of that axis’s span, with a 5 mm minimum tolerance. Check the silhouette and rig deformation visually when applicable.
- Run `uv run python assets/<name>.py`. The pipeline checks budgets, bounds and root or skin compatibility, then rebuilds in a fresh Python process with a different hash seed and checks SHA-256 digests before publishing. Review the printed table for triangle counts, ceilings, materials, bytes and repeat results.
- Select or drop the generated family together in `index.html`. Compare the levels from the same camera and check silhouettes, materials, ground contact and pivots. Run `uv run python -m unittest discover -s tests` after changing the shared pipeline. Keep generated GLBs and local caches out of Git.
