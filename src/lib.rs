//! Static procedural assets. Every recipe returns owned, local-space mesh and
//! material data. There is no shared scene or file I/O on the generation path.
//!
//! ```
//! use static_assets::assets::barrel;
//! let asset = barrel::create(4)?;
//! let mesh = &asset.objects[0].data;
//! assert_eq!(mesh.loop_triangles.len(), 544);
//! assert_eq!(mesh.detail.len(), mesh.vertices.len());
//! # Ok::<(), String>(())
//! ```
pub mod assets;

/// Per-build controls. Passing a bare LOD to a recipe enables ambient occlusion.
#[derive(Clone, Copy, Debug)]
pub struct BuildOptions {
    pub lod: u8,
    pub bake_ao: bool,
}

impl From<u8> for BuildOptions {
    fn from(lod: u8) -> Self {
        Self { lod, bake_ao: true }
    }
}
