//! Standalone Z-up vector math, geometric predicates and spatial queries.
//!
//! Blender-facing values use `Vector::new([x,y,z])` and
//! `Quaternion::new([w,x,y,z])`. Use `.into()` at a mesh or query
//! boundary for the corresponding glam vector or quaternion. This also
//! handles conversion back to Blender component order. The helper
//! algorithms use native storage and the extension traits directly.
//!
//! ```
//! use blender::{bmesh, mathutils::{Vector, Quaternion, Matrix}};
//! let point=Vector::new([1.,2.,3.]);
//! let turn=Quaternion::new([1.,0.,0.,0.]);
//! let matrix=Matrix::Translation(point.into());
//! let mut mesh=bmesh::new();
//! mesh.verts.new((matrix * (turn * point)).into());
//! ```
//!
//! Limits: square matrices of dimension 2–4, CDT modes 0–2 with
//! provenance, disjoint simple contours for tessellation. Equal-cost triangulations,
//! hit ties and equal-size box positions can differ from Blender's ordering.
pub mod bvhtree;
mod cdt;
pub mod geometry;
pub mod matrix;
mod packing;
pub mod quaternion;
mod scanfill;
mod triangulation;
pub mod vector;
pub use matrix::Matrix;
pub use quaternion::{Quaternion, QuaternionExt};
pub use vector::{Vector, VectorExt};
#[cfg(test)]
mod tests;
