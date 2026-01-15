#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[repr(u8)]
pub enum BlockType {
    #[default]
    Air = 0,
    Grass,
}

impl BlockType {
    pub fn get_texture_name(&self) -> &str {
        match self {
            BlockType::Air => "air",
            BlockType::Grass => "grass",
        }
    }
}