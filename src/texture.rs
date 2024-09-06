use super::*;

#[derive(Copy, Clone)]
pub enum TextureId {
    Tree,
    Dust,
    Shadow,
}

pub fn load(id: TextureId) -> &'static Texture {
    #[repr(align(4))]
    struct Align<T>(T);

    match id {
        TextureId::Tree => asset!("../processed/tree_tex.data" => common::Texture),
        TextureId::Dust => asset!("../processed/dust_tex.data" => common::Texture),
        TextureId::Shadow => asset!("../processed/shadow_tex.data" => common::Texture),
    }
}
