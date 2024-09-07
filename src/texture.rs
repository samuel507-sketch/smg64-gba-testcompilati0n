use super::*;

#[derive(Copy, Clone)]
#[allow(dead_code)]
pub enum TextureId {
    Tree,
    Dust,
    Shadow,
}

pub fn load(id: TextureId) -> &'static Texture {
    match id {
        TextureId::Tree => asset!("tree_tex.data" => common::Texture),
        TextureId::Dust => asset!("dust_tex.data" => common::Texture),
        TextureId::Shadow => asset!("shadow_tex.data" => common::Texture),
    }
}
