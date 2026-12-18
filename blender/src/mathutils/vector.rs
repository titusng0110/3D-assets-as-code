// SPDX-FileCopyrightText: 2001-2002 NaN Holding BV. All rights reserved.
// SPDX-FileCopyrightText: 2023 Blender Authors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Includes track rotation from Blender math_rotation_c.cc and mathutils_Vector.cc (6dba84d904e6).
use super::quaternion::{Quaternion, QuaternionExt};
use glam::{Quat, Vec2, Vec3, Vec4};
use std::ops::{Add, Deref, DerefMut, Div, Mul, Neg, Sub};
pub trait VectorExt: Sized {
    fn copy(&self) -> Self;
    fn angle(self, other: Self) -> Result<f32, String>;
    fn normalized(self) -> Self;
    fn negate(&mut self);
    fn project(self, other: Self) -> Self;
    fn orthogonal(self) -> Self;
    fn rotation_difference(self, other: Self) -> Quat;
    fn to_track_quat(self, track: char, up: char) -> Quat;
}
impl VectorExt for Vec3 {
    fn copy(&self) -> Self {
        *self
    }
    fn angle(self, other: Self) -> Result<f32, String> {
        if self == Vec3::ZERO || other == Vec3::ZERO {
            return Err("zero-length vectors have no angle".into());
        }
        Ok(self.cross(other).length().atan2(self.dot(other)))
    }
    fn normalized(self) -> Self {
        self.normalize_or_zero()
    }
    fn negate(&mut self) {
        *self = -*self;
    }
    fn project(self, other: Self) -> Self {
        other * (self.dot(other) / other.length_squared())
    }
    fn orthogonal(self) -> Self {
        let a = self.abs();
        if a.x > a.y && a.x > a.z {
            Vec3::new(-self.y - self.z, self.x, self.x)
        } else if a.y > a.z {
            Vec3::new(self.y, -self.x - self.z, self.y)
        } else {
            Vec3::new(self.z, self.z, -self.x - self.y)
        }
    }
    fn rotation_difference(self, other: Self) -> Quat {
        let a = self.normalized();
        let b = other.normalized();
        let axis = a.cross(b);
        if axis.length_squared() > f32::EPSILON * f32::EPSILON {
            Quat::from_axis_angle(axis.normalize(), axis.length().atan2(a.dot(b)))
        } else if a.dot(b) < 0.0 {
            Quat::from_axis_angle(a.orthogonal().normalize(), std::f32::consts::PI)
        } else {
            Quat::IDENTITY
        }
    }
    fn to_track_quat(self, track: char, up: char) -> Quat {
        let i = match track {
            'X' => 0,
            'Y' => 1,
            'Z' => 2,
            _ => panic!("invalid track axis"),
        };
        track_quat(self, i, up, false).expect("invalid up axis")
    }
}

// vec_to_quat from Blender, with the reversed input direction used by Python.
fn track_quat(v: Vec3, i: usize, up: char, negative: bool) -> Result<Quat, String> {
    let j = match up {
        'X' => 0,
        'Y' => 1,
        'Z' => 2,
        _ => return Err("invalid up axis".into()),
    };
    if i == j && !negative {
        return Err("track and up cannot be the same".into());
    }
    let len = v.length();
    if len == 0.0 {
        return Ok(Quat::IDENTITY);
    }
    let mut axis = match i {
        0 => Vec3::new(0., -v.z, v.y),
        1 => Vec3::new(v.z, 0., -v.x),
        _ => Vec3::new(-v.y, v.x, 0.),
    };
    if axis.abs().element_sum() < 1e-4 {
        axis[(i + 1) % 3] = 1.0;
    }
    let half_angle = 0.5 * (v[i] / len).clamp(-1., 1.).acos();
    let (s, c) = half_angle.sin_cos();
    let turn = Quat::from_vec4((axis.normalize() * s).extend(c));
    if i == j {
        return Ok(turn);
    }
    let fp = turn.to_matrix().z_axis;
    let angle = 0.5
        * match (i, j) {
            (0, 1) => fp.z.atan2(fp.y),
            (0, 2) => -fp.y.atan2(fp.z),
            (1, 0) => -fp.z.atan2(fp.x),
            (1, 2) => fp.x.atan2(fp.z),
            (2, 0) => (-fp.y).atan2(-fp.x),
            (2, 1) => -(-fp.x).atan2(-fp.y),
            _ => unreachable!(),
        };
    let (s, c) = angle.sin_cos();
    Ok(Quat::from_vec4((v * (s / len)).extend(c)) * turn)
}

/// A fixed-dimension Blender vector. Array length selects the storage type.
/// Use `.into()` to pass a vector to an API that consumes a native glam value.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Vector<V = Vec3>(V);
#[doc(hidden)]
pub trait Components {
    type Storage;
}
impl Vector {
    pub fn new<const N: usize>(values: [f32; N]) -> Vector<<[f32; N] as Components>::Storage>
    where
        [f32; N]: Components,
        <[f32; N] as Components>::Storage: From<[f32; N]>,
    {
        Vector(values.into())
    }

    pub fn cross(self, other: Self) -> Self {
        Self(self.0.cross(other.0))
    }
    pub fn orthogonal(self) -> Self {
        Self(self.0.orthogonal())
    }
    pub fn rotation_difference(self, other: Self) -> Quaternion {
        self.0.rotation_difference(other.0).into()
    }
    pub fn to_track_quat(self, track: &str, up: char) -> Result<Quaternion, String> {
        let (i, negative) = match track {
            "X" => (0, false),
            "Y" => (1, false),
            "Z" => (2, false),
            "-X" => (0, true),
            "-Y" => (1, true),
            "-Z" => (2, true),
            _ => return Err("invalid track axis".into()),
        };
        track_quat(if negative { -self.0 } else { self.0 }, i, up, negative).map(Into::into)
    }
}
impl Vector<Vec2> {
    pub fn cross(self, other: Self) -> f32 {
        self.0.perp_dot(other.0)
    }
    pub fn orthogonal(self) -> Self {
        Self(self.0.perp())
    }
}
impl Vector<Vec4> {
    pub fn rotation_difference(self, other: Self) -> Quaternion {
        self.truncate().rotation_difference(other.truncate()).into()
    }
}

impl<V> Deref for Vector<V> {
    type Target = V;
    fn deref(&self) -> &V {
        &self.0
    }
}
impl<V> DerefMut for Vector<V> {
    fn deref_mut(&mut self) -> &mut V {
        &mut self.0
    }
}
impl<V: Add<Output = V>> Add for Vector<V> {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0)
    }
}
impl<V: Sub<Output = V>> Sub for Vector<V> {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.0)
    }
}
impl<V: Mul<f32, Output = V>> Mul<f32> for Vector<V> {
    type Output = Self;
    fn mul(self, b: f32) -> Self {
        Self(self.0 * b)
    }
}
impl<V: Mul<f32, Output = V>> Mul<Vector<V>> for f32 {
    type Output = Vector<V>;
    fn mul(self, b: Vector<V>) -> Vector<V> {
        b * self
    }
}
impl<V: Div<f32, Output = V>> Div<f32> for Vector<V> {
    type Output = Self;
    fn div(self, b: f32) -> Self {
        Self(self.0 / b)
    }
}
impl<V: Neg<Output = V>> Neg for Vector<V> {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0)
    }
}

macro_rules! vector_methods {
    ($v:ty,$n:literal,$unit:expr,$reflect:expr) => {
        impl Components for [f32; $n] {
            type Storage = $v;
        }
        impl From<$v> for Vector<$v> {
            fn from(v: $v) -> Self {
                Self(v)
            }
        }
        impl From<Vector<$v>> for $v {
            fn from(v: Vector<$v>) -> Self {
                v.0
            }
        }
        impl From<[f32; $n]> for Vector<$v> {
            fn from(v: [f32; $n]) -> Self {
                Self(v.into())
            }
        }
        impl Vector<$v> {
            pub fn copy(self) -> Self {
                self
            }
            pub fn dot(self, other: Self) -> f32 {
                self.0.dot(other.0)
            }
            pub fn angle(self, other: Self) -> Result<f32, String> {
                let a = self
                    .0
                    .try_normalize()
                    .ok_or("angle with zero-length vector")?;
                let b = other
                    .0
                    .try_normalize()
                    .ok_or("angle with zero-length vector")?;
                if a.dot(b) >= 0.0 {
                    Ok(2.0 * ((a - b).length() * 0.5).min(1.0).asin())
                } else {
                    Ok(std::f32::consts::PI - 2.0 * ((a + b).length() * 0.5).min(1.0).asin())
                }
            }
            pub fn lerp(self, other: Self, factor: f32) -> Self {
                Self(self.0.lerp(other.0, factor))
            }
            pub fn normalize(&mut self) {
                self.0 = ($unit)(self.0);
            }
            pub fn normalized(mut self) -> Self {
                self.normalize();
                self
            }
            pub fn negate(&mut self) {
                self.0 = -self.0
            }
            pub fn reflect(self, mirror: Self) -> Self {
                Self(($reflect)(self.0, mirror.0))
            }
            pub fn project(self, other: Self) -> Self {
                other * (self.dot(other) / other.length_squared())
            }
        }
    };
}
vector_methods!(Vec2, 2, Vec2::normalize_or_zero, |v: Vec2, n: Vec2| {
    let n = n.normalize_or_zero();
    v - 2.0 * v.dot(n) * n
});
vector_methods!(Vec3, 3, Vec3::normalize_or_zero, |v: Vec3, n: Vec3| {
    let n = n.normalize_or_zero();
    v - 2.0 * v.dot(n) * n
});
vector_methods!(
    Vec4,
    4,
    |v: Vec4| v.truncate().normalize_or_zero().extend(v.w),
    |v: Vec4, n: Vec4| {
        let n = n.truncate().normalize_or_zero();
        let p = v.truncate();
        (p - 2.0 * p.dot(n) * n).extend(0.)
    }
);
