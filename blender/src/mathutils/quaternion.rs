// SPDX-FileCopyrightText: 2001-2002 NaN Holding BV. All rights reserved.
// SPDX-License-Identifier: GPL-2.0-or-later
//! Quaternion conventions and slerp weights from Blender math_rotation_c.cc
//! at 6dba84d904e6.
use glam::{Mat3, Quat, Vec3};
pub trait QuaternionExt: Sized {
    fn copy(&self) -> Self;
    fn normalized(self) -> Self;
    fn inverted(self) -> Self;
    fn conjugated(self) -> Self;
    fn to_matrix(self) -> Mat3;
    fn rotation_difference(self, other: Self) -> Self;
}
impl QuaternionExt for Quat {
    fn copy(&self) -> Self {
        *self
    }
    fn normalized(self) -> Self {
        if self.length_squared() == 0.0 {
            Self::from_xyzw(1.0, 0.0, 0.0, 0.0)
        } else {
            self.normalize()
        }
    }
    fn inverted(self) -> Self {
        let n = self.length_squared();
        if n == 0.0 {
            self
        } else {
            self.conjugate() * (1.0 / n)
        }
    }
    fn conjugated(self) -> Self {
        self.conjugate()
    }
    fn to_matrix(self) -> Mat3 {
        let [x, y, z, w] = self.to_array();
        Mat3::from_cols(
            Vec3::new(
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y + w * z),
                2.0 * (x * z - w * y),
            ),
            Vec3::new(
                2.0 * (x * y - w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z + w * x),
            ),
            Vec3::new(
                2.0 * (x * z + w * y),
                2.0 * (y * z - w * x),
                1.0 - 2.0 * (x * x + y * y),
            ),
        )
    }
    fn rotation_difference(self, other: Self) -> Self {
        self.inverted() * other
    }
}

use super::{Matrix, Vector};
use std::ops::{Index, IndexMut, Mul};

/// Blender component order is W, X, Y, Z, including indexed access.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quaternion {
    pub w: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
impl Quaternion {
    pub fn new([w, x, y, z]: [f32; 4]) -> Self {
        Self { w, x, y, z }
    }
    pub fn copy(self) -> Self {
        self
    }
    pub fn normalize(&mut self) {
        *self = self.normalized()
    }
    pub fn normalized(self) -> Self {
        Quat::from(self).normalized().into()
    }
    pub fn inverted(self) -> Self {
        Quat::from(self).inverted().into()
    }
    pub fn conjugated(self) -> Self {
        Quat::from(self).conjugate().into()
    }
    pub fn to_matrix(self) -> Matrix {
        Matrix::M3(Quat::from(self).to_matrix())
    }
    pub fn rotation_difference(self, other: Self) -> Self {
        self.inverted() * other
    }
    pub fn slerp(self, other: Self, factor: f32) -> Result<Self, String> {
        if !(0.0..=1.0).contains(&factor) {
            return Err("interpolation factor must be in [0, 1]".into());
        }
        let a = Quat::from(self);
        let b = Quat::from(other);
        let dot = a.dot(b);
        let a = if dot < 0.0 { -a } else { a };
        let (u, v) = if dot.abs() < 1.0 - 1e-4 {
            let angle = dot.abs().acos();
            (
                ((1.0 - factor) * angle).sin() / angle.sin(),
                (factor * angle).sin() / angle.sin(),
            )
        } else {
            (1.0 - factor, factor)
        };
        Ok((a * u + b * v).into())
    }
}
impl From<Quat> for Quaternion {
    fn from(q: Quat) -> Self {
        Self::new([q.w, q.x, q.y, q.z])
    }
}
impl From<Quaternion> for Quat {
    fn from(q: Quaternion) -> Self {
        Self::from_xyzw(q.x, q.y, q.z, q.w)
    }
}
impl Default for Quaternion {
    fn default() -> Self {
        Quat::IDENTITY.into()
    }
}
impl Index<usize> for Quaternion {
    type Output = f32;
    fn index(&self, i: usize) -> &f32 {
        [&self.w, &self.x, &self.y, &self.z][i]
    }
}
impl IndexMut<usize> for Quaternion {
    fn index_mut(&mut self, i: usize) -> &mut f32 {
        match i {
            0 => &mut self.w,
            1 => &mut self.x,
            2 => &mut self.y,
            3 => &mut self.z,
            _ => panic!("quaternion component out of range"),
        }
    }
}
impl Mul for Quaternion {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        (Quat::from(self) * Quat::from(b)).into()
    }
}
impl Mul<Vec3> for Quaternion {
    type Output = Vec3;
    fn mul(self, v: Vec3) -> Vec3 {
        let q = Quat::from(self);
        let p = q * Quat::from_xyzw(v.x, v.y, v.z, 0.) * q.conjugate();
        Vec3::new(p.x, p.y, p.z)
    }
}
impl Mul<Vector> for Quaternion {
    type Output = Vector;
    fn mul(self, v: Vector) -> Vector {
        (self * Vec3::from(v)).into()
    }
}
