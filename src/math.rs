use nalgebra::Vector1;
use nalgebra_glm as glm;

pub fn radians(degrees: f32) -> f32 {
    glm::radians(&Vector1::new(degrees)).x
}