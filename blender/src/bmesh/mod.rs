mod extended;
pub mod geometry;
pub mod ops;
pub mod types;
pub mod utils;
pub fn new() -> types::BMesh {
    types::BMesh::default()
}
mod cleanup;
mod extrude;
mod fill;
mod organic;
mod primitives;
mod subdivision;
