# 3D Assets as Code

Build static 3D models for games, simulations and renders. Each model is a Rust recipe you can edit yourself or change by describing what you see to a coding agent. Use the mesh directly in memory or export it to explore in your browser.

![A shaggy woolly mammoth with sweeping tusks, a teal bicycle, siu mai in a bamboo steamer, and an oak barrel with worn iron hoops](docs/images/asset-showcase.jpg)

*Studio render of the [woolly mammoth](src/assets/woolly_mammoth.rs), [bicycle](src/assets/bicycle.rs), [siu mai](src/assets/siumai.rs) and [barrel](src/assets/barrel.rs), built in Rust at their highest detail. For display, the mammoth is shown at 31% of its original size and the siu mai and steamer are enlarged 5.5×.*

## Try the barrel

Install [Rust with Cargo](https://rustup.rs/), clone or download this repository and run the following from its folder. Generation runs on the CPU without Blender, Python or an AI service.

```sh
cargo run --release --locked -- barrel
```

Open [index.html](index.html) from your local copy in a browser. Select these three files in `output/` and drop them onto the page together. Leave the ZIP closed.

- `barrel_lod0.glb`
- `barrel_lod4.glb`
- `barrel.materials.zip`

Drag to rotate and scroll to zoom. Switch between the two levels of detail (LODs) while watching the highlights on the iron rims. Now zoom out and see how much of the shape you can still recognize with a quarter of the triangles. The viewer loads its libraries online and reads the model files locally.

![The barrel from four matching angles. LOD0 has bevelled iron rims and 2,176 triangles. LOD4 has simpler rims and 544 triangles.](docs/images/barrel-lods.jpg)

*The same Rust exports at LOD0 (top) and LOD4 (bottom), rendered with [preview.js](preview.js). Lower LOD numbers give more detail for close views.*

## Start with what you can see

You don’t need a finished design in your head. Pick one thing you’d like to change and one thing you’d like to keep. For example, ask a coding agent to follow [AGENTS.md](AGENTS.md) and give it this note.

> Make the barrel wider in the middle. Keep the lid the same size and make the iron look worn where it sticks out.

To try the shape edit by hand, open [barrel.rs](src/assets/barrel.rs). In `BODY_PROFILE`, change `[0.450, 0.385]` to `[0.450, 0.420]` and rerun the barrel command. Drop the new files into the viewer to see the change. Each pair gives the height and radius in metres. The lid stays put because you changed only the middle row. The hoops sample the same profile as the staves. To finish the exercise, restore the radius to `0.385` and rebuild. The reference tests check the original diameter.

For a quick preview, run `cargo run --release --locked -- --no-ao barrel`. This skips the ambient occlusion (AO) rays that darken sheltered areas. Edge wear and texture detail stay in place. Omit the flag to restore contact shading.

## Where the detail comes from

The mammoth’s coat gets its outline from large locks of wool. A repeating texture draws fine hairs along each lock. The build measures how sheltered each point is to darken the gaps between locks.

| What you want to change | Where to look |
| --- | --- |
| One model’s proportions, pose or colours | [Asset recipes](src/assets/) |
| A shared finish like wool, oak or iron | [Surface recipes](pipeline/src/surfaces/mod.rs) |
| How shapes are built, shaded or exported | [Modelling and export helpers](pipeline/src/) |
| The underlying Blender-compatible mesh and math operations | [Blender subset](blender/README.md) |

## Explore the models

Run `cargo run --release --locked` to build the full collection. You can also pass several names, such as `cargo run --release --locked -- siumai hunters_hut`.

| Recipe name for Cargo | What to look for | LODs |
| --- | --- | --- |
| [barrel](src/assets/barrel.rs) | Cracked staves and worn iron rims | 0, 4 |
| [bicycle](src/assets/bicycle.rs) | Diamond frame, spoked gum-wall tires and single-speed chain drive | 0, 2, 3 |
| [hunters_hut](src/assets/hunters_hut.rs) | Timber joints and layered thatch | 0, 2, 3, 4 |
| [woolly_mammoth](src/assets/woolly_mammoth.rs) | Overlapping locks, wrinkled hide and curved tusks | 0, 1, 2, 3, 4 |
| [jedi_knight](src/assets/jedi_knight.rs) | Woven robes, stitched trim and a brass buckle | 0, 3, 4 |
| [saphira](src/assets/saphira.rs) | Sapphire scales and translucent wings | 0, 2, 3, 4 |
| [siumai](src/assets/siumai.rs) | Pleated dumplings and a bamboo steamer | 0, 2, 3 |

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

## Use the exported files

Each **GLB** contains one level’s geometry and optional wear and exposure values. One **materials ZIP** holds the colours, textures and material assignments shared across levels. Keep the original filenames and use files from the same build. The ZIP records each GLB’s name and checksum.

A standard GLB importer shows bare geometry. To display the finishes in your engine, apply the [material package](AGENTS.md#material-package-v1) as the [browser viewer](index.html) does. All models are static, with no skeletons or animations.

## Compatibility and testing

The Rust engine implements a [subset of Blender 5.3.1](blender/README.md) for static modelling. The compatibility notes cover limits on topology, options and numerical ordering. Run `cargo test --workspace --release --locked` to check the mesh operations, asset recipes and exporter.

The original project carries the [MIT notice](LICENSE). The Rust engine includes Blender translations under [GPL-2.0-or-later](blender/COPYING). See the [source and license notes](blender/README.md#source-and-license) before integrating it.
