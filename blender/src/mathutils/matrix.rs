//! Square, column-vector transforms. Input row slices follow Blender's row indexing.
use super::quaternion::{Quaternion, QuaternionExt};
use glam::{Mat2, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use std::ops::Mul;

/// A native vector, Blender vector, or an X/Y/Z label.
pub trait RotationAxis {
    const LABEL: bool = false;
    fn axis(self) -> Result<Option<Vec3>, String>;
}
impl RotationAxis for Option<Vec3> {
    fn axis(self) -> Result<Option<Vec3>, String> {
        Ok(self)
    }
}
impl RotationAxis for Vec3 {
    fn axis(self) -> Result<Option<Vec3>, String> {
        Ok(Some(self))
    }
}
impl RotationAxis for Vector {
    fn axis(self) -> Result<Option<Vec3>, String> {
        Ok(Some(self.into()))
    }
}
impl RotationAxis for char {
    const LABEL: bool = true;
    fn axis(self) -> Result<Option<Vec3>, String> {
        match self {
            'X' => Ok(Some(Vec3::X)),
            'Y' => Ok(Some(Vec3::Y)),
            'Z' => Ok(Some(Vec3::Z)),
            _ => Err("expected an X, Y or Z rotation axis".into()),
        }
    }
}
impl RotationAxis for &str {
    const LABEL: bool = true;
    fn axis(self) -> Result<Option<Vec3>, String> {
        if self.len() != 1 {
            return Err("invalid rotation axis".into());
        }
        (self.as_bytes()[0] as char).axis()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Matrix {
    M2(Mat2),
    M3(Mat3),
    M4(Mat4),
}
impl Default for Matrix {
    fn default() -> Self {
        Self::M4(Mat4::IDENTITY)
    }
}

#[allow(non_snake_case)]
impl Matrix {
    pub fn new(rows: &[&[f32]]) -> Result<Self, String> {
        if rows.iter().any(|r| r.len() != rows.len()) {
            return Err("only square matrices are supported".into());
        }
        Ok(match rows.len() {
            2 => Self::M2(
                Mat2::from_cols(Vec2::from_slice(rows[0]), Vec2::from_slice(rows[1])).transpose(),
            ),
            3 => Self::M3(
                Mat3::from_cols(
                    Vec3::from_slice(rows[0]),
                    Vec3::from_slice(rows[1]),
                    Vec3::from_slice(rows[2]),
                )
                .transpose(),
            ),
            4 => Self::M4(
                Mat4::from_cols(
                    Vec4::from_slice(rows[0]),
                    Vec4::from_slice(rows[1]),
                    Vec4::from_slice(rows[2]),
                    Vec4::from_slice(rows[3]),
                )
                .transpose(),
            ),
            _ => return Err("matrix size must be 2, 3 or 4".into()),
        })
    }
    pub fn Identity(size: usize) -> Result<Self, String> {
        match size {
            2 => Ok(Self::M2(Mat2::IDENTITY)),
            3 => Ok(Self::M3(Mat3::IDENTITY)),
            4 => Ok(Self::M4(Mat4::IDENTITY)),
            _ => Err("matrix size must be 2, 3 or 4".into()),
        }
    }
    pub fn Diagonal(vector: &[f32]) -> Result<Self, String> {
        Ok(match vector.len() {
            2 => Self::M2(Mat2::from_diagonal(Vec2::from_slice(vector))),
            3 => Self::M3(Mat3::from_diagonal(Vec3::from_slice(vector))),
            4 => Self::M4(Mat4::from_diagonal(Vec4::from_slice(vector))),
            _ => return Err("matrix size must be 2, 3 or 4".into()),
        })
    }
    pub fn Translation(vector: Vec3) -> Self {
        Self::M4(Mat4::from_translation(vector))
    }
    /// The axis may be omitted (None) for 2x2 rotations.
    pub fn Rotation<A: RotationAxis>(angle: f32, size: usize, axis: A) -> Result<Self, String> {
        if !angle.is_finite() {
            return Err("expected a finite angle in radians".into());
        }
        let axis = axis.axis()?;
        if size == 2 {
            if axis.is_some() && !A::LABEL {
                return Err("2D rotation cannot use an arbitrary axis".into());
            }
            return Ok(Self::M2(Mat2::from_angle(angle)));
        }
        if !matches!(size, 3 | 4) {
            return Err("matrix size must be 2, 3 or 4".into());
        }
        let axis = axis.ok_or("3x3 and 4x4 rotations require an axis")?;
        if !axis.is_finite() {
            return Err("invalid rotation axis".into());
        }
        let Some(axis) = axis.try_normalize() else {
            return Self::Identity(size);
        };
        let r = Mat3::from_axis_angle(axis, angle);
        Ok(if size == 3 {
            Self::M3(r)
        } else {
            Self::M4(Mat4::from_mat3(r))
        })
    }
    pub fn Scale(factor: f32, size: usize, axis: Option<Vec3>) -> Result<Self, String> {
        if !factor.is_finite() || axis.is_some_and(|v| !v.is_finite()) {
            return Err("expected a finite scale and axis".into());
        }
        if !(2..=4).contains(&size) {
            return Err("matrix size must be 2, 3 or 4".into());
        }
        let m = if let Some(a) = axis {
            if size == 2 && a.z != 0.0 {
                return Err("2D scale axis must have z=0".into());
            }
            let n = a.try_normalize().ok_or("scale axis has zero length")?;
            let d = n * (factor - 1.0);
            Mat3::IDENTITY + Mat3::from_cols(d * n.x, d * n.y, d * n.z)
        } else {
            Mat3::from_diagonal(Vec3::splat(factor))
        };
        Ok(match size {
            2 => Self::M2(Mat2::from_mat3(m)),
            3 => Self::M3(m),
            _ => Self::M4(Mat4::from_mat3(m)),
        })
    }
    pub fn LocRotScale(
        location: Option<Vec3>,
        rotation: Option<Quat>,
        scale: Option<Vec3>,
    ) -> Self {
        let r = rotation.unwrap_or(Quat::IDENTITY).to_matrix();
        let s = scale.unwrap_or(Vec3::ONE);
        Self::M4(Mat4::from_cols(
            (r.x_axis * s.x).extend(0.0),
            (r.y_axis * s.y).extend(0.0),
            (r.z_axis * s.z).extend(0.0),
            location.unwrap_or_default().extend(1.0),
        ))
    }
    pub fn copy(&self) -> Self {
        *self
    }
    pub fn determinant(self) -> f32 {
        match self {
            Self::M2(m) => m.determinant(),
            Self::M3(m) => m.determinant(),
            Self::M4(m) => m.determinant(),
        }
    }
    pub fn inverted(self) -> Result<Self, String> {
        if self.determinant() == 0.0 {
            return Err("matrix has no inverse".into());
        }
        Ok(match self {
            Self::M2(m) => Self::M2(m.inverse()),
            Self::M3(m) => Self::M3(m.inverse()),
            Self::M4(m) => Self::M4(m.inverse()),
        })
    }
    pub fn invert(&mut self) -> Result<(), String> {
        *self = self.inverted()?;
        Ok(())
    }
    pub fn transposed(self) -> Self {
        match self {
            Self::M2(m) => Self::M2(m.transpose()),
            Self::M3(m) => Self::M3(m.transpose()),
            Self::M4(m) => Self::M4(m.transpose()),
        }
    }
    pub fn transpose(&mut self) {
        *self = self.transposed()
    }
    pub fn to_3x3(self) -> Self {
        Self::M3(match self {
            Self::M2(m) => Mat3::from_mat2(m),
            Self::M3(m) => m,
            Self::M4(m) => Mat3::from_mat4(m),
        })
    }
    pub fn to_4x4(self) -> Self {
        match self {
            Self::M2(m) => Self::M4(Mat4::from_mat3(Mat3::from_mat2(m))),
            Self::M3(m) => Self::M4(Mat4::from_mat3(m)),
            Self::M4(_) => self,
        }
    }
    pub fn to_quaternion(self) -> Result<super::Quaternion, String> {
        if matches!(self, Self::M2(_)) {
            return Err("to_quaternion requires a 3x3 or 4x4 matrix".into());
        }
        let Self::M3(m) = self.to_3x3() else {
            unreachable!()
        };
        let mut r = Mat3::from_cols(
            m.x_axis.normalize_or_zero(),
            m.y_axis.normalize_or_zero(),
            m.z_axis.normalize_or_zero(),
        );
        if r.determinant() < 0.0 {
            r = -r
        }
        if r == Mat3::ZERO {
            return Ok(super::Quaternion::default());
        }
        let q = Quat::from_mat3(&r).normalize();
        Ok(if q.w < 0.0 { -q } else { q }.into())
    }
}
impl Mul for Matrix {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        match (self, b) {
            (Self::M2(a), Self::M2(b)) => Self::M2(a * b),
            (Self::M3(a), Self::M3(b)) => Self::M3(a * b),
            (Self::M4(a), Self::M4(b)) => Self::M4(a * b),
            _ => panic!("matrix dimensions must agree"),
        }
    }
}
impl Mul<Vec3> for Matrix {
    type Output = Vec3;
    fn mul(self, v: Vec3) -> Vec3 {
        match self {
            Self::M3(m) => m * v,
            Self::M4(m) => (m * v.extend(1.0)).truncate(),
            _ => panic!("matrix and vector dimensions must agree"),
        }
    }
}
impl Mul<Vec2> for Matrix {
    type Output = Vec2;
    fn mul(self, v: Vec2) -> Vec2 {
        let Self::M2(m) = self else {
            panic!("matrix and vector dimensions must agree")
        };
        m * v
    }
}
impl Mul<Vec4> for Matrix {
    type Output = Vec4;
    fn mul(self, v: Vec4) -> Vec4 {
        let Self::M4(m) = self else {
            panic!("matrix and vector dimensions must agree")
        };
        m * v
    }
}

use super::vector::Vector;
impl<V> Mul<Vector<V>> for Matrix
where
    Matrix: Mul<V, Output = V>,
    V: From<Vector<V>>,
    Vector<V>: From<V>,
{
    type Output = Vector<V>;
    fn mul(self, v: Vector<V>) -> Vector<V> {
        (self * V::from(v)).into()
    }
}

impl From<Quaternion> for Matrix {
    fn from(turn: Quaternion) -> Self {
        turn.to_matrix()
    }
}
impl From<Mat4> for Matrix {
    fn from(value: Mat4) -> Self {
        Self::M4(value)
    }
}
impl From<Matrix> for Mat4 {
    fn from(value: Matrix) -> Self {
        let Matrix::M4(m) = value.to_4x4() else {
            unreachable!()
        };
        m
    }
}
