#[repr(C)]
pub struct Vertex {
    position: [f32; 3],
    texture_coords: [f32; 2],
}

impl Vertex {
    pub fn new(position: [f32; 3], texture_coords: [f32; 2]) -> Self {
        Self { position, texture_coords }
    }
}