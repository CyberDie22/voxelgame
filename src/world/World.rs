use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use log::info;
use nalgebra::Vector3;
use crate::gl;
use crate::graphics::mesh::Mesh;
use crate::graphics::shaders::ShaderProgram;
use crate::graphics::texture_atlas::TextureAtlas;
use crate::world::block::BlockType;
use crate::world::chunk;
use crate::world::chunk::Chunk;

const WORLD_SIZE: isize = 4;
const WORLD_VOLUME: isize = (WORLD_SIZE * 2 + 1) * (WORLD_SIZE * 2 + 1) * (WORLD_SIZE * 2 + 1);

pub struct World {
    chunks: HashMap<Vector3<i32>, Chunk>
}

impl World {
    pub fn new() -> Self {
        let mut chunks = HashMap::new();
        for x in -WORLD_SIZE..=WORLD_SIZE {
            for y in -WORLD_SIZE..=WORLD_SIZE {
                for z in -WORLD_SIZE..=WORLD_SIZE {
                    let location = Vector3::new(x as i32, y as i32, z as i32);
                    chunks.insert(
                        location,
                        Self::generate_chunk(location),
                    );
                }
            }
        }
        Self {
            chunks
        }
    }

    pub fn draw(&mut self, texture_atlas: Rc<RefCell<TextureAtlas>>, shader_program: &mut ShaderProgram, gl: gl::Gl) -> anyhow::Result<()> {
        for (position, chunk) in &mut self.chunks {
            let chunk_mesh = chunk.get_mesh(texture_atlas.clone())?;
            chunk_mesh.draw(shader_program, gl.clone())?;
        }
        Ok(())
    }

    pub fn get_chunk_location(&self, block_location: Vector3<i32>) -> Option<(Vector3<i32>, Vector3<u32>)> {
        let size = chunk::CHUNK_SIZE as i32;
        let chunk_location = Vector3::new(
            block_location.x.div_euclid(size),
            block_location.y.div_euclid(size),
            block_location.z.div_euclid(size),
        );
        let local_chunk_location = Vector3::new(
            block_location.x.rem_euclid(size) as u32,
            block_location.y.rem_euclid(size) as u32,
            block_location.z.rem_euclid(size) as u32,
        );
        Some((chunk_location, local_chunk_location))
    }

    fn generate_chunk(chunk_location: Vector3<i32>) -> Chunk {
        let mut chunk = Chunk::new(chunk_location);

        for x in 0..chunk::CHUNK_SIZE as u32 {
            for y in 0..chunk::CHUNK_SIZE as u32 {
                for z in 0..chunk::CHUNK_SIZE as u32 {
                    let world_x = chunk_location.x * chunk::CHUNK_SIZE as i32 + x as i32;
                    let world_y = chunk_location.y * chunk::CHUNK_SIZE as i32 + y as i32;
                    let world_z = chunk_location.z * chunk::CHUNK_SIZE as i32 + z as i32;

                    // Simple terrain generation: create a flat ground at y=0
                    if world_y <= 0 {
                        chunk.set_block(Vector3::new(x, y, z), BlockType::Grass);
                    } else {
                        chunk.set_block(Vector3::new(x, y, z), BlockType::Air);
                    }
                }
            }
        }

        chunk
    }

    pub fn get_chunk_or_generate(&mut self, chunk_location: Vector3<i32>) -> &mut Chunk {
        self.chunks.entry(chunk_location).or_insert_with(|| Self::generate_chunk(chunk_location));
        self.chunks.get_mut(&chunk_location).unwrap()
    }

    pub fn get_block_type(&mut self, location: Vector3<i32>) -> Option<BlockType> {
        let (chunk_location, local_chunk_location) = self.get_chunk_location(location)?;
        let chunk = self.get_chunk_or_generate(chunk_location);
        chunk.get_block_type(local_chunk_location)
    }

    pub fn set_block_type(&mut self, location: Vector3<i32>, block_type: BlockType) -> Option<()> {
        let (chunk_location, local_chunk_location) = self.get_chunk_location(location)?;
        let chunk = self.get_chunk_or_generate(chunk_location);
        chunk.set_block(local_chunk_location, block_type);
        Some(())
    }

    pub fn raycast(&mut self, origin: Vector3<f32>, direction: Vector3<f32>, max_distance: f32) -> Option<(Vector3<i32>, Vector3<f32>)> {
        let direction = direction.normalize();
        let mut position: Vector3<i32> = origin.map(|v| v.floor() as i32);

        // Step direction: -1, 0, or 1 for each axis
        let step = Vector3::new(
            if direction.x > 0.0 { 1 } else if direction.x < 0.0 { -1 } else { 0 },
            if direction.y > 0.0 { 1 } else if direction.y < 0.0 { -1 } else { 0 },
            if direction.z > 0.0 { 1 } else if direction.z < 0.0 { -1 } else { 0 },
        );

        // Delta: how far along ray (in t) to move one unit in each axis
        let delta = Vector3::new(
            if direction.x != 0.0 { (1.0 / direction.x).abs() } else { f32::MAX },
            if direction.y != 0.0 { (1.0 / direction.y).abs() } else { f32::MAX },
            if direction.z != 0.0 { (1.0 / direction.z).abs() } else { f32::MAX },
        );

        // Distance from origin to the voxel boundary in each axis
        let frac = origin - position.map(|v| v as f32);

        // Initial t values to reach the first boundary in each axis
        let mut t_max = Vector3::new(
            if step.x > 0 { (1.0 - frac.x) * delta.x }
            else if step.x < 0 { frac.x * delta.x }
            else { f32::MAX },
            if step.y > 0 { (1.0 - frac.y) * delta.y }
            else if step.y < 0 { frac.y * delta.y }
            else { f32::MAX },
            if step.z > 0 { (1.0 - frac.z) * delta.z }
            else if step.z < 0 { frac.z * delta.z }
            else { f32::MAX },
        );

        let mut distance = 0.0;
        let mut normal = Vector3::zeros();

        while distance < max_distance {
            if let Some(block_type) = self.get_block_type(position) && block_type != BlockType::Air {
                return Some((position, normal));
            }

            // Step in the axis with smallest t_max
            if t_max.x < t_max.y && t_max.x < t_max.z {
                position.x += step.x;
                distance = t_max.x;
                t_max.x += delta.x;
                normal = Vector3::new(-step.x as f32, 0.0, 0.0);
            } else if t_max.y < t_max.z {
                position.y += step.y;
                distance = t_max.y;
                t_max.y += delta.y;
                normal = Vector3::new(0.0, -step.y as f32, 0.0);
            } else {
                position.z += step.z;
                distance = t_max.z;
                t_max.z += delta.z;
                normal = Vector3::new(0.0, 0.0, -step.z as f32);
            }
        }

        None
    }
    
    pub fn aabb_collide(&mut self, origin: Vector3<f32>, dimensions: Vector3<f32>) -> bool {
        let half_dimensions = dimensions / 2.0;
        let min = (origin - half_dimensions).map(|v| v.floor() as i32);
        let max = (origin + half_dimensions).map(|v| v.ceil() as i32);
        
        for x in min.x..max.x {
            for y in min.y..max.y {
                for z in min.z..max.z {
                    if let Some(block_type) = self.get_block_type(Vector3::new(x, y, z)) && block_type != BlockType::Air {
                        return true;
                    }
                }
            }       
        }
        
        false
    }
}