use super::*;

fn palette() -> &'static [Color; 256] {
    static PALETTE: Align<[u8; 512]> = Align(*include_bytes!("../processed/ui_palette.data"));
    unsafe {
        &*bytemuck::from_bytes::<[u16; 256]>(&PALETTE.0[..])
            .as_ptr()
            .cast()
    }
}

pub struct Ui {}

unsafe impl Send for Ui {}
unsafe impl Sync for Ui {}
impl Ui {
    /// SAFETY: Must only be called once.
    pub unsafe fn global() -> &'static mut Self {
        // Set up palette
        unsafe {
            (*OBJ_PALETTE.as_slice_mut_ptr()).copy_from_slice(&palette()[..]);
        }

        // Set up tiles
        static UI_TILES: Align<[u8; 16384]> = Align(*include_bytes!("../processed/ui_tiles.data"));
        unsafe {
            (*OBJ_TILES.as_slice_mut_ptr())[512..]
                .copy_from_slice(bytemuck::from_bytes::<[[u32; 8]; 512]>(&UI_TILES.0[..]));
        }

        #[link_section = ".iwram"]
        static UI: GlobalState<Option<Ui>> = GlobalState::new(None);

        UI.get_mut_unchecked().insert(Self {})
    }

    pub fn update(&mut self, fps: Fp) {
        let mut fps_digits = [b'0'; 5];
        let fps_int = (fps * 100).int();
        // logln!("{fps_int}");
        fps_digits[0] = b'0' + ((fps_int / 1000) % 10) as u8;
        fps_digits[1] = b'0' + ((fps_int / 100) % 10) as u8;
        fps_digits[2] = b'.';
        fps_digits[3] = b'0' + ((fps_int / 10) % 10) as u8;
        fps_digits[4] = b'0' + ((fps_int / 1) % 10) as u8;

        for (i, c) in fps_digits.into_iter().enumerate() {
            OBJ_ATTR_ALL.get(i).unwrap().write(ObjAttr(
                ObjAttr0::new().with_bpp8(true).with_y(10),
                ObjAttr1::new().with_x(10 + i as u16 * 8).with_size(0),
                ObjAttr2::new()
                    .with_tile_id(512 + c as u16 * 2)
                    .with_palbank(0),
            ));
        }
    }
}
