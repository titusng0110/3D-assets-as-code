use blender::Result;
use pipeline::{Asset, export::export_lods};
use static_assets::assets::*;
use std::{env, path::Path};

type Recipe = (&'static str, &'static [u8], fn(u8) -> Result<Asset>);
const ASSETS: &[Recipe] = &[
    ("barrel", &[0, 4], barrel::create),
    ("hunters_hut", &[0, 2, 3, 4], hunters_hut::create),
    ("jedi_knight", &[0, 3, 4], jedi_knight::create),
    ("saphira", &[0, 2, 3, 4], saphira::create),
    ("siumai", &[0, 2, 3], siumai::create),
    ("woolly_mammoth", &[0, 1, 2, 3, 4], woolly_mammoth::create),
];
fn main() -> Result<()> {
    let names: Vec<_> = env::args().skip(1).collect();
    for name in &names {
        if !ASSETS.iter().any(|r| r.0 == name) {
            return Err(format!("Unknown asset {name}"));
        }
    }
    let mut failed = false;
    for &(name, levels, create) in ASSETS {
        if !names.is_empty() && !names.iter().any(|s| s == name) {
            continue;
        }
        match export_lods(Path::new("output"), name, levels, create) {
            Ok(stats) => {
                for (lod, s) in levels.iter().zip(stats) {
                    println!(
                        "{name} LOD{lod} {} triangles, {} bytes",
                        s.triangles, s.bytes
                    )
                }
            }
            Err(e) => {
                eprintln!("{name}: {e}");
                failed = true
            }
        }
    }
    if failed {
        return Err("some exports failed".into());
    }
    Ok(())
}
