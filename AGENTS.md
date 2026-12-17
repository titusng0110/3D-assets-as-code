# Instructions for coding agents

Use this guide when creating or revising static 3D assets in this repository. Work from the repository root. Translate the user’s visual feedback into source edits, rebuild the affected models and inspect the results. Keep setup, examples and the project overview in [README.md](README.md). Keep agent procedures, helper contracts and verification requirements here.

[Workflow](#workflow) · [Runnable template](#runnable-template) · [LOD policy](#lod-policy) · [Choose a helper](#choose-a-helper) · [Geometry](#geometry) · [Transforms](#transforms) · [Materials](#materials) · [Surface detail](#surface-detail) · [Package format](#material-package-v1) · [Build pipeline](#build-pipeline) · [Verification](#verification)

## Workflow

First identify what the user wants to change and what should stay fixed. For a request about one model, prefer its script and material settings. Before editing a shared finish, identify every asset that uses it and verify them all. If the user gives a broad visual direction, choose a concrete first edit and judge it from matched views.

1. **Inspect the starting point.** Run `git status --short`. Read the asset, relevant helpers and tests, including untracked changes. For revisions, note the scale, pose, contact points, named roots, pivots, palette and existing levels. If a before-and-after comparison will help, generate the original preview and copy it outside `output/` before rebuilding.
2. **Decide what belongs in the mesh.** Model the outline, gaps, large overlaps and contact surfaces. Use a uniform material for constant properties and a baked finish for fine variation. For “less glossy”, start with roughness. For “deeper blue”, start with the palette. For “shaggier”, decide whether the outline needs longer locks, the surface needs finer strands, or both.
3. **Edit the recipe.** Keep one runnable `assets/<name>.py` per model. Define proportions, colour choices, pose, variation and [levels](#lod-policy) there. Build large forms before details. Use native BMesh data and the [shared helpers](#choose-a-helper). Put reusable surface patterns in [surfaces/](surfaces/).
4. **Assign every face.** Create named materials inside the builder, use their slot indices on faces and pass the palette to `mesh_object`. Follow [Materials](#materials) for UVs and directional detail. After positioning all parts, bake [surface detail](#surface-detail) where the mesh benefits from contact shading or wear. Apply revisions consistently across the requested levels. Keep unrelated details intact. When only adding a level, preserve LOD0.
5. **Build and look.** Run the commands below with the real asset stem. Check that the build succeeded before reading previous outputs. Open the PNG and compare all rows. For a problem, fix the source and repeat both commands. Follow [Visual review](#visual-review) for interactive inspection.
6. **Verify and report.** Run the [relevant checks](#verification). Report what changed, which levels and package were built, what you inspected and any unverified details. Keep generated models, packages and previews in ignored `output/`. Never hand-edit an export.

For example, to revise the barrel, run these commands in order.

```sh
uv run python assets/barrel.py
uv run python preview.py barrel
```

The first command publishes geometry-only GLBs and one required material ZIP. The second reads those files and writes `output/barrel.preview.png`. It does not rebuild the asset. The preview is for review only.

### Scope and conventions

- Author static poses only. Leave rigs, animation, physics, collision and runtime shaders outside this workflow.
- Keep `lib/` for general algorithms that work across subjects, such as mesh operations, noise, baking, validation and export. Put every named finish, its physical settings and pattern-specific logic in `surfaces/`. A new pattern should require no changes in `lib/`.
- Keep decisions specific to a model in its script. Share operations with a clear meaning across subjects. A sweep works for horns and beams. The placement of a particular dragon’s horns belongs in its script.
- Keep edits reproducible with stable input order and local seeded random generators. Avoid time, mutable global state and viewport dependencies. Recreate Blender data after each scene reset. Default builds run once. Judge a revision by appearance and the [build checks](#build-pipeline).

### Environment and examples

Install [uv](https://docs.astral.sh/uv/). Run commands from the repository root. `uv run` uses Python 3.13, `bpy==5.3.1`, NumPy and Pillow from [pyproject.toml](pyproject.toml) and [uv.lock](uv.lock). Use a platform with a [matching wheel](https://pypi.org/project/bpy/5.3.1/#files). Builds run headlessly. Import `bpy` before `bmesh` or `mathutils` to initialize the bundled modules.

| Read this asset | For this pattern | Levels |
| --- | --- | --- |
| [barrel.py](assets/barrel.py) | Short script, custom rings, per-face materials and profile fitting | 0, 4 |
| [hunters_hut.py](assets/hunters_hut.py) | Seeded variation, multiple roots, replacing detailed timber and thatch with simpler forms | 0, 2, 3, 4 |
| [woolly_mammoth.py](assets/woolly_mammoth.py) | Faceted surface sampling, curved sweeps and transforming a group of vertices | 0, 1, 2, 3, 4 |
| [jedi_knight.py](assets/jedi_knight.py) | Clothing lofts, fitted panels, emissive materials and a separate grip pivot | 0, 3, 4 |
| [saphira.py](assets/saphira.py) | Shared scale finish and translucent wing materials | 0, 2, 3, 4 |

## Runnable template

For a new asset, adapt this example as `assets/beacon.py`. The post starts at ground level. Its top ring locates the lens, so changing the height moves both pieces together. The steel uses a baked finish and the amber uses uniform values. Both go in the ZIP.

```python
from pathlib import Path
import sys

import bpy
import bmesh
from mathutils import Vector

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from lib.geometry import add_cylinder, add_ellipsoid, mesh_object
from lib.lod import export_lods
from lib.materials import pbr_material


def build_asset(level):
    detailed = level == 0
    materials = (
        pbr_material("Steel", "#576878", metallic=0.75, roughness=0.4, surface="iron"),
        pbr_material("Amber", "FF9138", emission_strength=2.0),
    )
    mesh = bmesh.new()
    try:
        _, rim = add_cylinder(
            mesh, (0, 0, 0), (0, 0, 0.8), 0.18, 0,
            end_radius=0.12, sides=24 if detailed else 8, smooth=True,
        )
        top = sum((v.co for v in rim), Vector((0, 0, 0))) / len(rim)
        add_ellipsoid(mesh, top, (0.10, 0.10, 0.15), 1,
                      subdivisions=3 if detailed else 2, smooth=True)
        mesh_object("Beacon", mesh, materials)
    finally:
        mesh.free()


if __name__ == "__main__":
    export_lods(Path(__file__), build_asset, levels=(0, 4))
```

After saving the script, run `uv run python assets/beacon.py` and then `uv run python preview.py beacon`. Expect `output/beacon_lod0.glb`, `output/beacon_lod4.glb`, `output/beacon.materials.zip` and `output/beacon.preview.png`. The script stem sets the output prefix. The object name sets the scene root. Keep both stable during revisions.

Define the builder at module scope and pass the function itself. Its name must resolve when the optional replay process loads the script with `run_path`. Put only the export call under the main guard. Avoid closures, lambdas and initialization that runs only under that guard. The pipeline ignores the builder’s return value and exports the active scene. Do not reset the scene or call the exporter inside the builder.

## LOD policy

**Budgets are ceilings for the entire exported scene.** Use the least geometry that preserves the silhouette and important details at the intended screen size. Leave unused budget available.

| Global level | Maximum triangles |
| --- | ---: |
| LOD0 | 100,000 |
| LOD1 | 33,000 |
| LOD2 | 10,000 |
| LOD3 | 3,300 |
| LOD4 | 1,000 |

- Always include 0. Choose strictly increasing, unique indices from 0–4. Use `(0,)` if simplification has no value. Skip redundant levels without renumbering them. `(0, 3, 4)` passes 0, 3 and 4 to the builder.
- Reduce section counts, angular samples, subdivisions, small parts and material complexity. Preserve landmarks, extremities and contact points. Replace a field of fine detail with larger forms. Avoid general-purpose decimation. Pass actual resolutions to helpers, keeping the level decision in the asset.
- Use one Blender unit per metre, right-handed Z-up source coordinates and radians. A grounded prop normally has its origin at the footprint centre on Z=0. Keep functional pivots for tools. Export converts to glTF Y-up.
- Preserve the same named scene roots, transforms and pivot for every level. Author static meshes only.

## Choose a helper

| If you know… | Use | Why |
| --- | --- | --- |
| Centre and full dimensions, or two ends and a rectangular section | `add_box` or `add_beam` | Choose the representation that follows your design measurements |
| Two endpoints, or a curved path with radii | `add_cylinder` or `add_tube` | A straight frustum needs only two rings |
| An outline and a thickness vector | `add_panel` | Gives the outline a back and closed edges |
| A centre and three semi-axes | `add_ellipsoid` | Good for rounded masses and joints |
| Horizontal elliptical sections with changing centres | `add_loft` | Useful for torsos, boots or tapered housings |
| A radial profile about one axis, or a closed circular tube | `add_lathe` or `add_torus` | A lathe can form sharp tips and steps |
| Custom sections or individual wall colours | `add_ring`, `bridge_rings`, `close_loft` | Control vertex correspondence and individual faces |
| A position along a profile or around a faceted section | `sample_profile`, `polygon_direction` | Place fitted details against the actual shape |
| A direction, a full pose, or a change to existing vertices | `align_axis`, `local_frame`, `transform_vertices` | Keep component geometry in a convenient local frame |
| Symmetry or a functional origin | `mirror_geometry`, `mesh_object(..., pivot=...)`, `set_pivot` | Preserve winding or world-space placement |

## Geometry

Public API of [lib/geometry.py](lib/geometry.py). Signatures show defaults. Arguments after `*` are keyword-only. Names beginning with `_` are implementation details. Use the public functions from asset scripts.

**Shared contract.** Supply a live, caller-owned BMesh. Constructors append in local coordinates and return live references. They do not weld separate parts. Use finite three-component sequences or `mathutils.Vector` for points and directions. Axes and hints must be nonzero. Dimensions and radii are positive unless a pole is explicitly allowed. Side counts are integers ≥ 3. Bevels can use a single segment. Use non-negative integer material slots, assigned in order by `mesh_object`. Optional cap and panel slots default to `material`.

Use clean outward winding, intentional flat or smooth shading and UVs for textured geometry. Check overlapping parts yourself. Primitive validation cannot detect every intersection. BMesh references expire when the mesh is freed. Finish edits before linking, since `mesh_object` copies the geometry.

### Solids and sweeps

`add_box(mesh, center, size, material, *, rotation=None, smooth=False)`

Full local XYZ dimensions. Rotate about the centre with a nonzero quaternion or a right-handed orthonormal 3×3 matrix. Returns eight vertices, lower four then upper four, each counterclockwise from local (−X, −Y) as seen from +Z. Smoothing affects all faces.

`add_beam(mesh, start, end, width, depth, material, *, up_hint=(0, 0, 1), roll=0.0, smooth=False)`

Distinct end-face centres define local Z. Width spans X and depth spans Y. Roll rotates around local Z after alignment. Returns `(start_ring, end_ring)` with four corners each. Uses box shading.

`add_cylinder(mesh, start, end, radius, material, *, end_radius=None, sides=16, start_material=None, end_material=None, phase=0.0, smooth=False)`

Capped straight sweep between distinct centres. Omit the second radius for a cylinder or supply a positive value for a frustum. Returns a list of two rings. For a true point use a lathe pole.

`add_tube(mesh, centers, radii, *, sides, material, start_material=None, end_material=None, phase=0.0, smooth=False)`

Supply at least two centres and one radius per centre. No consecutive duplicates or reversals. The frame follows the path by parallel transport, with interior tangents bisecting unit segments. Phase starts at the first frame’s +X. Returns one ring per centre in path order. Both sweep helpers smooth walls only and leave caps flat. Inspect tight bends for self-intersections.

`add_ellipsoid(mesh, center, radii, material, *, axis=(0, 0, 1), up_hint=(0, 1, 0), subdivisions=2, smooth=False)`

Scales an icosphere by three local semi-axes, with +Z along `axis`. Returns new vertices. Subdivisions start at 1 and each additional step quadruples the triangle count. The sampled surface may fall short of the ideal extrema.

`add_panel(mesh, outline, offset, material, *, back_material=None, side_material=None)`

Extrudes at least three distinct, approximately coplanar points. Supply a simple convex or concave loop in either winding without repeating the first point. The offset must cross the outline plane. Its projection along the extrusion must stay simple with no collapsed edges. Returns `(front, back)` in input order with flat faces.

### Bevels

`bevel_edges(mesh, edges, width, *, segments=1)` in [lib/geometry.py](lib/geometry.py) modifies the BMesh and returns a tuple of live bevel faces. Select distinct, nonzero, consistently wound manifold edges from that mesh. Width is the positive offset along adjoining faces in local metres. Blender clamps overlaps and inherits neighbouring material slots. Check boundaries between different slots. Use a positive integer segment count.

Call `bevel_edges(mesh, rim_edges, .005)` before laying out UVs. Re-select edges after the operation because it replaces topology. Start with one segment on manufactured highlights such as hoop rims. Increase only for a visible curve. Omit small bevels at distance and check the triangle budget.

### Profiles and topology

`add_loft(mesh, stations, sides, material, *, start_material=None, end_material=None, phase=0.0, smooth=False)`

Supply at least two `(z, cx, cy, rx, ry)` stations. Heights may increase or decrease monotonically with distinct endpoints. Equal adjacent heights allow nested radial steps. Keep those sections from crossing. Returns one XY ellipse ring per station in caller order, sampled from +X plus phase. Walls can be smooth, caps stay flat.

`add_lathe(mesh, profile, material, *, origin=(0, 0, 0), axis=(0, 0, 1), sides=24, phase=0.0, caps=True, smooth=False)`

Revolve at least two `(axial_position, radius)` pairs about the local frame’s +Z. Steps and axial turnbacks are allowed. Avoid identical neighbours, self-crossings and cap overlap. Only endpoints may have radius zero. Each pole returns a one-vertex section connected by a triangle fan. Other sections return rings, all in profile order. A capped profile must enclose volume. Set `caps=False` for an open surface. Smoothing leaves flat caps.

`add_torus(mesh, center, major_radius, minor_radius, material, *, axis=(0, 0, 1), major_segments=24, minor_segments=8, phase=0.0, smooth=False)`

The axis is normal to the ring. The major radius reaches the tube centreline and must exceed the positive tube radius. Phase rotates the major sweep. Returns one minor ring per major sample with both seams closed. Cost is `2 * major_segments * minor_segments` triangles.

`add_ring(mesh, angles, radii, z)`

Creates vertices only, centred on local XY origin at height `z`. Give at least three angle/radius pairs with distinct angles modulo one revolution. Angles run from +X towards +Y. Returns vertices in supplied order without a closing duplicate.

`bridge_rings(mesh, first, second)`

Supply disjoint equal-length loops of at least three valid vertices each. Match the starting seams and order both counterclockwise as seen from the destination looking back toward the start. Returns one wall quad per first-ring edge including the closing edge. No caps. Assign wall materials and shading on the returned faces.

`close_loft(mesh, rings, material, *, start_material=None, end_material=None, smooth=False)`

Connect at least two existing rings following the bridge convention. All rings must be mutually disjoint and equal in length. Returns `(start_cap, wall_rows, end_cap)`. Row `i` connects sections `i` and `i + 1`. Each row follows the first ring’s edges. Caps stay flat. Do not bridge the same faces twice.

For a stripe on one side, build custom rings and edit the returned faces while the mesh is live. This example assumes slots 0 and 1.

```python
from math import tau
from lib.geometry import add_ring, close_loft

angles = [tau * i / 8 for i in range(8)]
rings = [add_ring(mesh, angles, [r] * 8, z) for z, r in [(0, 0.3), (0.5, 0.2)]]
_, rows, cap = close_loft(mesh, rings, material=0, smooth=True)
rows[0][0].material_index = 1
cap.material_index = 1
```

### Sampling and object creation

`polygon_direction(heading, sides)`

Returns `(x, y)` along a unit polygon’s edge, periodically counterclockwise from +X. The fraction of the angular step linearly interpolates the two adjacent vertices. The resulting angle can differ slightly from the heading. Preserve the shorter length between corners when fitting details. For phased geometry account for the rotated frame.

`sample_profile(stations, at)`

Supply a sequence of equal-width rows with strictly increasing first coordinates and an in-range sample, endpoints included. Returns a tuple interpolating all remaining columns. For a radius use `(radius,) = sample_profile(profile, z)`. Repeated coordinates in stepped profiles require choosing the appropriate continuous segment first.

`mesh_object(name, source, materials, *, pivot=None, recalculate_normals=False)`

Copies a BMesh into a named mesh object linked to the active scene and returns the object. Pass materials in slot order. Provide a material for every exported primitive. The default object origin is zero. A supplied pivot is a world point. Use the optional normals pass for custom geometry that needs it. Keep primitive winding correct on its own. Free `source` in `finally`.

## Transforms

Public API of [lib/transforms.py](lib/transforms.py). Use `matrix @ vector`. A direction sets an axis, while a point includes translation.

`align_axis(direction, up_hint=(0, 0, 1))`

Returns a right-handed orthonormal 3×3 matrix. Local +Z follows the direction and +Y follows the projected hint. For near-parallel inputs the least aligned world axis wins, with ties in X, Y, Z order. For identity orientation with +Z forward pass `(0, 1, 0)` as the hint.

`local_frame(origin, forward, up_hint=(0, 0, 1))`

Returns the same orientation with translation as a rigid 4×4 local-to-parent matrix. Use `frame @ Vector((0, 0, d))` for a point `d` metres along the axis or `frame.inverted()` for the reverse mapping.

`transform_vertices(vertices, matrix)`

Apply a finite 3×3 or 4×4 matrix in place. Returns unique vertices in first-seen order, each transformed once. Only positions change. Moving a shared vertex affects its incident faces. For reflections use the next helper to correct winding.

`mirror_geometry(mesh, geometry, *, axis="X", offset=0.0, duplicate=True)`

Reflect across the plane X, Y or Z equal to `offset` using `2 * offset - coordinate`. Accepts vertices, edges and faces from this mesh. Faces include their edges and vertices, edges include vertices. **Pass faces to copy a solid.** Passing vertices alone copies only points. Returns `(vertices, edges, faces)` with reflected face winding corrected. Copies retain materials and smoothing without welding. In-place mode requires every incident edge and face of the affected vertices.

`set_pivot(obj, pivot)`

Move a static mesh origin to a world point while preserving world geometry, rotation and scale. Returns `None`. Ordinary object parenting is supported and shared mesh data is copied when needed. Set pivots before adding children. The helper rejects non-object parenting and singular transforms.

## Materials

[lib/materials.py](lib/materials.py) exposes one material constructor.

`pbr_material(name, color, *, metallic=0.0, roughness=0.7, emission_color=None, emission_strength=0.0, wear_color=None, opacity=1.0, double_sided=False, surface=None)`

Returns a new Blender Principled BSDF material. Pass six-digit sRGB hex strings with an optional `#`. The helper converts colours to linear RGB. Reuse the resulting material within the current build. Pass its slot number to geometry.

- Metallic, roughness and opacity must be finite in [0, 1]. Use higher roughness for matte surfaces. Opacity below 1 enables alpha blending. Inspect overlapping transparent surfaces in the viewer.
- Emission strength is finite and non-negative. Emission defaults to the base RGB. Set a separate emission colour for a differently coloured light. Bloom depends on the renderer.
- Optional `wear_color` is the six-digit sRGB colour exposed at full wear. Omit it on surfaces that should keep their base colour.
- Backfaces are culled by default. Use `double_sided=True` when both sides should render. Correct reversed faces at the source.

### Geometry and baking

- Leave `surface=None` for uniform materials. For spatial variation pass a finish name from `FINISHES` in [surfaces/__init__.py](surfaces/__init__.py). Examples include `"oak"` for cracked wood, `"reed"` for thatch, `"linen"` and `"trim"` for clothing, `"wool"` for fur and `"scales"` for plates. Materials can share a finish and use different base colours.
- Supply UV0 in local metres. The exporter box-projects faces whose UVs are all zero. If any corner has authored UVs, fill the entire face. For directional patterns, follow the grain as in [barrel.py](assets/barrel.py), the lapel as in [jedi_knight.py](assets/jedi_knight.py), or each lock as in [woolly_mammoth.py](assets/woolly_mammoth.py). Keep physical texture scale consistent across levels.
- To add a finish, write a deterministic function in [surfaces/recipes.py](surfaces/recipes.py) taking the tile side in pixels and returning three periodic square NumPy arrays in [0, 1] for height, sRGB tint and gloss. Register it in `FINISHES` with a stable key, for example `"oak": Finish(recipes.wood, tile_metres=.78, relief_metres=.003, normal_strength=.80, size=512)`. The default size is 256.
- [lib/baking.py](lib/baking.py) supplies `periodic_noise(rng, u, v, columns, rows)` for seamless value noise and `bake(name, finish)` for map generation. The package writer calls it once per used finish and receives map metadata and PNG bytes by role. Check tile seams, viewing distance and package size. Avoid embedding images in Blender materials or baking scene lighting.

## Surface detail

Use [lib/detail.py](lib/detail.py) for shape-dependent masks. Define repeating grain and scales in [surfaces/](surfaces/). The shared baker derives fine cavity shading from the height field. Leave lighting and shadows to the renderer.

`edge_wear(mesh, edges, distance, *, strength=1.0, min_angle=radians(35), variation=.35, seed=0)` returns a list of weights in BMesh vertex index order. Run on the final outward-wound mesh. Only selected convex edges above the angle threshold in radians seed wear. Sharper corners get more weight. Weight falls along connected edges, reaching zero within the positive local distance in metres. Strength caps the weight and variation randomly reduces it by up to that fraction, both in [0, 1]. Use a fixed integer seed.

`bake_detail(objects, distance, *, samples=12, strength=.5, bias=.0001, wear=None)` builds one world-space BVH for the supplied mesh objects. Pass all nearby parts together after final positioning, each with its own mesh data. The return value maps each object to raw accessibility in vertex order, from 0 (blocked) to 1 (open). Rays use a deterministic cosine hemisphere. Hits fade to zero influence at the maximum distance in metres. Use a positive integer sample count and a positive normal offset in metres smaller than the distance and the gaps being shaded. Strength in [0, 1] controls the stored darkening only. Optional `wear` maps objects to one [0, 1] weight per vertex. Omitted objects receive zero wear.

```python
from lib.detail import bake_detail, edge_wear
from lib.geometry import bevel_edges

# Inside a builder, with a finished iron rim and separate wood object.
bevel_edges(mesh, rim_edges, .005)
iron_edges = [e for e in mesh.edges if all(f.material_index == IRON for f in e.link_faces)]
weights = edge_wear(mesh, iron_edges, .011, strength=.7, variation=.6)
hoop = mesh_object("Hoop", mesh, materials)
bake_detail([wood, hoop], .065, samples=16, strength=.5, wear={hoop: weights})
```

- Choose handled edges and cut ends. Skip organic facets, seams and hidden edges. Set a wear colour only on receiving materials. Vertex interpolation can spread wear across a large face. Prefer existing support loops or omit wear at coarse levels.
- Start with a short range and low strength for fur and clothing. Inspect the underside of overhangs and the darkest joints alongside texture cavities. Increase samples for speckling. Compare all LODs before adding geometry.
- Blender stages two bytes in one exact point float. The GLB stores `_DETAIL` as a normalized unsigned-byte VEC4, four bytes per exported vertex. R is `1 - strength * (1 - accessibility)`, G is wear, B is zero and A is one. No colours are stored in this attribute.
- Both viewers temporarily convert these weights to vertex colour in memory. They mix base RGB toward the optional wear colour in linear space, multiply by R and retain the material textures and opacity. This approximates contact shading on base colour under all lights. Engines can ignore both masks and use the original material factors.

### Material package v1

- Author colours and uniform PBR values with `pbr_material`. Blender slots are temporary authoring data. All material data, including assignments, belongs exclusively in `<stem>.materials.zip`. Never export material keys, vertex colours, texture images or fallback materials in the final GLBs.
- Reuse stable, unique material names across LODs. Identical names must have identical definitions. Each mesh primitive must have a binding. A lower level can omit materials by omitting the corresponding geometry.
- [lib/package.py](lib/package.py) writes a stored ZIP with deterministic timestamps. Its UTF-8 `manifest.json` has `version: 1` and three tables.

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

## Build pipeline

### Asset entry point

`lib.lod.export_lods(script, build, *, levels=ALL_LEVELS, verify_repeat=False)` returns only the GLB paths in level order. It also publishes the required ZIP beside them. This is the normal asset export path. See [lib/lod.py](lib/lod.py) for `ALL_LEVELS`, `TRIANGLE_BUDGETS` and the checks below.

1. Resolve the script stem and validate level selection. Create a temporary staging directory inside `output/`.
2. For each level, reset to an empty metric scene, call `build(level)` and serialize the active scene as `<stem>_lod<N>.glb`. Each level starts fresh. Detach appearance, generate tangents and assemble a single material ZIP from the whole family.
3. Read the staged GLBs. Require a positive triangle count within each global budget. Compare each layout and bounds to LOD0. For every exported world axis, both minimum and maximum may deviate by at most `max(0.005 m, 0.03 × LOD0 span on that axis)`. glTF Y is vertical.
4. For a repeatability diagnostic, set `verify_repeat=True` to rebuild in a fresh process with a different hash seed and compare GLB and ZIP digests. Default builds skip this second bake. Always store the current geometry digest in the manifest to catch mismatched packages.
5. After validation, replace selected files individually and remove same-stem siblings for omitted levels 0–4. Other assets are unaffected. A staging or validation failure leaves previous exports in place. Check the process result before inspecting old files.
6. Review the summary of triangles, ceilings, package and GLB sizes and paths. A skipped row means the level was deliberately omitted.

### Lower-level helpers

Use these for pipeline maintenance, focused tests or diagnostics. Calling the serializer directly bypasses family validation and publication.

| Helper | Contract and use |
| --- | --- |
| [lib.export](lib/export.py) · `reset_scene()` | Loads empty factory settings and sets metric metres at scale 1. Clears current scene state. Returns `None`. Use in isolated headless work. |
| `write_glb(path)` | Writes the active scene to a `Path` as Y-up GLB with animation export disabled. Returns the detached palette and model binding record for the package. Raises on export failure. |
| [lib.glb](lib/glb.py) · `read_glb_json(glb, size)` | Pass a binary stream at byte zero and total byte size. Checks GLB 2 header and JSON chunk length, returns the parsed dictionary and leaves the stream at the BIN header. Useful for material tests. |
| `glb_stats(path)` | Pass a `Path`. Returns frozen `GLBStats(triangles, materials, bytes, bounds)`. Counts default-scene mesh instances. The final GLB material count must be zero. Read named materials from the ZIP. Bounds are world-space `(minimum_xyz, maximum_xyz)` in metres or `None` for empty geometry. |
| `layout_signature(path)` | For static assets compare named roots and transforms with LOD0. The second tuple element is empty for these models. |
| [lib/package.py](lib/package.py) · `write_package(path, parts)` | Map each GLB filename to the pair returned by `write_glb`. The writer checks shared names, bakes used finishes and writes the ZIP. |

The readers target this exporter’s GLBs. Matching bounds and root transforms cannot establish visual quality.

## Verification

For an asset edit, rebuild and preview the changed model. For a shared change, add or adapt behavioural tests, run the suite and rebuild and preview every affected model. For documentation-only edits, check the commands and examples you changed. The full build check is below.

```sh
uv run python -m unittest discover -s tests
uv run python assets/barrel.py
uv run python assets/hunters_hut.py
uv run python assets/woolly_mammoth.py
uv run python assets/jedi_knight.py
uv run python assets/saphira.py
```

- [Geometry tests](tests/test_geometry.py) check topology, dimensions, winding, references and invalid inputs on real BMeshes. Test winding before any normals pass.
- [Transform tests](tests/test_transforms.py) check frames, mirror selections and world-space pivot invariants. [Material tests](tests/test_materials.py) check shader inputs, geometry-only output, bindings, maps and independent appearance changes.
- [Detail tests](tests/test_detail.py) cover selected bevels, convex wear, contact shading and packed output.
- [LOD tests](tests/test_lod.py) exercise actual exports, selected levels, stale siblings, budget failures, pivots, material consistency and optional replay. Extend tests when changing these contracts.

### Visual review

Run `uv run python preview.py <stem>` after a successful build and inspect `output/<stem>.preview.png`. The script checks the GLB hashes, applies the ZIP in a temporary scene, then renders a row per level with Cycles. Each column uses one orthographic camera fitted to the finest selected level. The four columns show three-quarter, front, side and back views.

- For a larger comparison, use `uv run python preview.py barrel --levels 0 4 --size 640 --samples 8`. The defaults are all built levels, 384 pixels per square view and four samples per pixel. Each run replaces the previous sheet for that asset.
- Check the silhouette, ground contact, gaps, clipping, missing faces, UV seams, grain direction and transparency. Compare changes in triangle counts and package size. Inspect a small version of the sheet to judge what survives at a distance.
- For close-ups, transparency or viewer changes, open the local [index.html](index.html) with internet access. Drop one asset’s GLBs and matching ZIP together. Each selection replaces the previous set. Orbit and zoom, then change LOD without moving the camera. Lighting differs from Cycles. Report any views or checks you could not complete.

### README images

When refreshing the mammoth and barrel image, build both assets and use their LOD0 GLBs with the matching material ZIPs. Apply the packages with `preview.assemble(path, manifest, archive)` before importing the temporary GLBs into a single Blender scene. Keep display scaling, studio lights and the ground plane local to the render. Preserve the assets’ dimensions in source. Inspect the final JPEG at README width, save it as `docs/images/mammoth-and-barrel.jpg` and disclose the enlarged barrel in the caption. Check any published triangle counts against the builds.

### Troubleshooting and handoff

| Symptom | First thing to check |
| --- | --- |
| Replay fails to find the builder | Module-level function name, import path and main guard |
| Missing or stale material package | Rebuild and select the original GLB filenames and matching ZIP together. The viewer checks each file’s name and digest. |
| Preview looks out of date | Check the build exit code and rerun the preview command. It reads existing exports. |
| Pattern stretches or changes direction | Check every corner of UV0, local units and tile size across levels. |
| Optional replay differs | Unordered iteration, random seeds, mutable globals or unstable construction order |
| Bounds drift | Lost extremities, changed profile samples or a rotated polygon missing its former widest point |
| Layout mismatch | Root names, transforms and pivots |
| Over budget | Cost across all objects, angular resolution, repeated details and icosphere subdivisions |
| Missing or dark faces | Winding, collapsed sections, material slot order and backface culling |
| No LOD selector | Select multiple matching `_lod0.glb` through `_lod4.glb` siblings with their ZIP |

Review `git diff --check` and `git status --short`. Keep `output/`, virtual environments, bytecode and local caches out of Git. Update this guide when public signatures or workflow change. Keep the README focused on what people can build and how to try it.
