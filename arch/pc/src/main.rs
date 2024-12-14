#![feature(generic_const_exprs)]

use sm64_gba::{draw::Fb, Env as _};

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

    let mut win = Window::new(
        "Super Mario 64 GBA",
        Env::W,
        Env::H,
        WindowOptions::default(),
    )
    .unwrap();
    while win.is_open() {
        let mut before = Instant::now();

        let mut keys = sm64_gba::keys::KeyMgr::default();
        for (ctrl, key) in [
            (sm64_gba::keys::Key::Up, Key::Up),
            (sm64_gba::keys::Key::Down, Key::Down),
            (sm64_gba::keys::Key::Left, Key::Left),
            (sm64_gba::keys::Key::Right, Key::Right),
            (sm64_gba::keys::Key::A, Key::X),
            (sm64_gba::keys::Key::B, Key::Z),
            (sm64_gba::keys::Key::L, Key::A),
            (sm64_gba::keys::Key::R, Key::S),
            (sm64_gba::keys::Key::Select, Key::Backspace),
            (sm64_gba::keys::Key::Start, Key::Enter),
        ] {
            keys.held.state[ctrl as usize] = win.is_key_down(key);
            keys.pressed.state[ctrl as usize] = win.is_key_pressed(key, KeyRepeat::No);
        }

        let fb = Fb::new(vram.as_mut_ptr(), &game.config);
        game.next_frame(fb, keys, F32::from_f32(1.0 / fps as f32), None);

        let palette = sm64_gba::draw::color_constants().palette.map(|col| {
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
