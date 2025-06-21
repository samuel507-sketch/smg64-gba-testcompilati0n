#![feature(
    maybe_uninit_uninit_array,
    generic_const_exprs,
    panic_info_message,
    inline_const,
    naked_functions
)]
#![no_std]
#![no_main]

extern crate alloc;

mod mem;
mod mem_fns;

use math::F32;
use sm64_gba::{
    audio::{ActionSfx, Audio, SoundId},
    camera::{Camera, CameraMode, CameraOutput},
    config::Config,
    draw::{color_constants, Fb, FillData},
    ecs::{Id, Joinable as _},
    enemy::Enemy,
    keys::{KeyMgr, KeyState},
    logln,
    menu::Menu,
    player::Player,
    scene::{Figure, ParticleKind, Pos, Scene, Vel},
    texture::TextureId,
    ui::{Text, Ui, UiElement},
    util::{
        in_default, in_iwram, in_rom, index, index_mut, rand, spherical_lerp_toward,
        spherical_step_toward, step_toward, Asset, GlobalState, LoadMultiple, Metrics,
    },
};

use core::{
    fmt::{self, Write as _},
    hint::black_box,
};
use gba::prelude::*;
use vek::*;

pub const DEBUG_TOOLS: bool = true;
pub const DEBUG_SUBDIVISION: bool = false;
pub const DEBUG_COLLISION: bool = false;
// The size below which small triangles should be flat-shaded
pub const SMALL_FLAT_SIZE: Option<i32> = None; //Some(24);

fn halt(enable: bool) {
    const HALTCNT: *mut u8 = 0x0400_0301 as *mut u8;
    unsafe {
        HALTCNT.write((enable as u8) << 7);
    }
}

static FRAME: GbaCell<u32> = GbaCell::new(0);

#[inline(never)]
#[instruction_set(arm::t32)]
fn memory_speedup() {
    const EWRAM_SPEEDUP: bool = true;
    const ROM_SPEEDUP: bool = true;

    unsafe {
        if EWRAM_SPEEDUP {
            #[link_section = ".ewram"]
            static EWRAM: GbaCell<u32> = GbaCell::new(0);

            const EWRAM_SWITCH: *mut u32 = 0x0400_0800 as *mut u32;
            let old_ewram_cfg = EWRAM_SWITCH.read();
            // Enable wait state 1 for EWRAM, enable 256K WRAM
            EWRAM_SWITCH.write_volatile((1 << 5) | (14 << 24));
            EWRAM.get_ptr().write_volatile(1);
            if EWRAM.get_ptr().read_volatile() == 1 {
                logln!("Fast EWRAM detected, speeding up...");
            } else {
                // Revert to EWRAM wait state 2
                EWRAM_SWITCH.write_volatile((1 << 5) | (13 << 24));
                logln!("Slow EWRAM detected, skipping speedup");
            }
        }

        if ROM_SPEEDUP {
            const UNIQUE: u32 = 0b11001100101010101111000011000011;
            #[link_section = ".rodata"]
            static ROM: u32 = UNIQUE;

            let old_rom_cfg = WAITCNT.read();
            // Enable as many fast wait states as possible for ROM
            WAITCNT.write(
                (2 << 0)
                    | (2 << 2)
                    | (1 << 4)
                    | (2 << 5)
                    | (1 << 7)
                    | (2 << 8)
                    | (1 << 10)
                    | (1 << 14),
            );
            // WAITCNT.write((WAITCNT.read() & 0b1111100000000000) | 0b0000011011011010);
            if (0..1024).all(|_| (&ROM as *const u32).read_volatile() == UNIQUE) {
                logln!("Fast ROM detected, speeding up...");
            } else {
                WAITCNT.write(old_rom_cfg);
                logln!("Slow ROM detected, skipping speedup");
            }
        }
    }
}

pub struct Env;
impl sm64_gba::Env for Env {
    const W: usize = 120;
    const H: usize = 80;
    const STRIDE: usize = 120;
    const ROWS: usize = 160;
    #[inline]
    fn screen_heights() -> &'static [usize] {
        &[80, 160]
    }
}

fn reset_timer() {
    TIMER2_RELOAD.write(0);
    TIMER2_CONTROL.write(TimerControl::new().with_enabled(false));
    TIMER2_CONTROL.write(
        TimerControl::new()
            .with_scale(TimerScale::_1024)
            .with_enabled(true),
    );
}

#[no_mangle]
#[instruction_set(arm::a32)]
extern "C" fn main() -> ! {
    mem::init();

    RUST_IRQ_HANDLER.write(Some(irq_handler));

    memory_speedup();

    // Enable interrupts
    DISPSTAT.write(
        DisplayStatus::new()
            .with_irq_vblank(true)
            .with_irq_hblank(false),
    );
    IE.write(
        IrqBits::new()
            .with_vblank(true)
            .with_hblank(false)
            .with_keypad(true),
    );
    KEYCNT.write(KeyControl::new().with_irq_all(true).with_irq_enabled(true));
    IME.write(true);

    // Enable clock
    reset_timer();

    let mut game = sm64_gba::Game::<Env>::init();

    let mut dt = F32::from_f32(1.0 / 30.0); // Optimistic!
    let mut frame_end = None;
    let mut flip = true;
    loop {
        flip ^= true;
        let frame_idx = if cfg!(feature = "capture_frame") {
            (!flip) as usize
        } else {
            flip as usize
        };
        let fb = Fb::new(
            VIDEO4_VRAM
                .get_frame(frame_idx)
                .unwrap()
                .into_block::<{ Fb::<Env>::STRIDE * 160 }>()
                .as_mut_ptr()
                .cast(),
            &game.config,
        );

        game.next_frame(fb, unsafe { KEY_MGR }, dt, frame_end);

        // SAFETY: What safety?
        unsafe {
            #[allow(static_mut_refs)]
            let key_mgr = &mut KEY_MGR;
            key_mgr.end_tick(dt, read_key_state());
        }

        // Select graphics mode, then flip the display buffer
        DISPCNT.write(
            DisplayControl::new()
                .with_video_mode(VideoMode::_4)
                .with_show_obj(true)
                .with_show_bg2(true)
                .with_show_frame1(flip),
        );
        // Stretch the screen
        BG2PA.write(
            const { Fixed::<i16, 8>::from_bits((256.0 * Fb::<Env>::W as f32 / 120.0) as i16) },
        );
        BG2PD.write(Fixed::<i16, 8>::from_bits(
            (256 * game.config.screen_height / 160) as i16,
        ));
        // BG2VOFS.write(if flip { 1 } else { 0 });

        let frame_end = *frame_end.insert(black_box(TIMER2_COUNT.read()));
        reset_timer();

        // 16MHz = (1 << 24)
        // Cycle counter is in units of 1024 = (1 << 10)
        // Fixed-point requires left shift of 8
        // So, right shift of 24 - 8 - 10 = 16
        dt = F32::from_raw::<8>(frame_end as i32 >> 6).min(F32::from_f32(1.0 / 8.0))
            * F32::from_f32(game.config.game_speed);
    }
}

fn read_key_state() -> KeyState {
    let keys = KEYINPUT.read();
    KeyState {
        state: [
            keys.a(),
            keys.b(),
            keys.left(),
            keys.right(),
            keys.up(),
            keys.down(),
            keys.l(),
            keys.r(),
            keys.select(),
            keys.start(),
        ],
    }
}

static mut KEY_MGR: KeyMgr = KeyMgr {
    pending: KeyState::new(false),

    held: KeyState::new(false),
    pressed: KeyState::new(false),
    time: KeyState::new(None),
};

#[link_section = ".fast_text"]
#[instruction_set(arm::a32)]
unsafe extern "C" fn irq_handler(irq: IrqBits) {
    // if irq.hblank() {
    //     let x = VCOUNT.read();
    //     let wave = F32::from_int(x as i32) * F32::from_f32(0.1) + F32::from_int(FRAME.read() as i32) * F32::from_f32(0.025);
    //     BG2X.write(Fixed::<i32, 8>::from_raw((wave.sin() * 3).to_raw()));
    // }
    if irq.vblank() {
        sm64_gba::audio::vblank_tick();
        FRAME.write(FRAME.read() + 1);
    }
    if irq.keypad() {
        unsafe {
            KEY_MGR.latch_held(read_key_state());
        }
    }
}

#[panic_handler]
#[instruction_set(arm::t32)]
fn panic_handler(info: &core::panic::PanicInfo) -> ! {
    if let Ok(mut logger) = MgbaBufferedLogger::try_new(MgbaMessageLevel::Error) {
        writeln!(logger, "{info:?}").ok();
    }
    // SAFETY: Not safe, but who cares?
    let ui = unsafe { Ui::global() };
    loop {
        let text = Text::<32>::from_args(format_args!("\x1C SM64 GBA has crashed \x1C"));
        text.as_elements(Vec2::new(120 - text.len() as i16 * 7 / 2, 5))
            .for_each(|e| ui.add_element(e));

        let loc = info.location().unwrap();
        Text::<32>::from_args(format_args!(
            "\x1B Line {}, Column {}",
            loc.line(),
            loc.column()
        ))
        .as_elements(Vec2::new(5, 25))
        .for_each(|e| ui.add_element(e));
        Text::<64>::from_args(format_args!(
            "\x1B File: {}",
            &loc.file().rsplit(|c| "/\\".contains(c)).nth(0).unwrap()
        ))
        .as_elements(Vec2::new(5, 35))
        .for_each(|e| ui.add_element(e));
        Text::<32>::from_args(format_args!("\x1B Crash information:"))
            .as_elements(Vec2::new(5, 45))
            .for_each(|e| ui.add_element(e));
        Text::<128>::from_args(format_args!("{}", info.message()))
            .as_elements(Vec2::new(5, 55))
            .for_each(|e| ui.add_element(e));
        Text::<8>::from_args(format_args!("sorry"))
            .as_elements(Vec2::new(5, 145))
            .for_each(|e| ui.add_element(e));

        ui.update();
    }
}
