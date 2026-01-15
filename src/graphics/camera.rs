use nalgebra::{Vector3};
use nalgebra_glm as glm;

use crate::math;
use crate::world::world::World;

pub struct Camera {
    pub pitch: f32,
    pub yaw: f32,
    pub position: Vector3<f32>,
    pub front: Vector3<f32>,
    pub up: Vector3<f32>,
    first_mouse_move: bool,
}

impl Camera {
    pub fn new() -> Self {
        Self {
            pitch: 0.0,
            yaw: -90.0,
            position: glm::vec3(0.0, 5.0, 0.0),
            front: glm::vec3(0.0, 0.0, -1.0),
            up: glm::vec3(0.0, 1.0, 0.0),
            first_mouse_move: true,
        }
    }

    pub fn handle_mouse_delta(&mut self, delta: (f64, f64)) {
        let mut x_offset = delta.0 as f32;
        let mut y_offset = delta.1 as f32;

        if (self.first_mouse_move) {
            self.first_mouse_move = false;
            return;
        }

        const SENSITIVITY: f32 = 0.1;
        x_offset *= SENSITIVITY;
        y_offset *= SENSITIVITY;

        self.yaw += x_offset;
        self.pitch += y_offset;

        self.pitch = self.pitch.clamp(-89.0, 89.0);

        // Update front vector immediately so raycast uses current direction
        self.calculate_front_vector();
    }

    pub fn calculate_front_vector(&mut self) {
        let front = glm::normalize(&glm::vec3(
            math::radians(self.yaw).cos() * math::radians(self.pitch).cos(),
            math::radians(self.pitch).sin(),
            math::radians(self.yaw).sin() * math::radians(self.pitch).cos(),
        ));
        self.front = glm::normalize(&front);
    }

    pub fn get_view_matrix(&self) -> glm::Mat4 {
        glm::look_at(
            &self.position,
            &(self.position + self.front),
            &self.up
        )
    }

    pub fn get_xz_front_vector(&mut self) -> glm::Vec3 {
        glm::normalize(&glm::vec3(
            self.front.x,
            0.0,
            self.front.z,
        ))
    }

    pub fn move_collided(&mut self, motion_vector: Vector3<f32>, world: &mut World) {
        let mut motion_vector = motion_vector;
        let aabb_dimensions = glm::vec3(0.8, 1.8, 0.8);

        // Camera position is at eye level (1.62 blocks from feet)
        // AABB center should be at body center, not eye level
        let eye_height = 1.62;
        let body_center_offset = glm::vec3(0.0, -eye_height + aabb_dimensions.y / 2.0, 0.0);
        let aabb_center = self.position + body_center_offset;

        if world.aabb_collide(aabb_center + glm::vec3(motion_vector.x, 0.0, 0.0), aabb_dimensions) {
            motion_vector.x = 0.0;
        }

        if world.aabb_collide(aabb_center + glm::vec3(0.0, motion_vector.y, 0.0), aabb_dimensions) {
            motion_vector.y = 0.0;
        }

        if world.aabb_collide(aabb_center + glm::vec3(0.0, 0.0, motion_vector.z), aabb_dimensions) {
            motion_vector.z = 0.0;
        }

        self.position += motion_vector;
    }
}