#![feature(
    maybe_uninit_uninit_array,
    generic_const_exprs,
    panic_info_message,
    inline_const
)]
#![no_std]
#![no_main]

use core::alloc::{GlobalAlloc, Layout};
use sm64_gba::util::GlobalState;

extern crate alloc;
mod mem;

use sm64_gba::{draw::Fb, Env as _};
use psx::gpu::VideoMode;
use psx::{dprintln, Framebuffer};

pub struct Env;
impl sm64_gba::Env for Env {
    const W: usize = 320;
    const H: usize = 240;
    const STRIDE: usize = Self::W;
    const ROWS: usize = Self::H;
    fn screen_heights() -> &'static [usize] {
        &[Self::H]
    }
}

#[no_mangle]
fn main() {
    let mut game = sm64_gba::Game::<Env>::init();
    let buf0 = (0, 0);
    let buf1 = (0, 240);
    let res = (320, 240);
    let txt_offset = (0, 8);
    let mut fb = Framebuffer::new(buf0, buf1, res, VideoMode::NTSC, None).unwrap();
    let font = fb.load_default_font();
    let mut txt = font.new_text_box(txt_offset, res);
    loop {
        txt.reset();
        dprintln!(txt, "Hello, world!");
        fb.draw_sync();
        fb.wait_vblank();
        fb.swap();
    }
}
