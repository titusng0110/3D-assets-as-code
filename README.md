# 3D Assets as Code

Build static 3D models for games, simulations and renders. Each model starts as a Python script. You can edit it yourself or describe a change to a coding agent, then turn the result around in your browser.

![A shaggy mammoth with curved ivory tusks facing an oak barrel with worn iron hoops](docs/images/mammoth-and-barrel.jpg)

*Rendered in Blender from the [mammoth](assets/woolly_mammoth.py) and [barrel](assets/barrel.py) at their highest detail. The barrel is enlarged for the picture so you can see the grain and the wear on the hoops.*

## Start with what you can see

You don’t need a finished design in your head. Open an example, see what catches your eye and give your coding agent a note like this.

> Make the barrel wider in the middle. Keep the lid the same size and make the iron look worn where it sticks out.

The barrel script describes its shape as a series of heights and radii. The hoops follow that curve, so widening the middle also moves the iron into place. You can review the edit in Git, try a different shape or undo it.

Blender runs in the background. You can build every example without an AI service or opening Blender’s interface.

## Try the barrel

Install [uv](https://docs.astral.sh/uv/), download or clone this repository and run these commands from its folder.

```sh
uv run python assets/barrel.py
uv run python preview.py barrel
```

The first command sets up the dependencies and builds the model. The second renders a comparison sheet to `output/barrel.preview.png`. Open the PNG to see the same barrel from four angles at two levels of detail.

To look around the model yourself, open the local [index.html](index.html) in a browser. Select these three files together in `output/` and drop them onto the page. Leave the ZIP closed.

- `barrel_lod0.glb`
- `barrel_lod4.glb`
- `barrel.materials.zip`

Drag to rotate and scroll to zoom. Switch from **LOD0** (2,176 triangles) to **LOD4** (544 triangles). Watch the rounded edges of the hoops as you switch, then zoom out to see how little difference they make at a distance. The viewer loads its libraries over the internet and reads the model files locally.

## Where the detail comes from

The mammoth’s coat shows how the pieces fit together. Large locks of wool give the animal its shaggy outline. A repeating texture draws the fine hairs along each lock. The build also measures how sheltered each point is, giving the gaps between overlapping locks a little extra darkness.

| If you want to change… | Look in |
| --- | --- |
| The shape, pose or colour of one model | [assets/](assets/) |
| A shared finish like wool, oak or iron | [surfaces/](surfaces/) |
| How models are built, shaded and exported | [lib/](lib/) |

For example, change the middle radius in `BODY_PROFILE` in [barrel.py](assets/barrel.py) from `0.385` to `0.420` and rerun the commands above. To work with a coding agent, open this repository in the agent and ask it to follow [AGENTS.md](AGENTS.md) when making your change.

## Explore the models

Use the script name in the build command and the name without `.py` in the preview command. Each level of detail (LOD) is a separate mesh. Lower numbers give you more detail for close views.

| Model | What to look for | LODs |
| --- | --- | --- |
| [Oak barrel](assets/barrel.py) | Cracked staves and worn iron rims | 0, 4 |
| [Hunter’s hut](assets/hunters_hut.py) | Timber joints and layered thatch | 0, 2, 3, 4 |
| [Woolly mammoth](assets/woolly_mammoth.py) | Overlapping locks, wrinkled hide and curved tusks | 0, 1, 2, 3, 4 |
| [Jedi knight](assets/jedi_knight.py) | Woven robes, stitched trim and a brass buckle | 0, 3, 4 |
| [Saphira](assets/saphira.py) | Raised sapphire scales and translucent wings | 0, 2, 3, 4 |

## Using the models in another project

Each **GLB** contains one level’s geometry and optional wear and exposure values. One **materials ZIP** contains the colours, textures and material assignments shared by all levels. Keep the ZIP with the GLBs from the same build.

A standard GLB importer will show the bare mesh. To see the finishes in your engine, your importer needs to apply the [material package](AGENTS.md#material-package-v1). The [browser viewer](index.html) and [Python preview](preview.py) show how. All models are static, with no skeletons or animations.

[MIT License](LICENSE)
