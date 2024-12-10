#![feature(
    generic_const_exprs,
    inline_const,
    cfg_target_compact,
    let_chains,
    optimize_attribute,
    maybe_uninit_uninit_array,
    impl_trait_in_assoc_type,
    const_maybe_uninit_uninit_array,
    option_take_if,
    cell_update,
    panic_info_message,
    closure_track_caller,
    const_fn_floating_point_arithmetic,
    core_intrinsics,
    const_trait_impl,
    effects
)]
#![allow(incomplete_features, internal_features)]
#![no_std]
#![no_main]

extern crate alloc;

mod audio;
mod billboard;
mod camera;
mod config;
mod draw;
mod ecs;
mod enemy;
mod figure;
mod keys;
mod mem;
mod menu;
mod phys;
mod player;
mod scene;
mod stage;
mod texture;
mod ui;
mod util;

use crate::{
    audio::{ActionSfx, Audio, SoundId},
    camera::{Camera, CameraMode, CameraOutput},
    config::Config,
    draw::{color_constants, Fb, FillData},
    ecs::{Id, Joinable as _},
    enemy::Enemy,
    keys::KeyMgr,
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
use common::{
    AxisElem, Background, Billboard, Event, FigureModel, FigureModelId, ModelPoint, ModelVert,
    NodeKind, OrderedAxes, Sound, Stage, StageId, StageTri, Surface, SurfaceKind, Texture,
};
use math::{
    transform::{recip, view_clip, Edge, Plane, Transform, Vertex},
    F, F16, F32,
};

use alloc::boxed::Box;
use arrayvec::ArrayVec;
use core::{
    cell::UnsafeCell,
    f32::consts::TAU,
    fmt::{self, Write as _},
    hint::black_box,
    intrinsics::{likely, unlikely},
    mem::MaybeUninit,
};
use gba::prelude::*;
use micromath::F32Ext;
use vek::*;

pub const DEBUG_TOOLS: bool = true;
pub const DEBUG_SUBDIVISION: bool = false;
pub const DEBUG_COLLISION: bool = false;
// The size below which small triangles should be flat-shaded
pub const SMALL_FLAT_SIZE: Option<i32> = None; //Some(24);

#[macro_export]
macro_rules! logln {
    ($($x:tt)*) => {
        in_rom(|| {
            if let Ok(mut logger) = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info) {
                writeln!(logger, $($x)*).unwrap()
            }
        });
    };
}

fn halt(enable: bool) {
    const HALTCNT: *mut u8 = 0x0400_0301 as *mut u8;
    unsafe {
        HALTCNT.write((enable as u8) << 7);
    }
}

static FLIP: GbaCell<bool> = GbaCell::new(false);
static TICK: GbaCell<u32> = GbaCell::new(0);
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

#[no_mangle]
#[instruction_set(arm::a32)]
extern "C" fn main() -> ! {
    mem::init();

    memory_speedup();

    let mut metrics = Metrics::default();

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
    let reset_timer = || {
        TIMER2_RELOAD.write(0);
        TIMER2_CONTROL.write(TimerControl::new().with_enabled(false));
        TIMER2_CONTROL.write(
            TimerControl::new()
                .with_scale(TimerScale::_1024)
                .with_enabled(true),
        )
    };

    figure::init();
    audio::init();

    reset_timer();

    draw::set_palette(&color_constants().palette);

    let mut dt = F32::from_f32(1.0 / 30.0); // Optimistic!

    // SAFETY: Only called once
    let scene = unsafe { Scene::global(StageId::Castle) };
    // SAFETY: Only called once
    let ui = unsafe { Ui::global() };
    let mut config = Config::default();
    let mut menu: Option<Menu> = None;

    RUST_IRQ_HANDLER.write(Some(irq_handler));

    loop {
        metrics.new_frame();

        let keys = keys::get();

        let input_start = metrics.input_timer.start();
        {
            if let Some(m) = &mut menu {
                // if DEBUG_TOOLS && keys.pressed().select() {
                //     scene.change_segment_set(
                //         (scene.segment_set + 1) % scene.stage.segment_sets.len() as u16,
                //     );
                // }
                // Change stages (debug
                if DEBUG_TOOLS {
                    let stages = [
                        StageId::Castle,
                        StageId::CastleInterior,
                        StageId::CastleBasement,
                        StageId::CastleCourtyard,
                        StageId::BobombBattlefield,
                        StageId::WhompsFortress,
                        StageId::CoolCoolMountain,
                        StageId::JollyRogerBay,
                        StageId::BowserInTheDarkWorld,
                        StageId::PeachsSlide,
                        StageId::TallTallMountain,
                        StageId::TickTockClock,
                    ];
                    if keys.pressed().r() {
                        scene.change(
                            *stages
                                .iter()
                                .cycle()
                                .skip_while(|s| **s != scene.stage_id)
                                .nth(1)
                                .unwrap(),
                        );
                    } else if keys.pressed().l() {
                        scene.change(
                            *stages
                                .iter()
                                .rev()
                                .cycle()
                                .skip_while(|s| **s != scene.stage_id)
                                .nth(1)
                                .unwrap(),
                        );
                    }
                }

                if !m.update(&keys, scene, &mut config, ui) {
                    menu = None;
                }
            } else if keys.pressed().start() {
                menu = Some(Menu::new())
            } else {
                scene.handle_input(dt, &keys);
            }
        }
        metrics.input_timer.stop(input_start);

        // Physics
        if menu.is_none() {
            let phys_start = metrics.phys_timer.start();
            scene.tick(dt);
            metrics.phys_timer.stop(phys_start);
        }

        // Rendering
        let render_start = metrics.render_timer.start();
        {
            FLIP.write(!FLIP.read());

            let frame_idx = if cfg!(feature = "capture_frame") {
                (!FLIP.read()) as usize
            } else {
                FLIP.read() as usize
            };
            let fb = Fb::new(
                VIDEO4_VRAM
                    .get_frame(frame_idx)
                    .unwrap()
                    .into_block::<{ Fb::STRIDE * 160 }>()
                    .as_mut_ptr()
                    .cast(),
                &config,
            );

            // fb.clear(color_constants().sky, &config);
            fb.apply_background(&scene.stage.background, scene.camera.ori.xy(), &config);

            #[cfg(feature = "capture_frame")]
            for _ in 0..20000 {
                black_box(());
            }

            scene.render(fb, &config, &metrics);

            // Select graphics mode, then flip the display buffer
            DISPCNT.write(
                DisplayControl::new()
                    .with_video_mode(VideoMode::_4)
                    .with_show_obj(true)
                    .with_show_bg2(true)
                    .with_show_frame1(FLIP.read()),
            );
            // Stretch the screen
            BG2PA.write(const { Fixed::<i16, 8>::from_raw((256.0 * Fb::W as f32 / 120.0) as i16) });
            BG2PD.write(Fixed::<i16, 8>::from_raw(
                (256 * config.screen_height / 160) as i16,
            ));
            // BG2VOFS.write(if flip { 1 } else { 0 });
        }
        metrics.render_timer.stop(render_start);

        keys::end_tick();

        let frame_end = black_box(TIMER2_COUNT.read());
        reset_timer();

        // UI

        let mut row = 0;
        if config.show_fps {
            let fps = F::<i32, 12>::from_int(16_780_000 / 1024) / frame_end.max(1) as i32;

            let mut text = Text::<16>::new();
            write!(&mut text, "\x1A {:.2}", fps.to_f32()).unwrap();
            text.as_elements(Vec2::new(10, 10 + row * 10))
                .for_each(|e| ui.add_element(e));
            row += 1;
        }
        if config.show_pos {
            // Get the position of the player or, if there is none, the camera
            let pos = scene
                .entities
                .join(&*scene.pos_store)
                .get(scene.player_id)
                .map(|p| **p)
                .unwrap_or_else(|| scene.camera.pos);
            let mut text = Text::<32>::new();
            let p = pos.map(|e| e.to_f32());
            write!(&mut text, "\x15 x:{:.2} y:{:.2} z:{:.2}", p.x, p.y, p.z).unwrap();
            text.as_elements(Vec2::new(10, 10 + row * 10))
                .for_each(|e| ui.add_element(e));
            // row += 1;
        }

        if let Some(player) = scene.player() {
            for e in UiElement::healthbar(player.health, Vec2::new(200, 8)) {
                ui.add_element(e);
            }
        }

        ui.update();

        if TICK.read() % 16 == 0 {
            metrics.display();
        }

        // 16MHz = (1 << 24)
        // Cycle counter is in units of 1024 = (1 << 10)
        // Fixed-point requires left shift of 8
        // So, right shift of 24 - 8 - 10 = 16
        dt = F32::from_raw(frame_end as i32 >> 6).min(F32::from_f32(1.0 / 8.0))
            * F32::from_f32(config.game_speed);
        unsafe { Audio::global().set_playback_speed(F32::from_f32(config.game_speed)) };

        TICK.write(TICK.read() + 1);
    }
}

#[link_section = ".fast_text"]
#[instruction_set(arm::a32)]
unsafe extern "C" fn irq_handler(irq: IrqBits) {
    // if irq.hblank() {
    //     let x = VCOUNT.read();
    //     let wave = F32::from_int(x as i32) * F32::from_f32(0.1) + F32::from_int(FRAME.read() as i32) * F32::from_f32(0.025);
    //     BG2X.write(Fixed::<i32, 8>::from_raw((wave.sin() * 3).to_raw()));
    // }
    if irq.vblank() {
        audio::vblank_tick();
        FRAME.write(FRAME.read() + 1);
    }
    if irq.keypad() {
        keys::irq();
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
        Text::<128>::from_args(format_args!("{}", info.message().unwrap()))
            .as_elements(Vec2::new(5, 55))
            .for_each(|e| ui.add_element(e));
        Text::<8>::from_args(format_args!("sorry"))
            .as_elements(Vec2::new(5, 145))
            .for_each(|e| ui.add_element(e));

        ui.update();
    }
}
