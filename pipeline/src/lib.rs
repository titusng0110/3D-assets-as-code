//! Geometry and material helpers shared by static asset recipes.
//!
//! ```
//! use pipeline::prelude::*;
//! let mut bm = bmesh::new();
//! add_box(&mut bm, Vec3::Z * 0.5, Vec3::ONE, 0, Mat3::IDENTITY, false)?;
//! let material = pbr_material("Oak", "996633", MaterialArgs {
//!     surface: Some("oak"), ..Default::default()
//! })?;
//! let block = mesh_object("Block", &mut bm, &[material], None, false)?;
//! assert_eq!(block.data.loop_triangles.len(), 12);
//! # Ok::<(), String>(())
//! ```
pub mod baking;
pub mod detail;
pub mod export;
pub mod geometry;
pub mod materials;
pub mod random;
pub mod surfaces;
pub mod transforms;

/// Imports used by the self-contained asset recipes.
pub mod prelude {
    pub use crate::{Asset, detail::*, geometry::*, materials::*, random::Random, transforms::*};
    pub use blender::{Result, bmesh, bmesh::types::*, bpy::types::*};
    pub use glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
}
/// A family member. Each object has its own transform, pivot and material slots.
#[derive(Default, Debug, Clone)]
pub struct Asset {
    pub objects: Vec<blender::bpy::types::Object>,
}
