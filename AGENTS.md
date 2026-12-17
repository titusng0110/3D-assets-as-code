# Working on 3D Assets as Code

Use this guide from the repository root. It applies to new assets, natural-language revisions and shared library changes. [README.md](README.md) introduces the project to users.

[Workflow](#workflow) · [Runnable template](#runnable-template) · [LOD policy](#lod-policy) · [Choose a helper](#choose-a-helper) · [Geometry](#geometry) · [Transforms](#transforms) · [Materials](#materials) · [Build pipeline](#build-pipeline) · [Verification](#verification)

## Design principles

- **Python is the source of truth.** Keep each model in one runnable `assets/<name>.py`. A GLB is disposable build output. Express revisions in source so the next build reproduces them.
- **Assets own artistic choices.** Keep scale, silhouettes, poses, palettes, random variation, feature placement and resolution in the asset. Share proportions across all levels. For example, the barrel samples the wood profile at each hoop height instead of maintaining separate hoop radii.
- **Share operations across subjects.** A sweep works for timber, tusks and cables. The arrangement of a mammoth’s fur belongs in its script. Inspect `lib/` and existing callers first. Promote a helper when it has clear geometric semantics independent of the asset.
- **Compose ordinary functions on native Blender data.** Retain the returned BMesh references for fitting details, editing faces or assigning weights. Avoid hidden scene state, global registries and new modelling frameworks. Prefer explicit parameters and direct data operations.
- **Make repeat builds predictable.** Keep inputs in code, iterate in stable order and use local `random.Random(seed)` instances with explicit seeds. Avoid hash-based ordering, time, global random state and dependencies on the current viewport. Recreate Blender data inside the builder after every reset.
- **Change only what the request calls for.** Preserve unrelated work, output names, scale, pivot and artistic choices. Apply design revisions across the family. When adding lower levels, preserve LOD0. For an authorized breaking refactor, migrate callers and tests and remove obsolete helpers. Repeatability compares two builds of the current source. An intentional edit can change earlier hashes.

## Workflow

1. **Inspect.** Run `git status --short`. Read the target script, related helpers and relevant tests, including untracked work. For a revision, identify the dimensions, named roots, materials, pivots and levels to preserve. Build the original first if a comparison would help.
2. **Plan the silhouette.** Decide the footprint, orientation, contact points, real dimensions and expected viewing distance. Sketch the main forms as profiles or paths. Separate objects when they need distinct pivots or identities. Keep other details together when practical.
3. **Build the source.** Start from the template below. Define shared proportions once. Construct the large forms before details, assign purposeful material slots, then link every intended object to the active scene. Keep references valid until you finish editing each BMesh.
4. **Choose useful levels.** Use the [LOD policy](#lod-policy). Vary sampling and detail inside the same builder. Keep the same assembly, contact points and root transforms.
5. **Generate and inspect.** Run `uv run python assets/<name>.py` with the real filename. Review the printed table and inspect the exported family from matching cameras. Correct problems in source and repeat.
6. **Verify and report.** Follow [Verification](#verification). State what changed, which levels were built, what passed and any checks you could not complete. Leave generated files and caches out of Git.

### Environment and examples

Install [uv](https://docs.astral.sh/uv/). Run commands from the repository root. `uv run` uses Python 3.13 and `bpy==5.3.1` from [pyproject.toml](pyproject.toml) and [uv.lock](uv.lock). Use a platform with a [matching wheel](https://pypi.org/project/bpy/5.3.1/#files). Builds run headlessly. Import `bpy` before `bmesh` or `mathutils` to initialize the bundled modules.

| Read this asset | For this pattern | Levels |
| --- | --- | --- |
| [barrel.py](assets/barrel.py) | Short script, custom rings, per-face materials and profile fitting | 0, 4 |
| [hunters_hut.py](assets/hunters_hut.py) | Seeded variation, multiple roots, replacing detailed timber and thatch with simpler forms | 0, 2, 3, 4 |
| [woolly_mammoth.py](assets/woolly_mammoth.py) | Faceted surface sampling, curved sweeps and transforming a group of vertices | 0, 1, 2, 3, 4 |
| [jedi_knight.py](assets/jedi_knight.py) | Clothing lofts, fitted panels, emissive materials and a separate grip pivot | 0, 3, 4 |

## Runnable template

For a new asset, adapt this example as `assets/beacon.py`. The post starts at ground level. Its top ring locates the lens, so changing the height moves both pieces together. The two resolutions sample the same outer dimensions.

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
        pbr_material("Steel", "#576878", metallic=0.75, roughness=0.4),
        pbr_material("Amber", "FF9138", emission_strength=2.0),
    )
    mesh = bmesh.new()
    try:
        _, rim = add_cylinder(
            mesh, (0, 0, 0), (0, 0, 0.8), 0.18, 0,
            end_radius=0.10, sides=24 if detailed else 8, smooth=True,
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

Run `uv run python assets/beacon.py` after saving that script. Expect `output/beacon_lod0.glb` and `output/beacon_lod4.glb`. The script stem sets the output prefix. The object name sets the scene root. Keep both stable during revisions.

Define the builder at module scope and pass the function itself. Its name must resolve when the replay process loads the script with `run_path`. Put only the export call under the main guard. Avoid closures, lambdas and initialization that runs only under that guard. The pipeline ignores the builder’s return value and exports the active scene. Do not reset the scene or call the exporter inside the builder.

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
- Use one Blender unit per metre, right-handed Z-up source coordinates and radians. A grounded prop normally has its origin at the footprint centre on Z=0. Use functional pivots for tools or moving parts. Export converts to glTF Y-up.
- Preserve the same named scene roots, transforms and pivot for every level. Keep any skeleton, joint order, rest transforms and inverse bind matrices consistent. Adapt skin weights to simplified geometry and inspect deformation if applicable. The current exporter disables animation clips.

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

**Shared contract.** Supply a live, caller-owned BMesh. Constructors append in local coordinates and return live references. They do not weld separate parts. Use finite three-component sequences or `mathutils.Vector` for points and directions. Axes and hints must be nonzero. Dimensions and radii are positive unless a pole is explicitly allowed. Side and segment counts are integers ≥ 3. Use non-negative integer material slots, assigned in order by `mesh_object`. Optional cap and panel slots default to `material`.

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

Copies a BMesh into a named mesh object linked to the active scene and returns the object. Pass materials in slot order. With an empty palette only slot 0 is allowed. The default object origin is zero. A supplied pivot is a world point. Use the optional normals pass for custom geometry that needs it. Keep primitive winding correct on its own. Free `source` in `finally`.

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

Move a static mesh origin to a world point while preserving world geometry, rotation and scale. Returns `None`. Ordinary object parenting is supported and shared mesh data is copied when needed. Set pivots before adding children, animation, constraints, modifiers or shape keys. The helper rejects those cases, non-object parenting and singular transforms.

## Materials

[lib/materials.py](lib/materials.py) exposes one material constructor.

`pbr_material(name, color, *, metallic=0.0, roughness=0.7, emission_color=None, emission_strength=0.0, opacity=1.0, double_sided=False)`

Returns a new Blender Principled BSDF material. Pass six-digit sRGB hex strings with an optional `#`. The helper converts colours to linear RGB. Reuse the resulting material within the current build. Pass its slot number to geometry.

- Metallic, roughness and opacity must be finite in [0, 1]. Use higher roughness for matte surfaces. Opacity below 1 enables alpha blending. Inspect overlapping transparent surfaces in the viewer.
- Emission strength is finite and non-negative. Emission defaults to the base RGB. Set a separate emission colour for a differently coloured light. Bloom depends on the renderer.
- Backfaces are culled by default. Use `double_sided=True` when both sides should render. Correct reversed faces at the source.

## Build pipeline

### Asset entry point

`lib.lod.export_lods(script, build, *, levels=ALL_LEVELS)` returns a tuple of published `Path` objects in level order. This is the normal asset export path. See [lib/lod.py](lib/lod.py) for `ALL_LEVELS`, `TRIANGLE_BUDGETS` and the checks below.

1. Resolve the script stem and validate level selection. Create a temporary staging directory inside `output/`.
2. For each level, reset to an empty metric scene, call `build(level)` and serialize the active scene as `<stem>_lod<N>.glb`. Each level starts fresh.
3. Read the staged GLBs. Require a positive triangle count within each global budget. Compare each layout and bounds to LOD0. For every exported world axis, both minimum and maximum may deviate by at most `max(0.005 m, 0.03 × LOD0 span on that axis)`. glTF Y is vertical.
4. Launch the same Python executable in a fresh process from the repository root via `-m lib.lod`. The replay uses `PYTHONHASHSEED=179`, or `6451` when the parent already uses `179`. It loads the builder by name and regenerates the selected files. Every pair of SHA-256 digests must match.
5. Only after validation and replay succeed, replace selected files individually and remove same-stem siblings for omitted levels 0–4. Other assets are unaffected. A staging or validation failure leaves previous exports in place. Check the process result before inspecting old files.
6. Review the summary of triangles, ceilings, material counts, bytes, repeat results and paths. A skipped row means the level was deliberately omitted.

### Lower-level helpers

Use these for pipeline maintenance, focused tests or diagnostics. Calling the serializer directly bypasses family validation and publication.

| Helper | Contract and use |
| --- | --- |
| [lib.export](lib/export.py) · `reset_scene()` | Loads empty factory settings and sets metric metres at scale 1. Clears current scene state. Returns `None`. Use in isolated headless work. |
| `write_glb(path)` | Writes the active scene to a `Path` as Y-up GLB with animation export disabled. Returns `None` and raises on export failure. |
| [lib.glb](lib/glb.py) · `read_glb_json(glb, size)` | Pass a binary stream at byte zero and total byte size. Checks GLB 2 header and JSON chunk length, returns the parsed dictionary and leaves the stream at the BIN header. Useful for material tests. |
| `glb_stats(path)` | Pass a `Path`. Returns frozen `GLBStats(triangles, materials, bytes, bounds)`. Counts default-scene mesh instances and document materials. Bounds are world-space `(minimum_xyz, maximum_xyz)` in metres or `None` for empty geometry. |
| `layout_signature(path)` | Pass a `Path`. Returns `(roots, skins)` containing sorted named root paths and transforms plus a frozen set of skin signatures. Each records the optional skeleton path, ordered joint paths and transforms, and inverse bind values. Matrix values are rounded to six decimals. |

These readers target the Blender GLBs produced here. They do not perform comprehensive glTF validation, evaluate animation or verify skin weights. Matching layouts and bounds cannot establish visual quality.

## Verification

For a shared change, add or adapt behavioural tests and run the suite. Rebuild all affected assets. For a full repository check run these commands from the root.

```sh
uv run python -m unittest discover -s tests
uv run python assets/barrel.py
uv run python assets/hunters_hut.py
uv run python assets/woolly_mammoth.py
uv run python assets/jedi_knight.py
```

- [Geometry tests](tests/test_geometry.py) check topology, dimensions, winding, references and invalid inputs on real BMeshes. Test winding before any normals pass.
- [Transform tests](tests/test_transforms.py) check frames, mirror selections and world-space pivot invariants. [Material tests](tests/test_materials.py) check both shader inputs and serialized properties.
- [LOD tests](tests/test_lod.py) exercise actual exports, selected levels, stale siblings, budget failures, hash-seed dependence, pivots, joints and inverse binds. Extend tests when changing these contracts.

### Visual review

Open the local [index.html](index.html). It fetches the viewer library from a CDN and reads local files. Select or drop all the newly generated levels for **one asset at a time**. Wait for each load, orbit by dragging and scroll to zoom. Switch levels with the selector to retain the camera. Reload the page before comparing a family whose membership changed, because the viewer merges successive selections for the same stem.

Inspect front, side, back and three-quarter views at near and distant scales. Check silhouette changes, ground contact, material boundaries, shading, gaps, clipping and missing faces. Check functional pivots in Blender or through transforms if the viewer cannot demonstrate them. If the viewer is unavailable, compare renders of the exported files from matched cameras. Report any unverified checks.

### Troubleshooting and handoff

| Symptom | First thing to check |
| --- | --- |
| Replay fails to find the builder | Module-level function name, import path and main guard |
| Hash mismatch | Unordered iteration, random seeds, mutable globals or unstable construction order |
| Bounds drift | Lost extremities, changed profile samples or a rotated polygon missing its former widest point |
| Layout mismatch | Root names, transforms, pivots, skeleton paths, joint order and bind matrices |
| Over budget | Cost across all objects, angular resolution, repeated details and icosphere subdivisions |
| Missing or dark faces | Winding, collapsed sections, material slot order and backface culling |
| No LOD selector | Select multiple matching `_lod0.glb` through `_lod4.glb` siblings together |

Review `git diff --check` and `git status --short`. Keep `output/`, virtual environments, bytecode and local caches out of Git. Update this guide when public signatures or workflow change. Keep the README focused on what people can build and how to try it.
