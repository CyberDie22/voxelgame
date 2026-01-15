use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;
use nalgebra::{Matrix4, Vector3};
use nalgebra_glm as glm;
use anyhow::{Context};
use log::info;
use crate::{gl, opengl};
use crate::graphics::shaders::ShaderProgram;
use crate::graphics::texture_atlas::TextureAtlas;
use crate::graphics::vertex::Vertex;
use crate::world::block::BlockType;
use crate::world::chunk;
use crate::world::chunk::Chunk;

static CUBE_POSITIONS: LazyLock<HashMap<Direction, [[f32; 3]; 4]>> = LazyLock::new(|| {
    HashMap::from([
        // Block at (x,y,z) occupies the cube from (x,y,z) to (x+1,y+1,z+1)
        // Right face (+X)
        (Direction::Right, [[1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]]),
        // Left face (-X)
        (Direction::Left, [[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 1.0]]),
        // Top face (+Y)
        (Direction::Up, [[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]),
        // Bottom face (-Y)
        (Direction::Down, [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0]]),
        // Back face (+Z)
        (Direction::Forward, [[1.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [1.0, 1.0, 1.0]]),
        // Front face (-Z)
        (Direction::Backward, [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]),
    ])
});

const CUBE_UVS: [[f32; 2]; 4] = [
    [0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0],
];

// Two triangles per face: 0-1-2, 2-3-0
const FACE_INDICES: [u32; 6] = [0, 1, 2, 2, 3, 0];

const CUBE_NEIGHBORS: [(Vector3<i32>, Direction); 6] = [
    (Vector3::new( 1,  0,  0), Direction::Right),
    (Vector3::new(-1,  0,  0), Direction::Left),
    (Vector3::new( 0,  1,  0), Direction::Up),
    (Vector3::new( 0, -1,  0), Direction::Down),
    (Vector3::new( 0,  0,  1), Direction::Forward),
    (Vector3::new( 0,  0, -1), Direction::Backward),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
    Forward,
    Backward,
}

pub struct Mesh {
    vao: Option<opengl::VertexArray>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    mesh_dirty: bool,
    texture_atlas: Rc<RefCell<TextureAtlas>>,
    position_offset: Vector3<f32>,
}

impl Mesh {
    pub fn new(texture_atlas: Rc<RefCell<TextureAtlas>>) -> Self {
        Self {
            vao: None,
            vertices: Vec::new(),
            indices: Vec::new(),
            mesh_dirty: true,
            texture_atlas,
            position_offset: Vector3::new(0.0, 0.0, 0.0),
        }
    }

    pub fn new_from_chunk(chunk: &Chunk, chunk_location: Vector3<i32>, texture_atlas: Rc<RefCell<TextureAtlas>>) -> anyhow::Result<Self> {
        let mut mesh = Self::new(texture_atlas);

        mesh.position_offset = glm::vec3(
            chunk_location.x as f32 * chunk::CHUNK_SIZE as f32,
            chunk_location.y as f32 * chunk::CHUNK_SIZE as f32,
            chunk_location.z as f32 * chunk::CHUNK_SIZE as f32
        );

        for x in 0..chunk::CHUNK_SIZE as u32 {
            for y in 0..chunk::CHUNK_SIZE as u32 {
                for z in 0..chunk::CHUNK_SIZE as u32 {
                    let block_type = chunk.get_block_type(glm::vec3(x, y, z))
                        .context("Failed to get block type from chunk")?;

                    if block_type != BlockType::Air {
                        for (direction_vector, direction) in &CUBE_NEIGHBORS {
                            let dir_x = x as i32 + direction_vector.x;
                            let dir_y = y as i32 + direction_vector.y;
                            let dir_z = z as i32 + direction_vector.z;

                            let is_out_of_bounds = dir_x < 0 || dir_x >= chunk::CHUNK_SIZE as i32 ||
                                                   dir_y < 0 || dir_y >= chunk::CHUNK_SIZE as i32 ||
                                                   dir_z < 0 || dir_z >= chunk::CHUNK_SIZE as i32;

                            let should_render = is_out_of_bounds || chunk.get_block_type(
                                glm::vec3(dir_x as u32, dir_y as u32, dir_z as u32)
                            ).is_none_or(|b| b == BlockType::Air);

                            if should_render {
                                mesh.add_quad(
                                    glm::vec3(x as f32, y as f32, z as f32),
                                    *direction,
                                    block_type.get_texture_name()
                                )?
                            }
                        }
                    }
                }
            }
        }
        Ok(mesh)
    }

    pub fn add_quad(&mut self, position: Vector3<f32>, direction: Direction, texture_name: &str) -> anyhow::Result<()> {
        let atlas = self.texture_atlas.borrow();
        let texture_coords = atlas
            .get_normalized_texture_coordinates(texture_name)
            .context("Texture {} not found in texture atlas")?;
        let texture_size = atlas.get_normalized_texture_size();

        let base_vertex = self.vertices.len() as u32;

        let face_positions = &CUBE_POSITIONS[&direction];
        for (i, pos) in face_positions.iter().enumerate() {
            let uv = CUBE_UVS[i];
            self.vertices.push(Vertex::new(
                [pos[0] + position.x, pos[1] + position.y, pos[2] + position.z],
                [uv[0] * texture_size[0] + texture_coords[0], uv[1] * texture_size[1] + texture_coords[1]],
            ));
        }

        for &idx in &FACE_INDICES {
            self.indices.push(base_vertex + idx);
        }

        Ok(())
    }

    pub fn get_vao(&mut self, gl: gl::Gl) -> Result<&Option<opengl::VertexArray>, opengl::BufferError> {
        if self.mesh_dirty {
            let new_vao = opengl::VertexArray::new(gl, true)?;
            self.vao = Some(new_vao);
            self.vao.as_ref().unwrap().bind()?;

            self.vao.as_mut().unwrap().vbo.bind(gl::ARRAY_BUFFER)?;
            self.vao.as_mut().unwrap().vbo.set_data(gl::STATIC_DRAW, &self.vertices)?;
            self.vao.as_mut().unwrap().vbo.define_attrib_pointer::<f32>(0, 3, 5, 0)?;
            self.vao.as_mut().unwrap().vbo.define_attrib_pointer::<f32>(1, 2, 5, 3)?;

            self.vao.as_mut().unwrap().ebo.as_mut().unwrap().bind(gl::ELEMENT_ARRAY_BUFFER)?;
            self.vao.as_mut().unwrap().ebo.as_mut().unwrap().set_data(gl::STATIC_DRAW, &self.indices)?;

            self.vao.as_ref().unwrap().unbind()?;
            self.vao.as_mut().unwrap().vbo.unbind()?;
            self.vao.as_mut().unwrap().ebo.as_mut().unwrap().unbind()?;
            self.mesh_dirty = false;
        }

        Ok(&self.vao)
    }

    pub fn get_model_matrix(&self) -> Matrix4<f32> {
        let model = Matrix4::<f32>::identity();
        glm::translate(&model, &self.position_offset)
    }

    pub fn draw(&mut self, shader_program: &mut ShaderProgram, gl: gl::Gl) -> Result<(), opengl::BufferError> {
        shader_program.set_matrix4f_uniform("model", &self.get_model_matrix()).expect("Failed to set model matrix uniform");

        let index_count = self.indices.len() as i32;
        let texture_id = self.texture_atlas.borrow_mut().get_gl_texture(gl::TEXTURE0, gl.clone());
        if let Some(vao) = &self.get_vao(gl.clone())? {
            vao.bind()?;
            unsafe {
                gl.BindTexture(gl::TEXTURE_2D, texture_id);
                gl.DrawElements(gl::TRIANGLES, index_count, gl::UNSIGNED_INT, std::ptr::null());
                gl.BindTexture(gl::TEXTURE_2D, 0);
            }
            vao.unbind()?;
        }
        Ok(())
    }
}