# Static asset workflow

Work from the repository root. Check `git status --short` and preserve local edits.

## Build, inspect, repeat

Use [preview.js](preview.js) for agent snapshots. Humans can orbit the same exports in [index.html](index.html). Preview setup once per checkout requires Node 20+ and `npm ci`. It uses installed Chrome or Playwright Chromium. If neither is available, run `npx playwright-core install chromium`. Rust generation needs only Cargo.

1. Read the recipe and identify what should change and what should stay fixed. For revisions, build and save a baseline JPEG before editing.
2. Edit the source. Run both commands below with the asset name in place of `barrel`.
3. **Open `output/barrel.preview.jpg` and inspect it.** Compare the four views across LODs. Check silhouette, ground contact, clipping, seams, shading and material direction. Fix the source, rebuild and inspect again.
4. Finish with all levels and default AO. Report what changed, triangle counts, checks run and anything you couldn’t verify.

```sh
cargo run --release --locked -- barrel && node preview.js barrel
```

The preview reads the existing GLBs and matching ZIP. Each successful run replaces the JPEG. Never judge a failed run by an old file. For quick iterations use `cargo run --release --locked -- --no-ao barrel` and `node preview.js barrel --levels 0 --size 256`. Keep `output/` out of Git.

## Frozen Blender API

**Never expand the Blender subset.** Treat `blender/` as read-only during asset work. Use the [68 BMesh operators](blender/README.md#frozen-bmesh-operators) and existing types, utilities and math. No new operators, aliases, methods, options or modifiers. Compose existing operations or construct topology directly. Maintenance may fix existing behaviour without widening the API.

## Adding shared helpers

Use [pipeline](pipeline/src/lib.rs) for reusable algorithms. Add a tested helper when the current task reveals an operation useful across unrelated future assets, even on its first use. A path sweep can serve pipes and tusks. Keep a particular tusk’s curve, dimensions and resolution in its recipe.

## Recipes

- Follow [barrel.rs](src/assets/barrel.rs). Each `src/assets/<name>.rs` exposes one `create` returning an owned `Asset` without file I/O. Register new recipes in [mod.rs](src/assets/mod.rs) and [main.rs](src/main.rs). Use deterministic order and local seeds.
- Model in metres, right-handed Z up. Keep root names, transforms, pivots and contact points consistent. Start with LOD0 and skip redundant levels. Combined triangle ceilings for LOD0–4 are 100,000 / 33,000 / 10,000 / 3,300 / 1,000.
- Model the silhouette. Put repeating detail in [surfaces](pipeline/src/surfaces/mod.rs). Finish topology before UVs and edge wear. Bake occlusion after positioning all parts and forward `bake_ao`.

## Material package v1

[Export](pipeline/src/export.rs) writes geometry-only GLBs and one `<asset>.materials.zip`. Keep all materials, textures and assignments in the ZIP. Manifest `models` binds primitives to material names and verifies GLB filenames and SHA-256 digests. Keep material definitions consistent across levels. Optional `_DETAIL` stores accessibility in R and wear in G. Keep the exporter and viewer in sync.

## Verification

Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --release --locked` for Rust changes. Rebuild and preview every model affected by shared changes. Check `git diff --check` before handing off.
