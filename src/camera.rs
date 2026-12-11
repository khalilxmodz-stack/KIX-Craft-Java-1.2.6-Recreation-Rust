//! Lightweight 3D camera math and chunk-frustum visibility tests.
//!
//! Matrices use column-major storage and the OpenGL clip-space convention (-1..=1 in Z).
//! This module has no graphics API dependency, so it can be used by the Android renderer
//! and by host-side tests alike.

use core::fmt;

use crate::coordinates::ChunkPos;
use crate::{CHUNK_SIZE, WORLD_HEIGHT};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    #[must_use]
    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    #[must_use]
    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    #[must_use]
    pub fn normalized(self) -> Option<Self> {
        let length = self.length();
        if !length.is_finite() || length <= f32::EPSILON {
            return None;
        }

        Some(self / length)
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

impl core::ops::Add for Vec3 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl core::ops::Sub for Vec3 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl core::ops::Mul<f32> for Vec3 {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self::Output {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

impl core::ops::Div<f32> for Vec3 {
    type Output = Self;

    fn div(self, rhs: f32) -> Self::Output {
        Self::new(self.x / rhs, self.y / rhs, self.z / rhs)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    elements: [f32; 16],
}

impl Mat4 {
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            elements: [
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                0.0, 0.0, 0.0, 1.0,
            ],
        }
    }

    #[must_use]
    pub const fn as_array(&self) -> &[f32; 16] {
        &self.elements
    }

    #[must_use]
    pub fn multiply(self, rhs: Self) -> Self {
        let mut result = [0.0; 16];
        for column in 0..4 {
            for row in 0..4 {
                for index in 0..4 {
                    result[column * 4 + row] +=
                        self.elements[index * 4 + row] * rhs.elements[column * 4 + index];
                }
            }
        }
        Self { elements: result }
    }

    fn look_at(position: Vec3, forward: Vec3, up: Vec3) -> Self {
        let right = forward.cross(up).normalized().expect("camera basis is valid");
        let corrected_up = right.cross(forward);
        Self {
            elements: [
                right.x,
                corrected_up.x,
                -forward.x,
                0.0,
                right.y,
                corrected_up.y,
                -forward.y,
                0.0,
                right.z,
                corrected_up.z,
                -forward.z,
                0.0,
                -right.dot(position),
                -corrected_up.dot(position),
                forward.dot(position),
                1.0,
            ],
        }
    }

    fn perspective(fov_y_radians: f32, aspect: f32, near: f32, far: f32) -> Self {
        let focal = 1.0 / (fov_y_radians * 0.5).tan();
        let depth = near - far;
        Self {
            elements: [
                focal / aspect,
                0.0,
                0.0,
                0.0,
                0.0,
                focal,
                0.0,
                0.0,
                0.0,
                0.0,
                (far + near) / depth,
                -1.0,
                0.0,
                0.0,
                (2.0 * far * near) / depth,
                0.0,
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CameraError {
    NonFiniteInput,
    InvalidFieldOfView,
    InvalidAspectRatio,
    InvalidClipPlanes,
    ZeroDirection,
    ParallelUpDirection,
}

impl fmt::Display for CameraError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::NonFiniteInput => "camera values must be finite",
            Self::InvalidFieldOfView => "vertical field of view must be between 0 and PI",
            Self::InvalidAspectRatio => "camera aspect ratio must be greater than zero",
            Self::InvalidClipPlanes => "clip planes require 0 < near < far",
            Self::ZeroDirection => "camera position and target must differ",
            Self::ParallelUpDirection => "camera up direction cannot be parallel to its view",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for CameraError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    position: Vec3,
    forward: Vec3,
    up: Vec3,
    fov_y_radians: f32,
    aspect_ratio: f32,
    near: f32,
    far: f32,
}

impl Camera {
    pub fn new(
        position: Vec3,
        target: Vec3,
        up: Vec3,
        fov_y_radians: f32,
        aspect_ratio: f32,
        near: f32,
        far: f32,
    ) -> Result<Self, CameraError> {
        if !position.is_finite()
            || !target.is_finite()
            || !up.is_finite()
            || !fov_y_radians.is_finite()
            || !aspect_ratio.is_finite()
            || !near.is_finite()
            || !far.is_finite()
        {
            return Err(CameraError::NonFiniteInput);
        }
        if !(0.0..core::f32::consts::PI).contains(&fov_y_radians) {
            return Err(CameraError::InvalidFieldOfView);
        }
        if aspect_ratio <= 0.0 {
            return Err(CameraError::InvalidAspectRatio);
        }
        if near <= 0.0 || far <= near {
            return Err(CameraError::InvalidClipPlanes);
        }

        let forward = (target - position)
            .normalized()
            .ok_or(CameraError::ZeroDirection)?;
        let right = forward
            .cross(up)
            .normalized()
            .ok_or(CameraError::ParallelUpDirection)?;
        let corrected_up = right.cross(forward);

        Ok(Self {
            position,
            forward,
            up: corrected_up,
            fov_y_radians,
            aspect_ratio,
            near,
            far,
        })
    }

    #[must_use]
    pub const fn position(&self) -> Vec3 {
        self.position
    }

    #[must_use]
    pub const fn forward(&self) -> Vec3 {
        self.forward
    }

    #[must_use]
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at(self.position, self.forward, self.up)
    }

    #[must_use]
    pub fn projection_matrix(&self) -> Mat4 {
        Mat4::perspective(
            self.fov_y_radians,
            self.aspect_ratio,
            self.near,
            self.far,
        )
    }

    #[must_use]
    pub fn view_projection(&self) -> Mat4 {
        self.projection_matrix().multiply(self.view_matrix())
    }

    #[must_use]
    pub fn frustum(&self) -> Frustum {
        Frustum::from_view_projection(self.view_projection())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    #[must_use]
    pub fn new(min: Vec3, max: Vec3) -> Option<Self> {
        if !min.is_finite()
            || !max.is_finite()
            || min.x > max.x
            || min.y > max.y
            || min.z > max.z
        {
            return None;
        }
        Some(Self { min, max })
    }

    #[must_use]
    pub fn for_chunk(position: ChunkPos) -> Self {
        let size = CHUNK_SIZE as f32;
        let min_x = position.x as f32 * size;
        let min_z = position.z as f32 * size;
        Self {
            min: Vec3::new(min_x, 0.0, min_z),
            max: Vec3::new(
                min_x + size,
                WORLD_HEIGHT as f32,
                min_z + size,
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Plane {
    normal: Vec3,
    distance: f32,
}

impl Plane {
    fn from_coefficients(a: f32, b: f32, c: f32, d: f32) -> Option<Self> {
        let normal = Vec3::new(a, b, c);
        let length = normal.length();
        if !length.is_finite() || length <= f32::EPSILON || !d.is_finite() {
            return None;
        }
        Some(Self {
            normal: normal / length,
            distance: d / length,
        })
    }

    fn distance_to(self, point: Vec3) -> f32 {
        self.normal.dot(point) + self.distance
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frustum {
    planes: [Plane; 6],
}

impl Frustum {
    #[must_use]
    pub fn from_view_projection(matrix: Mat4) -> Self {
        let m = matrix.elements;
        let row0 = [m[0], m[4], m[8], m[12]];
        let row1 = [m[1], m[5], m[9], m[13]];
        let row2 = [m[2], m[6], m[10], m[14]];
        let row3 = [m[3], m[7], m[11], m[15]];

        let plane = |row: [f32; 4], sign: f32, other: [f32; 4]| {
            Plane::from_coefficients(
                row[0] + sign * other[0],
                row[1] + sign * other[1],
                row[2] + sign * other[2],
                row[3] + sign * other[3],
            )
            .unwrap_or(Plane {
                normal: Vec3::new(0.0, 0.0, 0.0),
                distance: f32::NEG_INFINITY,
            })
        };

        Self {
            planes: [
                plane(row3, 1.0, row0),
                plane(row3, -1.0, row0),
                plane(row3, 1.0, row1),
                plane(row3, -1.0, row1),
                plane(row3, 1.0, row2),
                plane(row3, -1.0, row2),
            ],
        }
    }

    #[must_use]
    pub fn contains_point(&self, point: Vec3) -> bool {
        self.planes
            .iter()
            .all(|plane| plane.distance_to(point) >= 0.0)
    }

    #[must_use]
    pub fn intersects_aabb(&self, bounds: Aabb) -> bool {
        self.planes.iter().all(|plane| {
            let positive = Vec3::new(
                if plane.normal.x >= 0.0 { bounds.max.x } else { bounds.min.x },
                if plane.normal.y >= 0.0 { bounds.max.y } else { bounds.min.y },
                if plane.normal.z >= 0.0 { bounds.max.z } else { bounds.min.z },
            );
            plane.distance_to(positive) >= 0.0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Aabb, Camera, CameraError, Vec3};
    use crate::coordinates::ChunkPos;

    fn camera() -> Camera {
        Camera::new(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(0.0, 1.0, 0.0),
            core::f32::consts::FRAC_PI_2,
            1.0,
            0.1,
            100.0,
        )
        .expect("valid camera")
    }

    #[test]
    fn camera_points_toward_its_target() {
        assert_eq!(camera().forward(), Vec3::new(0.0, 0.0, -1.0));
    }

    #[test]
    fn frustum_accepts_points_in_front_and_rejects_points_behind() {
        let frustum = camera().frustum();
        assert!(frustum.contains_point(Vec3::new(0.0, 0.0, -5.0)));
        assert!(!frustum.contains_point(Vec3::new(0.0, 0.0, 5.0)));
    }

    #[test]
    fn frustum_rejects_boxes_outside_view_and_keeps_intersecting_boxes() {
        let frustum = camera().frustum();
        let visible = Aabb::new(
            Vec3::new(-1.0, -1.0, -6.0),
            Vec3::new(1.0, 1.0, -4.0),
        )
        .expect("valid bounds");
        let outside = Aabb::new(
            Vec3::new(100.0, -1.0, -6.0),
            Vec3::new(102.0, 1.0, -4.0),
        )
        .expect("valid bounds");

        assert!(frustum.intersects_aabb(visible));
        assert!(!frustum.intersects_aabb(outside));
    }

    #[test]
    fn frustum_rejects_boxes_behind_and_beyond_far_clip() {
        let frustum = camera().frustum();
        let behind = Aabb::new(
            Vec3::new(-1.0, -1.0, 2.0),
            Vec3::new(1.0, 1.0, 4.0),
        )
        .expect("valid bounds");
        let too_far = Aabb::new(
            Vec3::new(-1.0, -1.0, -120.0),
            Vec3::new(1.0, 1.0, -110.0),
        )
        .expect("valid bounds");

        assert!(!frustum.intersects_aabb(behind));
        assert!(!frustum.intersects_aabb(too_far));
    }

    #[test]
    fn chunk_bounds_use_world_chunk_coordinates() {
        let bounds = Aabb::for_chunk(ChunkPos::new(-2, 3));
        assert_eq!(bounds.min, Vec3::new(-32.0, 0.0, 48.0));
        assert_eq!(bounds.max, Vec3::new(-16.0, 128.0, 64.0));
    }

    #[test]
    fn invalid_camera_parameters_are_rejected() {
        let result = Camera::new(
            Vec3::default(),
            Vec3::default(),
            Vec3::new(0.0, 1.0, 0.0),
            1.0,
            1.0,
            0.1,
            100.0,
        );
        assert_eq!(result, Err(CameraError::ZeroDirection));
    }

    #[test]
    fn invalid_bounds_are_rejected() {
        assert!(Aabb::new(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(-1.0, 1.0, 1.0)
        )
        .is_none());
    }
}
