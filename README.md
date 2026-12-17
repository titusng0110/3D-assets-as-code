# 3D Assets as Code

Build game models from Python scripts. Each script describes a model in metres, from the curve of a barrel stave to the way a mammoth’s fur follows its body. Blender runs in the background and writes **GLB** files, the binary form of glTF, for use in a viewer or game engine.

The interesting part is what happens when you change your mind. In [the barrel script](assets/barrel.py), a short table called `BODY_PROFILE` describes the radius of the wood at different heights. The iron hoops look up the radius where they sit. Change the curve, rebuild, and the hoops follow the wood. The change fits in a Git diff.

## Try it with the barrel

Install [uv](https://docs.astral.sh/uv/) and run this from the repository root.

```sh
uv run python assets/barrel.py
```

On first use, uv sets up Python 3.13 and the locked dependencies, including [Blender’s Python module](https://pypi.org/project/bpy/5.3.1/#files). You can leave the Blender desktop app closed. The pinned wheels support Apple Silicon macOS 13+, Linux x86-64 with glibc 2.28+, and Windows x86-64 or ARM64.

Open the local [index.html](index.html) in a browser. Drop `output/barrel_lod0.glb` and `output/barrel_lod4.glb` onto the page **together**, or select both with **Open GLB**. Drag to orbit, scroll to zoom, then switch levels. The camera stays put so you can see which details disappear. The viewer reads your GLBs locally and fetches Google’s model viewer from a CDN, so it needs an internet connection.

For a first edit, change the `Oak` colour in `build_barrel`, run the command again and reopen the files. You can also ask a coding agent to make the change in words.

> Give the barrel dark walnut staves and weathered brass hoops. Keep its size, pivot and two levels of detail. Rebuild both and compare them from the same angle.

The agent edits the same Python you would. The build runs without an AI service.

## Why generate several versions?

A close-up mammoth needs a layered coat. Across a valley, the curve of its back, trunk and tusks matters more. Each script chooses which details to keep at each **level of detail** (LOD). LOD0 is the most detailed version. Higher numbers use simpler geometry, and a simple asset can skip levels.

| Model and source | What to look for | Levels | Triangles, finest → coarsest |
| --- | --- | --- | ---: |
| [Barrel](assets/barrel.py) | Recessed lid, staves and fitted hoops | 0, 4 | 1,984 → 544 |
| [Hunter’s hut](assets/hunters_hut.py) | Individual reeds give way to broad roof panels | 0, 2, 3, 4 | 11,692 → 562 |
| [Woolly mammoth](assets/woolly_mammoth.py) | Fur thins out while the tusks and trunk keep their shape | 0–4 | 58,712 → 592 |
| [Jedi knight](assets/jedi_knight.py) | A two-handed guard and a separate emissive blade with a grip pivot | 0, 3, 4 | 3,550 → 988 |

Build the other examples the same way.

```sh
uv run python assets/hunters_hut.py
uv run python assets/woolly_mammoth.py
uv run python assets/jedi_knight.py
```

Each level is a separate file in `output/`. Choose one for your scene or set up distance-based switching in your engine. The current exporter produces static poses and omits animation clips.

## What the build checks

The scripts share [geometry and material helpers](lib/). Each run builds a fresh scene per level, checks the exported triangle count, dimensions, root transforms and any skeletons, then rebuilds in a second Python process. Matching SHA-256 hashes mean the two runs produced identical files. The build publishes the family after these checks pass.

Git tracks the recipes and dependency lockfile. Generated models and local caches stay out of Git. To run the test suite, use `uv run python -m unittest discover -s tests`.

## Make your own

Start with [AGENTS.md](AGENTS.md) for a runnable asset template, a guide to choosing geometry helpers, the full public API and the build and review workflow. The same guide gives coding agents the conventions for working in this repository.

[MIT License](LICENSE)
