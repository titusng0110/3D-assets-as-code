# Instructions for coding agents

Use Rust for static asset generation. Work from the repository root. Read the user’s request and `git status --short` before editing. Preserve local changes. Treat the Python code as a Blender 5.3.1 reference oracle. The native runtime must work without a Python interpreter, Blender, a graphics context or intermediate files.

## Workflow

1. Identify the intended change and what should stay fixed. Inspect the Rust recipe, its supported LODs, materials, pivots and tests. Capture the existing result for visual revisions.
2. Decide whether the request affects the silhouette, reusable texture, local wear or material factors. Keep an individual model’s dimensions, proportions, art direction and seeds inside its recipe. Check all callers before changing a shared finish.
3. Edit source and regenerate. Work from large forms to details. Keep geometry in metres, right handed and Z up. Maintain winding, per-corner UVs and consistent contact heights across levels. Use seeded randomness and deterministic traversal order.
4. Run the native checks and inspect the actual exports. Compare the same views across levels. Fix the source and rebuild if the result shows broken surfaces, clipping, seams, unexpected darkening, texture drift or loss of silhouette.
5. Report changes, levels, triangle counts, tests and unverified behavior. Keep build outputs, compiler caches and local preview files out of Git. Keep [README.md](README.md) focused on people trying the project.

## Scope of the Blender API

The supported Blender API is a deliberately selected subset for procedural static asset generation. Full Blender API coverage is not a project objective. Introduce additional operators only when concrete modelling requirements justify their implementation.

Keep the existing BMesh operator set frozen. Build recipes with the current tools first. Fix observable differences in existing operations and add small Blender regression cases before expanding the API. When a recipe hits a limitation, record the exact geometry it needs and why existing operations cannot produce it reasonably. Defer Boolean operations until then. Assign UVs and other corner data during construction when possible.

## Layer boundaries

| Layer | Owns | Must remain independent of |
| --- | --- | --- |
| [blender](blender/src/lib.rs) | Blender-compatible math, topology, spatial queries and static data | Project helpers, recipes and file export |
| [pipeline](pipeline/src/lib.rs) | Geometry, transforms, material creation, baking, detail, validation and serialization | Individual models and the Blender runtime |
| [static_assets](src/assets/mod.rs) | Model-specific construction and parameters | Other recipes, file I/O and global scene state |

Preserve the names, mathematical conventions, fields, defaults and error behavior of the supported Blender subset. Consult [compatibility notes](blender/README.md) before using an uncommon configuration. Return explicit errors for unsupported options. Compare operator changes with Blender 5.3.1 build `6dba84d904e6`, including invalid inputs, returned elements, winding, topology, normals and UV interpolation. Preserve source notices and licensing for translations. Exclude rendering, animation, rigging, physics, interactive editing and speculative modifier support.

## Recipe contract

Each model lives in `src/assets/<name>.rs` and exposes one public `create(options: impl Into<crate::BuildOptions>)` function returning `blender::Result<Asset>`. Keep private helpers in that file. Use `pipeline::prelude::*`. Register the module in [src/assets/mod.rs](src/assets/mod.rs), then add the builder and supported levels to [src/main.rs](src/main.rs). Use the [barrel](src/assets/barrel.rs) as the short example. For a minimal mesh, see the tested example in [pipeline/src/lib.rs](pipeline/src/lib.rs).

- Return owned objects directly. Do not export, invoke a shell or read from disk inside a recipe. Reject unsupported levels. Use the finest supported level for LOD0 and reduce mesh complexity where a distant viewer cannot see the difference.
- Keep root names, ordering, pivot locations, transforms and scale consistent. Check budgets across all mesh objects together. The LOD0–4 triangle ceilings are 100,000, 33,000, 10,000, 3,300 and 1,000. Check [export validation](pipeline/src/export.rs) for bounds and layout requirements.
- Use [geometry helpers](pipeline/src/geometry.rs) for rings, sweeps, solids and lofts and [transforms](pipeline/src/transforms.rs) for frames, reflection and pivots. Prefer one-segment `bevel_edges` on selected manufactured edges. Finish topology before UV edits and mask calculations. Prefer direct BMesh access for unusual topology.
- Use stable element IDs to index BMesh tables. Iterate live elements with `.iter()`. Use `.id` for links and `index_update()` for dense Blender indices. Reacquire affected elements after destructive operations. Call `normal_update()` after editing positions. `calc_loop_triangles()` preserves polygons. `ops::triangulate` changes topology.
- Pass a valid face slot for every surface. Use [pbr_material](pipeline/src/materials.rs) with sRGB hex colours and `MaterialArgs`. Metallic, opacity and roughness are in [0, 1]. Use `surface: None` for a uniform material. Leave the steel rim, cloth, wood and other surface choices in the recipe. Use `mesh_object` to convert a BMesh to owned mesh buffers and assign the palette.
- Define named finishes in [pipeline/src/surfaces/](pipeline/src/surfaces/mod.rs). Keep [baking](pipeline/src/baking.rs) generic. A finish supplies a deterministic periodic field of relief, tint and gloss, with tile and relief scales in metres. Store UVs per corner. Check orientation and seams, especially along locks, cloth strips and grain. Avoid unique atlases and baked directional lighting.
- See [detail](pipeline/src/detail.rs) for `edge_wear(mesh, edges, distance, WearArgs)` and `bake_detail(objects, distance, DetailArgs, wear)`. Select exposed convex edges only. Set a wear colour on receiving materials. Keep variation seeded. Use short-range occlusion after positioning nearby parts. Pass wear as pairs of object index and weights in live vertex order. Avoid wear on organic facets and coarse levels. Check the combined effect of texture cavities and contact shading.
- Unpack `let crate::BuildOptions { lod, bake_ao } = options.into();` and forward `bake_ao` in every `DetailArgs`. A bare LOD enables geometry AO. Use `cargo run --release --locked -- --no-ao barrel` for fast iteration. This skips the visibility tree and rays. It preserves wear and texture cavities, sets accessibility to 1 and omits the mask on objects without a wear input. Check the default shaded build before final review.
- The optional GLB attribute `_DETAIL` is normalized unsigned-byte VEC4. R stores strength-adjusted accessibility (1 exposed), G wear, B zero and A one. The viewer mixes the linear base colour toward `wearColor` and multiplies by accessibility. Engines may ignore both masks. Keep all colours, maps and material assignments in the ZIP.

## Material package v1

- Author colours and uniform PBR values with `pbr_material`. Blender slots are temporary authoring data. All material data, including assignments, belongs exclusively in `<stem>.materials.zip`. Never export material keys, vertex colours, texture images or fallback materials in the final GLBs.
- Reuse stable, unique material names across LODs. Identical names must have identical definitions. Each mesh primitive must have a binding. A lower level can omit materials by omitting the corresponding geometry.
- [pipeline/src/export.rs](pipeline/src/export.rs) writes a stored ZIP with deterministic timestamps. Its UTF-8 `manifest.json` has `version: 1` and three tables.

| Table | Contract |
| --- | --- |
| `models[filename]` | `sha256` covers the geometry GLB. `bindings[meshIndex][primitiveIndex]` gives a material name. Use glTF array order, including for meshes shared by multiple nodes. Reject stale or missing packages. |
| `materials[name]` | glTF metallic-roughness material factors, sidedness, alpha mode, emission and optional emissive strength extension. Omitted factors follow glTF defaults. Optional `surface` names a map set. Optional `wearColor` holds linear RGB for full wear. |
| `surfaces[key]` | `texCoord`, repeat `scale`, `offset`, `normalStrength`, `heightScaleMeters` and `maps` keyed by role. Each map records its relative PNG `file`, colour `space` and active `channels`. |

Each used finish currently writes three PNGs under `<finish>/`. Uniform materials need only the manifest. Keep ZIP entries uncompressed (`ZIP_STORED`) and filenames in the form `<finish>/<role>.png` with letters, digits, underscores or hyphens. The viewer filters entries by path and compression.

| Map | Interpretation |
| --- | --- |
| `base_color.png` | sRGB tint multiplied by the base colour in linear space. Optional alpha is linear opacity. |
| `normal.png` | Linear tangent-space XYZ with +Y up. Apply `normalStrength`. |
| `ormh.png` | Linear R occlusion, G roughness, B metallic, A height. Current bakes use R, G and A. Blue stays at 1 so the metallic factor is unchanged. White means high. |

Both preview tools support optional sRGB `emission` maps. Current assets use uniform emission. Height is available to other renderers. Neither review tool implements parallax. When changing the format, update the writer, [index.html](index.html), [preview.py](preview.py) and tests together.

## Verification

Run these commands from the checkout. Substitute the affected model names as needed. Without asset arguments the CLI builds all six recipes.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
cargo run --release --locked -- barrel
git diff --check
git status --short
```

Use `cargo test -p blender` or `cargo test -p pipeline` for independent layer checks. Review the real exports in [index.html](index.html). Select one family’s GLBs and matching ZIP together. Compare close, distant, front, side and back views. Inspect transparent surfaces and check LOD transitions from the same camera.

For reference comparisons only, `uv run python tools/compare_assets.py --strict` rebuilds both implementations in temporary directories and checks counts, object and material grouping, bounds and corresponding vertex positions, normals and UVs. The full run requires matching Python and Rust recipe sets, currently six models and 21 LODs. Pass individual asset names after the flag for a focused check. This comparison does not establish identical connectivity or triangle ordering. Use explicit topology fixtures for those checks. The optional Blender review command `uv run python preview.py barrel` renders the existing output files, including Rust exports. Do not rebuild the Python asset over the Rust files before reviewing them.

Preserve the reference recipes in `assets/`, Python helpers in `lib/` and Python finishes in `surfaces/` while compatibility work continues. Do not make a Rust test pass by changing the reference to agree. When updating the README image, assemble the real LOD0 exports with their ZIPs. Keep display-only scaling in the studio render and disclose it in the caption.
