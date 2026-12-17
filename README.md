# 3D Assets as Code

Make static 3D models by describing what you want to a coding agent or by editing Python yourself. Open the result in a browser, turn it around, and decide what to change next.

![A shaggy woolly mammoth facing a wooden barrel with iron hoops](docs/images/mammoth-and-barrel.jpg)

*[Woolly mammoth](assets/woolly_mammoth.py) · 17,360 triangles &nbsp; | &nbsp; [Oak barrel](assets/barrel.py) · 1,984 triangles. Both rendered at LOD0, with the barrel enlarged to show the grain.*

Say you like the shape of Saphira, the dragon in this repo. You might ask for just one change.

> Her scales look too glossy. Give her a deeper sapphire blue, but keep the wings translucent.

A coding agent following [AGENTS.md](AGENTS.md) edits [Saphira’s Python script](assets/saphira.py), rebuilds the model and checks the result. You can review the change in Git, undo it, or try another version. You don’t need to learn Blender’s interface. You can also build every example without an AI service.

## Try the barrel

1. Download or clone this repository and install [uv](https://docs.astral.sh/uv/).
2. Open a terminal in the repository folder and run the command below. On the first run, uv sets up Python 3.13, Blender’s Python module, NumPy and Pillow. Blender runs in the background.

   ```sh
   uv run python assets/barrel.py
   ```

3. Open the local [index.html](index.html) file in your browser. The viewer loads its libraries from the internet and reads your models locally.
4. In the `output/` folder, select these **three files together** and drop them onto the viewer. Leave the ZIP closed.

   - `barrel_lod0.glb`
   - `barrel_lod4.glb`
   - `barrel.materials.zip`

Drag to rotate and scroll to zoom. Switch between **LOD0** and **LOD4** while looking at the iron hoops. The bevels disappear on the simpler model, but the hoops still fit the barrel. Each LOD is a *level of detail*. Use the detailed version up close and the simpler one at a distance.

### Compare the models without a browser

After the build, run `uv run python preview.py barrel`. Open `output/barrel.preview.png` to see both levels from the same four angles. The [preview script](preview.py) uses the files you already built. Run it again after each change to refresh the picture.

## Make a change

Open the repository in your coding agent and try this prompt.

> Read AGENTS.md. Make the barrel wider in the middle, keep the lid the same size and darken the oak. Rebuild it and check both levels.

To try it by hand, open [barrel.py](assets/barrel.py). In `BODY_PROFILE`, change the middle radius from `0.385` to `0.420`. Run the same command again, then drop the three rebuilt files into the viewer. The hoops follow the curve because the script calculates their size from the wood profile.

## Explore the examples

Run `uv run python assets/saphira.py`, or substitute any script below. Each example uses geometry for the outline and textures for finer detail. On the mammoth, for instance, the large locks of wool give the coat its shape. The individual hairs are drawn into a texture that follows each lock.

| Script | What to look for | Available LODs |
| --- | --- | --- |
| [barrel.py](assets/barrel.py) | Cracked oak and worn iron hoops | 0, 4 |
| [hunters_hut.py](assets/hunters_hut.py) | Bundles of reeds running down the slope of the roof | 0, 2, 3, 4 |
| [woolly_mammoth.py](assets/woolly_mammoth.py) | Shaggy fur, wrinkled hide and curled tusks | 0, 1, 2, 3, 4 |
| [jedi_knight.py](assets/jedi_knight.py) | Woven cloth, a stitched lapel and leather cuffs | 0, 3, 4 |
| [saphira.py](assets/saphira.py) | Raised scales along the back and translucent wings | 0, 2, 3, 4 |

## Why does each model come with a ZIP?

Each **GLB** holds the shape of one level. The **materials ZIP** holds all the colours, surface settings and textures for every level of that model. The levels share one set of textures, so you only need to keep one ZIP per model.

The viewer needs at least one GLB and the matching ZIP from the same build. Each selection replaces the previous one. If you see a package mismatch, rebuild the asset and reopen the files together with their original names.

Other 3D viewers and game engines can open the bare geometry. To display the full model, an importer needs to read this project’s [material format](AGENTS.md#material-package-v1). The [browser viewer](index.html) shows how to apply it.

## Build your own

Ask your agent to follow [AGENTS.md](AGENTS.md), or start with its [runnable example](AGENTS.md#runnable-template). Keep the Python source in Git. You can regenerate everything in `output/` from it.

[MIT License](LICENSE)
