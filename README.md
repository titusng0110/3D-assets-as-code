# 3D Assets as Code

Build static 3D models in Rust. Use them directly in a game or simulation, or export them to inspect in a browser. Generation runs headlessly, with no Blender installation, Python interpreter or GPU.

![A shaggy mammoth beside an oak barrel with worn iron hoops](docs/images/mammoth-and-barrel.jpg)

*Blender reference render of the [mammoth](src/assets/woolly_mammoth.rs) and [barrel](src/assets/barrel.rs) at their highest detail. The barrel is enlarged to show the grain.*

## Try the barrel

Install [Rust with Cargo](https://rustup.rs/). From this folder, run

```sh
cargo run --release --locked -- barrel
```

Open the local [index.html](index.html) in a browser. Drop these three files from `output/` onto the page together, leaving the ZIP closed.

- `barrel_lod0.glb`
- `barrel_lod4.glb`
- `barrel.materials.zip`

Drag to rotate and scroll to zoom. Switch between the two levels of detail (LODs). At 2,176 triangles you can see the bevels on the iron hoops. At 544 triangles the barrel keeps its outline. The viewer loads its libraries online and reads your models locally.

Run `cargo run --release --locked` to build the full collection. You can also pass several names, such as `cargo run --release --locked -- siumai hunters_hut`.

| Recipe | What to look for | LODs |
| --- | --- | --- |
| [barrel](src/assets/barrel.rs) | Cracked staves and worn iron rims | 0, 4 |
| [hunters_hut](src/assets/hunters_hut.rs) | Timber joints and layered thatch | 0, 2, 3, 4 |
| [woolly_mammoth](src/assets/woolly_mammoth.rs) | Overlapping locks, wrinkled hide and curved tusks | 0, 1, 2, 3, 4 |
| [jedi_knight](src/assets/jedi_knight.rs) | Woven robes, stitched trim and a brass buckle | 0, 3, 4 |
| [saphira](src/assets/saphira.rs) | Sapphire scales and translucent wings | 0, 2, 3, 4 |
| [siumai](src/assets/siumai.rs) | Pleated dumplings and a bamboo steamer | 0, 2, 3 |

## Make it yours

Start with what you can see. Edit the script yourself or open this repository in a coding agent and give it a note like this.

> Make the barrel wider in the middle. Keep the lid the same size and make the iron look worn where it sticks out.

The barrel recipe describes its shape as a series of heights and radii. Change the middle radius in `BODY_PROFILE` from `0.385` to `0.420`, then rebuild. The hoops follow the curve. Git lets you review the change and undo it.

Shape and surface work together. The mammoth’s coat gets its outline from large locks of wool. A [repeating texture](pipeline/src/surfaces/mod.rs) draws individual hairs along each lock. The build measures how sheltered each point is to darken the gaps between locks.

For faster previews, run `cargo run --release --locked -- --no-ao barrel`. This skips the ambient occlusion (AO) rays that darken sheltered areas. Edge wear and texture detail stay in place. Omit the flag to restore contact shading.

## Use a model in Rust

Add `static_assets` as a path dependency pointing to this checkout. Each recipe returns an owned asset in memory. You can generate independent assets on worker threads.

```rust
use static_assets::assets::barrel;

fn main() -> Result<(), String> {
    let asset = barrel::create(4)?;
    let mesh = &asset.objects[0].data;
    println!("{} triangles", mesh.loop_triangles.len());
    Ok(())
}
```

To skip AO for one build, call `barrel::create(static_assets::BuildOptions { lod: 4, bake_ao: false })?`.

Positions are in metres with Z up. Apply each object’s `matrix_world()` for world coordinates. Read the triangle’s corner indices for UVs and shading, and its polygon index for the material slot. Materials refer to finishes by name. The [pipeline](pipeline/src/lib.rs) provides the texture baker if you need the pixels.

For file-based workflows, each GLB holds one level’s geometry and optional wear and exposure values. The ZIP holds the colours, material assignments and textures for every level. A conventional GLB importer shows bare geometry. See the [package format](AGENTS.md#material-package-v1) for applying the ZIP.

## Port status

The six recipes run natively. The [Blender API subset](blender/README.md) targets 5.3.1 and has known limits on topology, options and numerical ordering. Run `cargo test --workspace --release --locked` for native tests. The original Python recipes remain available for [reference comparisons](AGENTS.md#verification). They are independent of the Rust runtime.

The original project carries the [MIT notice](LICENSE). The Rust engine includes Blender translations under [GPL-2.0-or-later](blender/COPYING). See the [source and license notes](blender/README.md#source-and-license) before integrating it.
