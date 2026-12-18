# Static asset workflow

Work from the repository root. Check `git status --short` and preserve local edits. Rust generation must work without Python, Blender, a graphics context or intermediate files.

[Template](#runnable-template) · [LODs](#lod-policy) · [Helpers](#choose-a-helper) · [Materials](#materials-and-uvs) · [Detail](#surface-detail) · [Export](#build-pipeline) · [Troubleshooting](#troubleshooting)

## Workflow

1. Read the recipe, related helpers and tests. For revisions, build and save a baseline JPEG outside `output/`. Preserve the matching GLBs and ZIP if you need to inspect the old model again.
2. Identify what should stay fixed, including dimensions, pose, contact points, pivots and palette. For “less glossy”, raise roughness. For “shaggier”, change the locks for silhouette and the finish for individual strands. Check which models share that finish.
3. Build the large forms first. Fit details to real sections and assign each face a material slot. Finish topology before final UVs and wear. Position all parts before baking occlusion.
4. Rebuild and [inspect the JPEG](#visual-review). Correct the source and repeat. Preserve LOD0 when adding only a distant level.
5. [Verify](#verification) all affected levels with default AO. Report triangle counts, changes, checks and anything you could not inspect. Keep generated files and caches out of Git.

### Visual review

Agents use [preview.js](preview.js). Run `npm ci` once per checkout with Node 20+. Use installed Chrome or run `npx playwright-core install chromium`. Only previews need these dependencies.

For a baseline or final review, substitute the registered asset name for `barrel`.

```sh
cargo run --release --locked -- barrel && node preview.js barrel
```

**Open `output/barrel.preview.jpg`.** Each row shows one LOD and its triangle count. Compare three-quarter, front, side and back views at the same camera settings across rows. Check silhouette, contact, clipping, missing faces, seams, grain direction, transparency and dark joints. Compare against the baseline at the intended screen size.

For quick iterations, skip AO and capture just LOD0 at 256 pixels per view.

```sh
cargo run --release --locked -- --no-ao barrel && node preview.js barrel --levels 0 --size 256
```

The script reads existing GLBs and their matching ZIP. `--levels 0 4` selects two rows when both exist. Omitting the flag captures all exported levels. Each view defaults to 640 × 640 pixels; use `--size` to override. A successful preview replaces the JPEG. Check both commands succeeded before trusting it.

For manual inspection, open [index.html](index.html) and select one asset’s GLBs and matching ZIP together. The browser viewer loads its libraries online. The preview script uses local copies.

## Frozen Blender API

**Never expand the Blender subset.** Treat `blender/` as read-only during asset work. The [68 BMesh operators](blender/README.md#frozen-bmesh-operators), element API, utilities, `mathutils` and `bpy::types` are frozen. No additions, replacements, aliases, renamed functions, new options or modifiers.

Use [existing helpers](#choose-a-helper), compose supported operations or build vertices and faces directly. If a shape seems to require an unsupported operation such as a Boolean, change the construction. Report any remaining limitation. Maintenance may fix existing behaviour and improve performance within the frozen API.

## Adding shared helpers

Add a helper to [pipeline/src/](pipeline/src/lib.rs) when it solves a current problem and has clear uses across unrelated future assets. One use is enough. A path sweep can shape tusks, pipes and railings. Keep a specific tusk’s curve in the [recipe](src/assets/).

- Compose existing operations and Rust math. Avoid thin wrappers and imitations of unsupported Blender functions.
- Accept paths, dimensions, material slots and resolution as inputs. Leave placement, seeds and LOD decisions to the recipe.
- Test independently of a model. Document inputs, units, constraints and return values in [Choose a helper](#choose-a-helper) or the relevant section below.

## Layer boundaries

| Layer | Owns | Must remain independent of |
| --- | --- | --- |
| [blender](blender/src/lib.rs) | Blender-compatible math, topology, spatial queries and static data | Project helpers, recipes and file export |
| [pipeline](pipeline/src/lib.rs) | Geometry, transforms, material creation, baking, detail, validation and serialization | Individual models and the Blender runtime |
| [static_assets](src/assets/mod.rs) | Model-specific construction and parameters | Other recipes, file I/O and global scene state |

Follow [Blender compatibility notes](blender/README.md). Preserve names, fields, math conventions, defaults, errors, source notices and licensing. Reject unsupported options explicitly. Keep rendering, animation, rigging, physics and interactive editing outside the engine.

## Recipe contract

Keep one file per model in [src/assets/](src/assets/), with one public `create(options: impl Into<crate::BuildOptions>) -> Result<Asset>` function and private helpers. Import `pipeline::prelude::*` for the recipe types and helpers. Return owned objects directly. Keep proportions, pose, resolution, colour choices and seeds in the recipe. Use stable construction order and local seeded generators. Avoid file I/O, shell commands, clocks, global state and serialization in `create`.

| Example | Pattern to reuse | LODs |
| --- | --- | --- |
| [Barrel](src/assets/barrel.rs) | Profile fitting, per-face slots, selected bevels, vertical grain and rim wear | 0, 4 |
| [Hunter’s hut](src/assets/hunters_hut.rs) | Seeded variation, multiple roots, simplified timber and thatch | 0, 2, 3, 4 |
| [Woolly mammoth](src/assets/woolly_mammoth.rs) | Fitting locks to faceted sections, curved sweeps and group transforms | 0, 1, 2, 3, 4 |
| [Jedi knight](src/assets/jedi_knight.rs) | Clothing lofts, fitted panels, emission and a separate grip pivot | 0, 3, 4 |
| [Saphira](src/assets/saphira.rs) | Scale texture, raised details and translucent wings | 0, 2, 3, 4 |
| [Siu mai](src/assets/siumai.rs) | Pleated wrappers, seeded variations and fitting toppings to the filling with a BVH | 0, 2, 3 |

## Runnable template

Save this example as `src/assets/beacon.rs`. The amber lens follows the post’s rim when the height changes.

```rust
use pipeline::prelude::*;

pub fn create(options: impl Into<crate::BuildOptions>) -> Result<Asset> {
    let crate::BuildOptions { lod, bake_ao } = options.into();
    let (sides, subdivisions) = match lod {
        0 => (24, 3),
        4 => (8, 2),
        _ => return Err(format!("Unsupported beacon LOD {lod}")),
    };
    let steel = pbr_material("Steel", "#576878", MaterialArgs {
        metallic: 0.75, roughness: 0.4, surface: Some("iron"),
        ..Default::default()
    })?;
    let lens = pbr_material("Amber", "FF9138", MaterialArgs {
        emission_strength: 2.0, ..Default::default()
    })?;

    let mut bm = bmesh::new();
    let rings = add_cylinder(
        &mut bm, Vec3::ZERO, Vec3::Z * 0.8, 0.18, 0,
        Some(0.12), sides, None, None, 0.0, true,
    )?;
    let rim = &rings[1];
    let top = rim.iter().map(|&v| bm.verts[v].co).sum::<Vec3>() / rim.len() as f32;
    add_ellipsoid(
        &mut bm, top, Vec3::new(0.10, 0.10, 0.15), 1,
        Vec3::Z, Vec3::Y, subdivisions, true,
    )?;
    bm.loops.layers.uv.verify();
    let mut objects = vec![mesh_object("Beacon", &mut bm, &[steel, lens], None, false)?];
    let args = DetailArgs { bake_ao, strength: 0.3, ..Default::default() };
    bake_detail(&mut objects, 0.04, args, &[])?;
    Ok(Asset { objects })
}
```

1. Add `pub mod beacon;` in [src/assets/mod.rs](src/assets/mod.rs).
2. Add `("beacon", &[0, 4], beacon::create),` to `ASSETS` in [src/main.rs](src/main.rs). The registry key sets the file prefix. The object name sets the scene root.
3. Run `cargo run --release --locked -- beacon && node preview.js beacon`.
4. Check `output/beacon_lod0.glb` (412 triangles), `output/beacon_lod4.glb` (108) and `output/beacon.materials.zip`. Compare both rows in `output/beacon.preview.jpg`.

A bare LOD such as `beacon::create(4)?` enables geometry AO. Forward `bake_ao` to each `DetailArgs` so callers can skip it per build. For a smaller example, see the [tested box](pipeline/src/lib.rs).

## LOD policy

Use the least geometry that preserves the silhouette at the intended screen size. Each ceiling covers **all objects combined**. Always include 0. Choose unique, strictly increasing indices from 0 through 4 and reject unsupported levels. Use `&[0]` for a single level. Skip redundant levels without renumbering them.

| Level | LOD0 | LOD1 | LOD2 | LOD3 | LOD4 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Triangle ceiling | 100,000 | 33,000 | 10,000 | 3,300 | 1,000 |

- Reduce sections, side counts, subdivisions and repeated small parts in the recipe. Replace fine clusters with larger masses. Keep landmarks, extremities and contact points. Prefer deliberate simplification over general decimation.
- Use metres, radians and right-handed Z-up coordinates. Place grounded props at Z = 0 with the origin at the footprint centre. Use functional pivots for tools. Keep root names, order, transforms and pivots stable across levels.
- The exporter converts `(x, y, z)` to glTF `(x, z, -y)`. On each world axis, both minimum and maximum must stay within `max(0.005 m, 0.03 × LOD0 span on that axis)` of LOD0. Check the narrowest axis as well as overall height.

## Choose a helper

[Geometry helpers](pipeline/src/geometry.rs) append to a caller-owned `&mut BMesh`. They return local IDs inside `Result` and leave separate pieces unwelded. A `Ring` is a `Vec<usize>` of vertex IDs. Supply finite coordinates, nonzero axes and hints, positive dimensions and at least three sides. Pass slot indices in palette order. `None` for an optional cap slot inherits the wall material.

| What you know | Helper and result | Check |
| --- | --- | --- |
| Centre and full XYZ dimensions | `add_box` returns eight vertices, lower four first | Rotate about the centre using a `Mat3` |
| Two end centres and a rectangular section | `add_beam` returns two four-corner rings | Local Z follows the beam, width spans X and depth spans Y |
| Two end centres and a radius | `add_cylinder` returns two rings | Pass `Some(end_radius)` for a frustum |
| A curved path with a radius at each station | `add_tube` returns one ring per centre | Avoid duplicate centres, reversals and self-intersections at tight bends |
| Centre and three semi-axes | `add_ellipsoid` returns icosphere vertices | Subdivisions start at 1. Each extra step quadruples triangles |
| A simple outline and a thickness vector | `add_panel` returns front and back rings | Use a nearly planar loop without a repeated endpoint. Offset across the plane |
| Horizontal ellipses | `add_loft` returns rings in station order | Supply `[z, cx, cy, rx, ry]` in monotone height order. Equal heights can form steps |
| A radial profile | `add_lathe` revolves `(height, radius)` pairs about an axis | Only endpoint radii may be zero. Each pole returns a single vertex |
| A circular tube | `add_torus` returns minor rings | Major radius reaches the centreline and exceeds the minor radius. Cost is `2 × major_segments × minor_segments` triangles |
| Custom sections or wall colours | `add_ring`, `bridge_rings` and `close_loft` | Match seams and winding before bridging |

### Rings and fitted details

`add_ring` samples angles from +X toward +Y at a fixed Z. Supply disjoint rings of equal length, counterclockwise when looking from the destination back toward the start. `bridge_rings` returns one quad per edge, including the closing edge. `close_loft` builds the walls and both flat caps. Use one approach per span to avoid duplicate faces.

For one contrasting stripe and a matching top, use two palette slots. Each returned wall row connects adjacent sections.

```rust
let mut bm = bmesh::new();
let angles = (0..8).map(|i| std::f32::consts::TAU * i as f32 / 8.0).collect::<Vec<_>>();
let rings = [
    add_ring(&mut bm, &angles, &[0.30; 8], 0.0)?,
    add_ring(&mut bm, &angles, &[0.20; 8], 0.5)?,
];
let (_, rows, cap) = close_loft(&mut bm, &rings, 0, None, None, true)?;
bm.faces[rows[0][0]].material_index = 1;
bm.faces[cap].material_index = 1;
```

- `sample_profile(&stations, at)?` linearly interpolates all columns after the first. Use strictly increasing coordinates and sample within the endpoints. For `[height, radius]` rows, take `sample_profile(&stations, z)?[0]`.
- `polygon_direction(heading, sides)?` returns `(x, y)` interpolated between adjacent vertices of a unit polygon. Preserve its shorter length between corners so a fitted detail sits on the flat panel. Account for the section’s phase.
- Use direct BMesh operations for unusual topology. Iterate live elements with `.iter()`. Index by `.id` and use `index_update()` for dense Blender indices. Reacquire affected IDs after destructive edits. Call `normal_update()` after moving vertices. `calc_loop_triangles()` preserves polygons. `ops::triangulate` changes topology.

### Transforms and pivots

Use the [transform helpers](pipeline/src/transforms.rs) to build pieces in convenient local coordinates.

- `align_axis(direction, up_hint)?` returns a right-handed `Mat3`. Local +Z follows the direction and +Y follows the projected hint. For identity pass `Vec3::Z, Vec3::Y`. `local_frame(origin, forward, up_hint)?` adds translation. Use `transform_point3` for positions and `transform_vector3` for directions.
- `transform_vertices(&mut bm, &ids, matrix)?` moves each vertex once and returns unique IDs in first-seen order. Shared vertices move every incident face.
- `mirror_geometry(&mut bm, &[], &[], &faces, 'X', 0.0, true)?` duplicates a solid across X = 0, corrects winding and returns vertex, edge and face IDs. Pass faces for a solid. Passing only vertices copies only points. In-place reflection requires all incident geometry. The seam stays unwelded.
- `set_pivot(&mut obj, pivot)?` moves the origin to a world point while preserving world geometry. Use an invertible transform. Check the grip or ground contact in every level.

## Materials and UVs

Use [`pbr_material(name, color, args)`](pipeline/src/materials.rs) with six-digit sRGB hex strings, optionally prefixed by `#`. It returns a linear-colour material. `MaterialArgs::default()` gives metallic 0, roughness 0.7, opacity 1, single-sided rendering and no emission, wear colour or texture. Keep metallic, roughness and opacity in [0, 1]. Nonnegative `emission_strength` uses the base colour unless `emission_color` is set. Inspect overlapping translucent faces. Reserve `double_sided` for genuinely two-sided surfaces.

`mesh_object(name, &mut bm, &palette, pivot, recalculate_normals)?` copies the finished mesh into an owned object, applies an optional world pivot, prepares UVs and calculates tangents. Check winding before requesting the optional recalculation pass. For authored split normals, use the [Mesh setters](blender/README.md#public-api) and recalculate tangents after edits.

- For uniform surfaces use `surface: None`. Use `Some("oak")`, `Some("wool")` or another [registered finish](pipeline/src/surfaces/mod.rs) for fine variation. Different palette colours can share one finish.
- **UV0 has two defaults.** With no layer, `mesh_object` gives each face a unit tile. Call `let uv = bm.loops.layers.uv.verify();` to create a blank layer. All-zero faces in that layer get box projection in local metres. If you write any nonzero corner, fill the whole face using `bm.loops[id][uv].uv`. Follow the barrel grain, robe lapel or direction of each fur lock. Keep physical scale consistent across LODs.
- Add a finish in `pipeline/src/surfaces/`. Register a stable name in `finish` with a `fn(usize) -> Field`, tile and relief metres, normal strength and tile size. Return `size × size` row-major `[height, sRGB tint, gloss]` samples in [0, 1]. Test seams along both axes.
- Keep [baking](pipeline/src/baking.rs) generic. `periodic_noise(&mut draw, columns, rows)` returns a tileable sampler. `bake(name, finish)?` returns metadata and PNG bytes. The package writer bakes each used finish once per family. Keep directional lighting out of the maps.

## Surface detail

Use [detail helpers](pipeline/src/detail.rs) for effects tied to this mesh. Keep repeating grain, scales and fine cavities in the shared finish. Leave lighting and shadows to the renderer.

1. **Bevel selected edges.** `bevel_edges(&mut bm, &rim_edges, 0.005, 1)?` offsets adjoining faces by 5 mm and returns generated face IDs. Use distinct live manifold edges, positive width in metres and a positive segment count. Start with one segment on manufactured rims. Inspect material boundaries and avoid intersecting offsets. Re-select edges after bevels, then finish UVs. Omit insignificant bevels at distance.
2. **Choose wear receivers.** `edge_wear(&mut bm, &edges, distance, args)?` returns one weight per live vertex in iteration order. Only selected convex edges above `min_angle` seed wear. It fades along connected edges within the local distance in metres. `WearArgs` defaults to strength 1, threshold `35_f32.to_radians()`, variation 0.35 and seed 0. Strength and variation are in [0, 1]. Set `wear_color` on receiving materials. Avoid organic facets and large coarse faces where interpolation spreads wear too far.
3. **Bake contact shading.** `bake_detail(&mut objects, distance, args, &wear)?` builds one world-space BVH over the positioned parts. Supply wear as `(object_index, weights)` pairs. It returns raw accessibility per object and vertex, from 0 blocked to 1 exposed. Deterministic hemisphere rays give nearby hits more weight, fading to zero at the maximum distance in metres. Strength in [0, 1] controls only the stored darkening. `DetailArgs` defaults to AO enabled, 12 samples, strength 0.5 and bias 0.0001 m. Use a positive sample count and a positive bias smaller than the ray distance and intended gaps. Start with low strength and short rays on clothing and fur. Increase samples for speckling.

For example, after choosing the iron edges of a finished hoop, bake it with the wood so both contribute to occlusion. The hoop is object 1.

```rust
let weights = edge_wear(&mut bm, &iron_edges, 0.011, WearArgs {
    strength: 0.7, variation: 0.6, ..Default::default()
})?;
let hoop = mesh_object("Hoop", &mut bm, &palette, None, false)?;
let mut objects = vec![wood, hoop];
let args = DetailArgs { bake_ao, samples: 16, ..Default::default() };
bake_detail(&mut objects, 0.065, args, &[(1, weights)])?;
```

The optional GLB `_DETAIL` is a normalized unsigned-byte VEC4. R stores `1 - strength × (1 - accessibility)`, G stores wear, B is zero and A is one. The viewer mixes the base colour toward `wearColor` in linear space, multiplies by R and retains the maps and opacity. Engines may ignore both masks.

`--no-ao` skips visibility rays, retains wear and texture cavities, sets accessibility to 1 and omits the attribute on objects without wear input.

## Material package v1

- Author colours and uniform PBR values with `pbr_material`. Material slots belong to the in-memory mesh. All material data, including assignments, belongs exclusively in `<stem>.materials.zip`. Never export material keys, vertex colours, texture images or fallback materials in the final GLBs.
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

The viewer supports optional sRGB `emission` maps. Current assets use uniform emission. Height is available to other renderers. The viewer does not implement parallax. Keep the writer, viewer, preview script and tests in sync when the format changes.

## Build pipeline

Use the [CLI](src/main.rs) for normal builds. With no names, `cargo run --release --locked` builds every registered recipe. Pass one or more stems to limit the build. For games and simulations, call the recipe directly to obtain mesh and material data without any files.

[`export_lods(dir, stem, levels, create)`](pipeline/src/export.rs) returns `Vec<GLBStats>` in level order on success. It stages a fresh asset per level, validates the triangle counts, root transforms and bounds against LOD0 and writes one material ZIP. It backs up the previous family before replacing files, removes omitted levels on success and attempts rollback on publication errors. If rollback fails, preserve the reported backup directory. Publication spans multiple files, so wait for completion before reading them.

| Lower-level helper | Use |
| --- | --- |
| `reset_scene()` | Returns an empty `Asset`. There is no global scene to clear |
| `separate(&asset)?` | Returns geometry GLB bytes and a `Part` with materials, bindings and digest |
| `write_glb(path, &asset)?` | Writes one GLB and returns its `Part`. Bypasses family validation |
| `write_package(path, &parts)?` | Takes a `BTreeMap<String, Part>` keyed by original GLB filename |
| `read_glb_json(&bytes)?` | Parses the JSON chunk from a GLB byte slice |
| `glb_stats(path)?` | Reads triangles, material count, bytes and world bounds. Expect zero GLB materials |
| `layout_signature(path)?` | Returns sorted root names and transforms for comparison with LOD0 |

## Verification

For shared changes, add behavioural tests and preview every affected model. Check edited documentation links, examples and commands. For Rust changes, run the following checks.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
cargo run --release --locked
git diff --check
```

- Run `cargo test -p blender` or `cargo test -p pipeline` for isolated checks. Test winding before normal correction, adjacency and ID validity after topology changes, UV seams and world-space pivot invariants. Check [native builds](tests/native.rs), material bindings, masks, budget failures and publication rollback where relevant.
- For model changes, compare the exported levels with the recipe’s Rust regression tests and the saved baseline. The seven current recipes produce 24 GLBs and seven ZIPs. Explain any changes to counts, bounds, materials or pivots before updating expectations.
- For Blender fixes, compare with Blender 5.3.1 build `6dba84d904e6`. Record inputs and expected behaviour in a Cargo-only regression test. Cover invalid inputs, returned elements, ordering, winding, topology, normals and UV interpolation as applicable.

### README images

- For [the barrel comparison](docs/images/barrel-lods.jpg), use the default Rust build with AO enabled, run `node preview.js barrel` and copy `output/barrel.preview.jpg` to `docs/images/barrel-lods.jpg`. Check the matching four views and triangle labels against the CLI output.
- For [the asset showcase](docs/images/asset-showcase.jpg), use the mammoth, bicycle, siu mai and barrel LOD0 meshes with their matching material packages. Keep display scaling, angles, lights and ground local to the presentation. Preserve source dimensions, review at README width and disclose the display-only scaling in the caption (mammoth at 31%, siu mai and steamer at 5.5×).

## Troubleshooting

| Symptom | First check |
| --- | --- |
| Unknown asset or unsupported level | Module declaration, CLI registry key, level list and recipe match arms |
| Stale view or missing package | Check build exit status, original names and matching GLB digests. Rerun the preview after a successful export |
| Missing preview row | Check the registered levels, manifest filenames and `--levels` filter |
| Preview cannot start | Run `npm ci`, check Chrome or install Playwright Chromium. Match the viewer dependency versions in `index.html` and `package.json` |
| Stretched or rotating texture | Every UV0 corner, seam placement, local units and tile scale across levels |
| Missing or dark faces | Winding, collapsed sections, slot order and backface culling. Compare with `--no-ao` to isolate contact shading |
| Bounds or layout drift | Lost extrema, angular phase, names, transforms and pivots |
| Over budget | Total cost across objects, repeated parts, angular resolution and icosphere subdivisions |
| Different results on repeat builds | Unordered traversal, seeds, mutable globals and construction order |
