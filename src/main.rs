#![feature(
    generic_const_exprs,
    core_intrinsics,
    const_fn_floating_point_arithmetic,
    inline_const,
    cell_update,
    generic_arg_infer,
    cfg_target_compact,
    let_chains,
    optimize_attribute,
    maybe_uninit_uninit_array,
    impl_trait_in_assoc_type,
    const_maybe_uninit_uninit_array
)]
#![allow(incomplete_features, internal_features)]
#![no_std]
#![no_main]

extern crate alloc;

mod audio;
mod camera;
mod config;
mod draw;
mod ecs;
mod figure;
mod gfx;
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
    camera::{Camera, CameraOutput},
    config::Config,
    draw::{color_constants, Fb, Fill, FlatFill, TextureFill, Textures},
    ecs::Id,
    figure::FigureId,
    menu::Menu,
    player::Player,
    scene::Scene,
    stage::{StageId, StageState},
    texture::TextureId,
    ui::{Text, Ui, UiElement},
    util::{index, Align, GlobalState, Metrics},
};
use common::{
    math::{recip, recip_clamped, view_clip, Edge, Fp, Plane, Transform, Vertex},
    AxisElem, Background, Figure, ModelPoint, ModelTri, ModelVert, OrderedAxes, Sound, Stage,
    Texture,
};

use alloc::boxed::Box;
use arrayvec::ArrayVec;
use core::{
    cell::UnsafeCell,
    f32::consts::TAU,
    fmt::{self, Write as _},
    hint::black_box,
    marker::PhantomData,
};
use gba::prelude::*;
use micromath::F32Ext;
use vek::*;

#[panic_handler]
fn panic_handler(info: &core::panic::PanicInfo) -> ! {
    if let Ok(mut logger) = MgbaBufferedLogger::try_new(MgbaMessageLevel::Fatal) {
        writeln!(logger, "{info:?}").ok();
    }
    loop {}
}

#[macro_export]
macro_rules! logln {
    ($($x:tt)*) => {
        if let Ok(mut logger) = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info) {
            writeln!(logger, $($x)*).unwrap()
        }
    };
}

#[inline(never)]
#[instruction_set(arm::t32)]
fn memory_speedup() {
    const EWRAM_SPEEDUP: bool = false;
    const ROM_SPEEDUP: bool = true;

    unsafe {
        if EWRAM_SPEEDUP {
            #[link_section = ".ewram"]
            static EWRAM: GbaCell<u32> = GbaCell::new(0);

            const EWRAM_SWITCH: *mut u32 = 0x0400_0800 as *mut u32;
            let old_ewram_cfg = EWRAM_SWITCH.read();
            EWRAM_SWITCH.write(0x0E000020);
            if (0..1024).all(|i| {
                let val = 43u32.wrapping_mul(i);
                EWRAM.get_ptr().write_volatile(val);
                EWRAM.get_ptr().read_volatile() == val
            }) {
                logln!("Fast EWRAM detected, speeding up...");
            } else {
                EWRAM_SWITCH.write(old_ewram_cfg);
                logln!("Slow EWRAM detected, skipping speedup");
            }
        }

        if ROM_SPEEDUP {
            const UNIQUE: u32 = 0b11001100101010101111000011000011;
            #[link_section = ".rodata"]
            static ROM: u32 = UNIQUE;

            let old_rom_cfg = WAITCNT.read();
            WAITCNT.write((WAITCNT.read() & 0b1111100000000000) | 0b0000011011011010);
            if (0..1024).all(|i| (&ROM as *const u32).read_volatile() == UNIQUE) {
                logln!("Fast ROM detected, speeding up...");
            } else {
                WAITCNT.write(old_rom_cfg);
                logln!("Slow ROM detected, skipping speedup");
            }
        }
    }
}

#[no_mangle]
#[instruction_set(arm::t32)]
extern "C" fn main() -> ! {
    mem::init();

    memory_speedup();

    logln!("Starting...");

    let mut metrics = Metrics::default();

    // Enable interrupts
    DISPSTAT.write(DisplayStatus::new().with_irq_vblank(true));
    IE.write(IrqBits::new().with_vblank(true));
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

    reset_timer();

    /*
    if false {
        let mut i = 0i32;
        let mut last_frame = TIMER2_COUNT.read();
        loop {
            let gfx = unsafe { gfx::GRAPHICS.get_mut_unchecked() };
            gfx.draw_frame(|frame| {
                frame.clear(Color::BLACK);

                let rot = |x: f32| {
                    Vec2::new(
                        Fp::from_i32(gfx::Frame::W as i32 / 2)
                            + Fp::from_f32(
                                (x * core::f32::consts::TAU + i as f32 * 0.003).sin() * 80.0,
                            ),
                        Fp::from_i32(gfx::Frame::H as i32 / 2)
                            + Fp::from_f32(
                                (x * core::f32::consts::TAU + i as f32 * 0.003).cos() * 40.0,
                            ),
                    )
                };

                for i in 0..6 {
                    unsafe {
                        frame.put_tri(
                            Vec2::new(gfx::Frame::W as i32 / 2, gfx::Frame::H as i32 / 2)
                                .map(Fp::from_i32),
                            rot((i + 1) as f32 / 6.0),
                            rot(i as f32 / 6.0),
                            [Color::BLUE, Color::RED][i % 2],
                        );
                    }
                }

                VBlankIntrWait();
            });

            let frame_end = black_box(TIMER2_COUNT.read());
            if i % 8 == 0 {
                let fps =
                    (16_780_000 / 1024) as f32 / frame_end.saturating_sub(last_frame).max(1) as f32;
                logln!("fps = {fps:.2}");
            }
            last_frame = frame_end;

            i += 1;
        }
    }
    */

    audio::init();

    let mut flip = true;
    let mut tick = 0;

    draw::init_palette();

    let mut dt = Fp::from_f32(1.0 / 30.0); // Optimistic!

    // SAFETY: Only called once
    let scene = unsafe { Scene::global(StageId::Castle) };
    // SAFETY: Only called once
    let ui = unsafe { Ui::global() };
    let mut config = Config::default();
    let mut menu: Option<Menu> = None;

    let mut last_keys = KEYINPUT.read();

    RUST_IRQ_HANDLER.write(Some(irq_handler));

    loop {
        metrics.new_frame();

        let input_start = metrics.input_timer.start();
        {
            let keys = KEYINPUT.read();
            // TODO: Make use of interrupt to catch change instead to avoid missing presses
            let keys_change = keys & !last_keys;
            last_keys = keys;

            if let Some(m) = &mut menu {
                if !m.update(keys_change, &mut config, ui) {
                    menu = None;
                }
            } else if keys_change.start() {
                menu = Some(Menu::new())
            } else {
                if keys_change.select() {
                    scene.change(match scene.stage_id {
                        StageId::Castle => StageId::CastleInterior,
                        StageId::CastleInterior => StageId::BobombBattlefield,
                        StageId::BobombBattlefield => StageId::CoolCoolMountain,
                        StageId::CoolCoolMountain => StageId::JollyRogerBay,
                        StageId::JollyRogerBay => StageId::BowserInTheDarkWorld,
                        StageId::BowserInTheDarkWorld => StageId::LarryStage,
                        StageId::LarryStage => StageId::Castle,
                    });
                }

                scene.handle_input(dt, keys, keys_change, &config);
            }
        }
        metrics.input_timer.stop(input_start);

        // Physics
        let phys_start = metrics.phys_timer.start();
        if menu.is_none() {
            scene.tick(dt, &config);
        }
        metrics.phys_timer.stop(phys_start);

        // Rendering
        let render_start = metrics.render_timer.start();
        {
            let cam_output = scene.camera.to_output();
            flip = !flip;

            BG2PA.write(const { Fixed::<i16, 8>::from_raw((256.0 * Fb::W as f32 / 120.0) as i16) });
            BG2PD.write(Fixed::<i16, 8>::from_raw(
                (256 * config.screen_height / 160) as i16,
            ));

            let frame_idx = if cfg!(feature = "capture_frame") {
                (!flip) as usize
            } else {
                flip as usize
            };
            let fb = Fb::new(
                VIDEO4_VRAM
                    .get_frame(frame_idx)
                    .unwrap()
                    .into_block::<{ Fb::STRIDE * 160 }>()
                    .as_mut_ptr()
                    .cast(),
            );

            // fb.clear(color_constants().sky, &config);
            fb.apply_background(&scene.stage.data.background, scene.camera.ori.xy(), &config);

            #[cfg(feature = "capture_frame")]
            for _ in 0..2000000 {
                black_box(());
            }

            let player_figure = figure::load(config.player_figure);
            let door_figure = figure::load(FigureId::Door);
            let star_figure = figure::load(FigureId::Star);

            let mut figure_entries = ArrayVec::<_, 8>::new();
            let mut billboard_entries = ArrayVec::<_, 8>::new();

            // Render player
            for (player, pos) in scene
                .entities
                .join((&*scene.player_store, &scene.pos_store))
            {
                figure_entries.push(stage::FigureEntry::new(
                    &player_figure,
                    &player.points,
                    &player.transform,
                    **pos,
                    player.floor_z.map(|z| pos.xy().with_z(z)),
                ));
            }

            // Render doors
            for door in scene.entities.join(&scene.door_store) {
                figure_entries.push(stage::FigureEntry::new(
                    &door_figure,
                    &door_figure.points,
                    &door.transform,
                    // Don't use the door origin, use an offset position somewhere in the middle of the door
                    door.transform.transform(Vec3::new(
                        Fp::from_f32(-5.0),
                        Fp::zero(),
                        Fp::from_f32(10.0),
                    )),
                    None,
                ));
            }

            // Render stars
            for (star, star_pos) in scene.entities.join((&scene.star_store, &scene.pos_store)) {
                figure_entries.push(stage::FigureEntry::new(
                    &star_figure,
                    &star_figure.points,
                    &star.transform,
                    **star_pos,
                    None,
                ));
            }

            if scene.stage_id == StageId::Castle {
                billboard_entries.push(stage::BillboardEntry {
                    texture: &texture::load(TextureId::Tree),
                    pos: Vec3::new(Fp::from_f32(8.57), Fp::from_f32(15.38), Fp::from_f32(3.61)),
                    next: 0,
                });
            }

            stage::render(
                &scene.stage.data,
                scene.stage.textures,
                &cam_output,
                &mut figure_entries,
                &mut billboard_entries,
                fb,
                &config,
                &metrics,
            );

            if false {
                for (i, id) in [FigureId::Goomba, FigureId::Toad, FigureId::Koopa]
                    .into_iter()
                    .enumerate()
                {
                    let figure = figure::load(id);
                    figure::render(
                        &figure,
                        &figure.points,
                        &Transform::identity()
                            .with_offset(Vec3::unit_x() * Fp::from_i32(i as i32 * 1))
                            .with_offset(Vec3::unit_z() * Fp::from_i32(3))
                            .with_scale(Vec3::new(
                                Fp::from_f32(0.075),
                                Fp::from_f32(0.075),
                                Fp::from_f32(0.07),
                            )),
                        &cam_output,
                        fb,
                        &config,
                        &metrics,
                    );
                }
            }

            // Select graphics mode, then flip the display buffer
            DISPCNT.write(
                DisplayControl::new()
                    .with_video_mode(VideoMode::_4)
                    .with_show_obj(true)
                    .with_show_bg2(true)
                    .with_show_frame1(flip),
            );
            BG2X.write(Fixed::<i32, 8>::from_raw(0));
        }
        metrics.render_timer.stop(render_start);

        let frame_end = black_box(TIMER2_COUNT.read());
        reset_timer();

        // UI

        let mut row = 0;
        if config.show_fps {
            let fps = Fp::<12>::from_i32(16_780_000 / 1024) / frame_end.max(1) as i32;

            let mut text = Text::<16>::new();
            write!(&mut text, "FPS {:.2}", fps.to_f32()).unwrap();
            text.as_elements(Vec2::new(10, 10 + row * 10))
                .for_each(|e| ui.add_element(e));
            row += 1;
        }
        if config.show_pos
            && let Some((player, pos)) = scene
                .entities
                .join((&*scene.player_store, &scene.pos_store))
                .get(scene.player_id)
        {
            let mut text = Text::<32>::new();
            let p = pos.map(|e| e.to_f32());
            write!(&mut text, "x:{:.2} y:{:.2} z:{:.2}", p.x, p.y, p.z).unwrap();
            text.as_elements(Vec2::new(10, 10 + row * 10))
                .for_each(|e| ui.add_element(e));
            row += 1;
        }
        if let Some(player) = scene.player() {
            for e in UiElement::healthbar(player.health, Vec2::new(200, 8)) {
                ui.add_element(e);
            }
        }

        ui.update();

        if tick % 16 == 0 {
            metrics.display();
        }

        // 16MHz = (1 << 24)
        // Cycle counter is in units of 1024 = (1 << 10)
        // Fixed-point requires left shift of 8
        // So, right shift of 24 - 8 - 10 = 16
        dt = (Fp::from_i32(frame_end as i32 >> 6) / Fp::from_i32(256)).min(Fp::from_f32(1.0 / 8.0))
            * Fp::from_f32(config.game_speed);

        tick += 1;
    }
}

unsafe extern "C" fn irq_handler(irq: IrqBits) {
    if irq.vblank() {
        audio::vblank_tick();
    }
}
