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
        TextureId::Tree => {
            static DATA: Align<[u8; 1024]> = Align(*include_bytes!("../processed/tree_tex.data"));
            bytemuck::from_bytes::<common::Texture>(&DATA.0[..])
        }
        TextureId::Dust => {
            static DATA: Align<[u8; 1024]> = Align(*include_bytes!("../processed/dust_tex.data"));
            bytemuck::from_bytes::<common::Texture>(&DATA.0[..])
        }
        TextureId::Shadow => {
            static DATA: Align<[u8; 1024]> = Align(*include_bytes!("../processed/shadow_tex.data"));
            bytemuck::from_bytes::<common::Texture>(&DATA.0[..])
        }
    }
}
