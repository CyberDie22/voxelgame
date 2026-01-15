use std::collections::{HashMap, HashSet};
use image::GenericImage;
use nalgebra::Vector2;
use crate::gl;

pub struct TextureAtlas {
    atlas_dimensions: Vector2<u32>,
    atlas_data: image::RgbaImage,
    atlas_slots_open: HashSet<[u32; 2]>,
    atlas_dirty: bool,
    texture_coordinates: HashMap<String, [u32; 2]>,
    gl_texture: u32,
}

impl TextureAtlas {
    pub fn new() -> Self {
        Self {
            atlas_dimensions: Vector2::new(0, 0),
            atlas_data: image::RgbaImage::new(0, 0),
            atlas_slots_open: HashSet::new(),
            atlas_dirty: true,
            texture_coordinates: HashMap::new(),
            gl_texture: 0,
        }
    }
    
    fn is_atlas_full(&self) -> bool {
        self.atlas_slots_open.is_empty()
    }
    
    fn take_next_slot(&mut self) -> Option<[u32; 2]> {
        let slot = self.atlas_slots_open.iter().next().cloned();
        if let Some(ref s) = slot {
            self.atlas_slots_open.remove(s);
        }
        slot
    }

    fn expand_atlas(&mut self) -> Result<(), String> {
        let old_dimensions = self.atlas_dimensions;

        if self.atlas_dimensions.x == 0 || self.atlas_dimensions.y == 0 {
            self.atlas_dimensions = Vector2::new(16, 16);
        } else {
            self.atlas_dimensions.x *= 2;
            self.atlas_dimensions.y *= 2;
        }

        let mut new_atlas = image::RgbaImage::new(self.atlas_dimensions.x, self.atlas_dimensions.y);
        if old_dimensions.x > 0 && old_dimensions.y > 0 {
            new_atlas.copy_from(&self.atlas_data, 0, 0).map_err(|_| "Failed to copy old atlas data to new atlas")?;
        }
        self.atlas_data = new_atlas;

        // Add new slots (16x16 texture tiles)
        for x in (0..self.atlas_dimensions.x).step_by(16) {
            for y in (0..self.atlas_dimensions.y).step_by(16) {
                // Only add slots that weren't in the old atlas
                if x >= old_dimensions.x || y >= old_dimensions.y {
                    self.atlas_slots_open.insert([x, y]);
                }
            }
        }

        Ok(())
    }
    
    pub fn add_texture(&mut self, texture_name: String, texture_path: String) -> Result<(), String> {
        if self.texture_coordinates.contains_key(&texture_name) {
            return Err(format!("Texture {} already exists in atlas", texture_name))
        }
        
        let texture_image = image::open(texture_path).map_err(|_| "Failed to load texture image")?;
        let texture_data = texture_image.into_rgba8();

        if self.is_atlas_full() {
            self.expand_atlas()?;
        }

        let slot = self.take_next_slot().ok_or("Failed to find free slot in atlas")?;
        self.atlas_dirty = true;
        self.atlas_data.copy_from(&texture_data, slot[0], slot[1]).map_err(|_| "Failed to copy texture data to atlas")?;

        self.texture_coordinates.insert(texture_name, slot);

        Ok(())
    }

    pub fn get_texture_coordinates(&self, texture_name: &str) -> Option<[u32; 2]> {
        self.texture_coordinates.get(texture_name).cloned()
    }

    /**
     * Returns normalized UV texture coordinates (0.0 - 1.0)
     */
    pub fn get_normalized_texture_coordinates(&self, texture_name: &str) -> Option<[f32; 2]> {
        let texture_coords = self.get_texture_coordinates(texture_name);
        texture_coords.map(|coords| [(coords[0] as f32) / self.atlas_dimensions.x as f32, coords[1] as f32 / self.atlas_dimensions.y as f32])
    }

    /**
     * Returns the size of a normalized UV texture
     */
    pub fn get_normalized_texture_size(&self) -> [f32; 2] {
        [16.0 / self.atlas_dimensions.x as f32, 16.0 / self.atlas_dimensions.y as f32]
    }

    pub fn get_gl_texture(&mut self, texture_index: gl::types::GLenum, gl: gl::Gl) -> u32 {
        if self.atlas_dimensions.x == 0 || self.atlas_dimensions.y == 0 {
            return 0;
        }

        if self.atlas_dirty {
            unsafe {
                gl.ActiveTexture(texture_index);

                // Delete existing texture if it exists to prevent memory leak
                if self.gl_texture != 0 {
                    gl.DeleteTextures(1, &self.gl_texture);
                }

                gl.GenTextures(1, &mut self.gl_texture);
                gl.BindTexture(gl::TEXTURE_2D, self.gl_texture);

                gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
                gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
                gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST_MIPMAP_LINEAR as i32);
                gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);

                gl.TexImage2D(
                    gl::TEXTURE_2D,
                    0,
                    gl::RGBA as i32,
                    self.atlas_dimensions.x as i32,
                    self.atlas_dimensions.y as i32,
                    0,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    self.atlas_data.as_raw().as_ptr().cast()
                );

                gl.GenerateMipmap(gl::TEXTURE_2D);
                gl.BindTexture(gl::TEXTURE_2D, 0);
            }
            self.atlas_dirty = false;
        }
        self.gl_texture
    }
}