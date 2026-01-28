#![feature(generic_const_exprs)]

use sm64_gba::{
    draw::Fb,
    keys::{KeyMgr, KeyState},
    Env as _,
};

use math::F32;
use minifb::{Key, KeyRepeat, Window, WindowOptions};
use std::{
    thread,
    time::{Duration, Instant},
};

pub struct Env;
impl sm64_gba::Env for Env {
    const W: usize = 960;
    const H: usize = 640;
    const STRIDE: usize = Self::W;
    const ROWS: usize = Self::H;
    const MAX_WARP: f32 = 0.3;
    fn screen_heights() -> &'static [usize] {
        &[Self::H]
    }
}

fn main() {
    let mut game = sm64_gba::Game::<Env>::init();

    let mut color = vec![0u32; Env::W * Env::H];
    let mut vram = vec![0u16; Env::W * Env::H * 2];
    let vram = &mut vram[Env::W * Env::H / 4..][..Env::W * Env::H];

    let fps = 30;

    let mut keys = KeyMgr::default();

    let mut win = Window::new(
        "Super Mario 64 GBA",
        Env::W,
        Env::H,
        WindowOptions::default(),
    )
    .unwrap();
    while win.is_open() {
        let mut before = Instant::now();

        let read_key_state = || KeyState {
            state: [
                win.is_key_down(Key::X),         // A
                win.is_key_down(Key::Z),         // B
                win.is_key_down(Key::Left),      // Left
                win.is_key_down(Key::Right),     // Right
                win.is_key_down(Key::Up),        // Up
                win.is_key_down(Key::Down),      // Down
                win.is_key_down(Key::A),         // L
                win.is_key_down(Key::S),         // R
                win.is_key_down(Key::Backspace), // Select
                win.is_key_down(Key::Enter),     // Start
            ],
        };

        keys.latch_held(read_key_state());

        // Execute the next game frame
        let fb = Fb::new(vram.as_mut_ptr(), &game.config);
        let dt = F32::from_f32(1.0 / fps as f32);
        game.next_frame(fb, keys, dt, None);

        keys.end_tick(dt, read_key_state());

        // Write framebuffer to window
        let palette = sm64_gba::draw::CURRENT_PALETTE.lock().unwrap().map(|col| {
            let col = col as u32;
            (((col >> 0) & 0b11111) << 19)
                | (((col >> 5) & 0b11111) << 11)
                | (((col >> 10) & 0b11111) << 3)
        });
        for y in 0..Env::H {
            for x in 0..Env::W {
                color[y * Env::W + x] = palette[vram[y * Env::W + x] as u8 as usize]
            }
        }
        win.update_with_buffer(&color, Env::W, Env::H).unwrap();

        thread::sleep(Duration::from_millis(1000 / fps).saturating_sub(before.elapsed()));
    }
}
