#![doc = include_str!("../README.md")]
#![allow(non_snake_case)]
pub type Result<T> = std::result::Result<T, String>;
pub mod bmesh;
pub mod bpy;
pub mod mathutils;
