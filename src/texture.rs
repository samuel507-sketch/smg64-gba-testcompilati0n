use super::*;

#[derive(Copy, Clone)]
#[allow(dead_code)]
pub enum TextureId {
    Dust,
    Shadow,
    Sparkle,
}

#[inline]
pub fn load(id: TextureId) -> &'static Texture {
    match id {
        TextureId::Dust => asset!("dust_tex.data" => common::Texture),
        TextureId::Shadow => asset!("shadow_tex.data" => common::Texture),
        TextureId::Sparkle => asset!("sparkle_tex.data" => common::Texture),
    }
}
