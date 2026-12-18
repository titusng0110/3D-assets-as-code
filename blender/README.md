# Static Blender subset

`blender` is the lowest layer of the workspace. It depends on Rust libraries for vector storage, constrained triangulation and tangent generation. It has no knowledge of the asset recipes or their exporter. Run `cargo test -p blender` to test this layer alone.

## Public API

- [bmesh](src/bmesh/mod.rs) exposes [elements and sequences](src/bmesh/types.rs), [operators](src/bmesh/ops.rs), [utilities](src/bmesh/utils.rs) and [point containment](src/bmesh/geometry.rs).
- [mathutils](src/mathutils/mod.rs) provides vectors, matrices, quaternions, geometric queries and BVH acceleration. Quaternion constructors take WXYZ. The mesh buffers use native `glam` vectors, matrices and quaternions. Use `.into()` to convert wrappers. Matrix products act on column vectors.
- [bpy::types](src/bpy/types.rs) contains owned static mesh, object and material data. The runtime has no dependency graph, edit mode, node evaluator or modifier stack.

Use Rust struct defaults for omitted operator arguments. Results expose named fields. Fallible operations return `Result<T, String>`. Check errors before using a modified mesh. Multi-step edits are not transactions. Work on a copy when a failed edit must leave the input unchanged.

```rust
use blender::bmesh::{self, ops};
use glam::Vec3;

fn main() -> blender::Result<()> {
    let mut bm = bmesh::new();
    let corners = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y]
        .map(|p| bm.verts.new(p));
    let face = bm.faces_mut().new(&corners)?;
    bm.normal_update();
    let inset = ops::inset_region(&mut bm, ops::InsetRegionArgs {
        faces: vec![face],
        thickness: 0.05,
        use_boundary: true,
        depth: 0.02,
        ..Default::default()
    })?;
    assert_eq!(inset.faces.len(), 4);
    Ok(())
}
```

Element handles are local to one mesh. Use `.id` for a stable slot and `.index` for the dense position after `index_update()`. Indexing a sequence uses a handle. Iteration skips removed elements. New elements start with index −1. Mutations affecting multiple sequences borrow the owner through `faces_mut()`, `edges_mut()` or `verts_mut()`. Check `contains(id)` before using a stored handle. Discard handles after clearing the mesh. Loop UV coordinates are indexed by layer, independently at each corner.

Set authored normals through `Mesh::normals_split_custom_set` or `Mesh::normals_split_custom_set_from_vertices`. Read the result from `corner_normals`. Like Blender, the mesh stores two signed 16-bit angle factors per corner in `custom_normals`. The reference frame follows the edges of the smooth faces meeting at that vertex. Scaling, editing positions and reversing winding rebuild the frame, so even corners of the same triangle can respond differently. Expect small rounding differences from the input directions.

## Frozen BMesh operators

These 68 functions make up the complete `bmesh::ops` set. The rest of the public Blender subset is also frozen. Compose these operations in recipes or reusable `pipeline` helpers. See the [agent guide](../AGENTS.md#adding-shared-helpers) for where to put new modelling logic.

| Task | Operators |
| --- | --- |
| Primitives | `create_vert`, `create_circle`, `create_cone`, `create_cube`, `create_grid`, `create_icosphere`, `create_quadsphere`, `create_uvsphere` |
| Transforms and symmetry | `translate`, `rotate`, `scale`, `transform`, `mirror`, `symmetrize` |
| Copy and orientation | `duplicate`, `reverse_faces`, `recalc_face_normals` |
| Extrusion and thickness | `extrude_face_region`, `extrude_discrete_faces`, `extrude_edge_only`, `extrude_vert_indiv`, `solidify` |
| Bevels and insets | `bevel`, `inset_region`, `inset_individual` |
| Cutting and connections | `bisect_plane`, `bisect_edges`, `split`, `split_edges`, `connect_verts`, `connect_vert_pair`, `connect_verts_concave`, `connect_verts_nonplanar` |
| Bridging and filling | `bridge_loops`, `edgeloop_fill`, `holes_fill`, `triangle_fill`, `grid_fill`, `triangulate`, `beautify_fill`, `poke` |
| Subdivision | `subdivide_edges`, `subdivide_edgering`, `unsubdivide` |
| Welding and cleanup | `find_doubles`, `remove_doubles`, `weld_verts`, `pointmerge`, `delete`, `collapse`, `dissolve_degenerate`, `dissolve_edges`, `dissolve_faces`, `dissolve_verts`, `dissolve_limit`, `join_triangles` |
| Shaping and smoothing | `smooth_vert`, `smooth_laplacian_vert`, `planar_faces`, `flatten`, `circularize`, `relax_edge_loops`, `space_edge_loops_evenly` |
| Other topology | `convex_hull`, `spin`, `wireframe`, `region_extend`, `offset_edgeloops` |

## Compatibility boundaries

The Rust regression tests check selected results recorded from Blender. Other inputs may differ.

| Area | Current boundaries |
| --- | --- |
| Math and spatial queries | Square matrices of dimension 2–4. CDT supports triangle modes 0–2. Ties, nearly coincident constraints, order of equal hits and alternate triangulation diagonals can differ. |
| BMesh | Stable Rust slots differ from Python wrapper identities and lookup indices. Loops carry UVs. Arbitrary Blender custom-data propagation, selection history, shape keys and multiresolution layers are outside the implemented data model. |
| Bevel | Circular edge offsets on supported rails, isolated edges and box corners. Intersecting offsets, overlap clamping and general junction profiles are unsupported. |
| Edit operations | Region insets and solidify have planar restrictions. Split destinations, offset endpoints, bridge paths, fill contours, UV handling and subdivision strategies have operator-specific limits. Subdivision is linear. |
| Cleanup and organic operations | Limited dissolve, competing triangle joins, constrained selections and smoothing have restricted modes. UV sphere pole order is deterministic and can differ from Blender. |
| Additional topology | Convex hull accepts noncoplanar loose points. Spin extrudes vertices and edges or duplicates geometry. Wireframe accepts convex untextured faces. Edge-loop offsets support nonbranching strips. |
| Mesh processing | Static corner normals and MikkTSpace tangents. Mesh validation detects invalid buffers and does not reproduce Blender’s full repair procedure. Object queries use local coordinates. |
| Modifiers | Modifier evaluation and the modifier stack are outside the frozen subset. |

## Source and license

The reference is [Blender 5.3.1 at 6dba84d904e6](https://github.com/blender/blender/tree/6dba84d904e6). Rust translations include work by the Blender Authors and NaN Holding BV. File headers retain applicable copyright and SPDX notices. See the [GPL text](./COPYING). The original MIT notice at the repository root remains in place for the pre-existing code. The combined engine includes GPL-covered code.

Reference areas include Blender’s `source/blender/bmesh/operators`, `blenkernel/intern/mesh_normals.cc`, `blenlib`, and `python/mathutils`. The Rust implementation also uses `glam`, `spade` and `bevy_mikktspace`. See the manifests and workspace lockfile for dependencies and versions.
