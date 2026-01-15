use std::cell::RefCell;
use std::rc::Rc;
use anyhow::Context;
use log::info;
use nalgebra::Vector3;
use crate::graphics::mesh::Mesh;
use crate::graphics::texture_atlas::TextureAtlas;
use crate::world::block::BlockType;

pub const CHUNK_SIZE: usize = 32;
const CHUNK_VOLUME: usize = CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE; // 32768
pub struct Chunk {
    location: Vector3<i32>,
    blocks: [BlockType; CHUNK_VOLUME],
    mesh: Option<Mesh>,
    dirty: bool,
}

impl Chunk {
    pub fn new(location: Vector3<i32>) -> Self {
        Self {
            location,
            blocks: [BlockType::Air; CHUNK_VOLUME],
            mesh: None,
            dirty: true,
        }
    }

    pub fn get_mesh(&mut self, texture_atlas: Rc<RefCell<TextureAtlas>>) -> anyhow::Result<&mut Mesh> {
        if self.dirty {
            self.mesh = Some(Mesh::new_from_chunk(self, self.location, texture_atlas.clone())?);
            self.dirty = false;
        }
        self.mesh.as_mut().context("Mesh not initialized for chunk")
    }

    pub fn set_block(&mut self, location: Vector3<u32>, block_type: BlockType) -> Option<()> {
        if location.x >= CHUNK_SIZE as u32 || location.y >= CHUNK_SIZE as u32 || location.z >= CHUNK_SIZE as u32 {
            return None;
        }
        self.dirty = true;
        self.blocks[location.x as usize + location.y as usize * CHUNK_SIZE + location.z as usize * CHUNK_SIZE * CHUNK_SIZE] = block_type;
        Some(())
    }

    pub fn get_block_type(&self, location: Vector3<u32>) -> Option<BlockType> {
        if location.x >= CHUNK_SIZE as u32 || location.y >= CHUNK_SIZE as u32 || location.z >= CHUNK_SIZE as u32 {
            return None;
        }
        let index = location.x as usize + location.y as usize * CHUNK_SIZE + location.z as usize * CHUNK_SIZE * CHUNK_SIZE;
        Some(self.blocks[index])
    }
}