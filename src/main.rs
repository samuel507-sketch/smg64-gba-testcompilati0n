#![feature(
    generic_const_exprs,
    core_intrinsics,
    const_fn_floating_point_arithmetic,
    inline_const,
    cell_update,
    generic_arg_infer,
    cfg_target_compact
)]
#![allow(incomplete_features, internal_features)]
#![no_std]
#![no_main]

mod camera;
mod draw;
mod figure;
mod gfx;
mod phys;
mod stage;
mod util;

use crate::{
    camera::{Camera, CameraOutput},
    draw::{Fb, Fill, FlatFill, TextureCache, TextureFill},
    figure::FigureId,
    phys::Player,
    stage::StageId,
    util::{index, GlobalState, Metrics},
};
use common::{
    math::{recip, Edge, Fp, Plane, Transform, Vertex},
    AxisElem, Figure, ModelTri, ModelVert, OrderedAxes, Stage, Texture,
};

use core::{
    cell::{Cell, UnsafeCell},
    f32::consts::TAU,
    fmt::{self, Write as _},
    hint::black_box,
    intrinsics::likely,
    ops::{Range, RangeInclusive},
    ptr::NonNull,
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

#[no_mangle]
#[instruction_set(arm::t32)]
extern "C" fn main() -> ! {
    let mut metrics = Metrics::default();

    logln!("Starting...");

    let mut current_stage = StageId::Castle;
    let mut stage = stage::load(current_stage);

    // Enable vblank
    DISPSTAT.write(DisplayStatus::new().with_irq_vblank(true));
    IE.write(IrqBits::new().with_vblank(true));
    IME.write(true);

    // Enable clock
    TIMER2_CONTROL.write(
        TimerControl::new()
            .with_scale(TimerScale::_1024)
            .with_enabled(true),
    );

    // Speed up cartridge memory
    // TODO: Might not be portable
    unsafe {
        (0x0400_0800 as *mut u32).write(0x0E000020);
    }
    unsafe {
        (0x0400_0204 as *mut u32).write(0x0008 | 0x0010 | 0x4000);
    }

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

    // Magic go faster button? Might lose compatibility
    // unsafe { WAITCNT.write((WAITCNT.read() & 0b1111100000000000)
    //                                        | 0b0000011011011010); }

    let mut flip = true;
    let mut tick = 0;
    let mut last_frame = TIMER2_COUNT.read();

    let mut camera = Camera::new(Vec3::new(
        Fp::zero(),
        Fp::from_f32(-10.0),
        Fp::from_f32(4.0),
    ));

    let mut dt = Fp::from_f32(1.0 / 30.0); // Optimistic!

    let mut player = Player::new();

    let mut last_keys = KEYINPUT.read();

    loop {
        metrics.new_frame();

        let input_start = metrics.input_timer.start();
        {
            let keys = KEYINPUT.read();
            // TODO: Make use of interrupt to catch change instead
            let keys_change = keys & !last_keys;
            last_keys = keys;

            if keys_change.select() {
                current_stage = match current_stage {
                    StageId::BobombBattlefield => StageId::Castle,
                    StageId::Castle => StageId::CastleInterior,
                    StageId::CastleInterior => StageId::BobombBattlefield,
                };
                stage = stage::load(current_stage);
                player = Player::new();
            }

            if keys.l() {
                player.pos.z -= Fp::from_f32(10.0) * dt;
            }
            if keys.r() {
                player.pos.z += Fp::from_f32(10.0) * dt;
            }

            // Handle input
            if keys.up() || keys.down() || keys.left() || keys.right() {
                let dir_x = (
                    (camera.ori.x.to_f32() - TAU * 0.25).sin(),
                    -(camera.ori.x.to_f32() - TAU * 0.25).cos(),
                );
                let dir_y = (camera.ori.x.to_f32().sin(), -camera.ori.x.to_f32().cos());

                let amount_x = Fp::from_f32(keys.right() as i32 as f32 - keys.left() as i32 as f32)
                    * Fp::from_f32(3.0)
                    * dt;
                let amount_y = Fp::from_f32(keys.up() as i32 as f32 - keys.down() as i32 as f32)
                    * Fp::from_f32(3.0)
                    * dt;
                player.pos -= Vec3::new(
                    Fp::from_f32(dir_y.0) * amount_y + Fp::from_f32(dir_x.0) * amount_x,
                    Fp::from_f32(dir_y.1) * amount_y + Fp::from_f32(dir_x.1) * amount_x,
                    Fp::zero(),
                );
            }
            player.handle_input(dt, keys, keys_change);
        }
        metrics.input_timer.stop(input_start);

        // Physics
        let phys_start = metrics.phys_timer.start();
        {
            player.tick(dt, &stage.data);

            // Orient camera toward player
            camera.ori.x = Fp::from_f32(
                (camera.pos.x - player.pos.x)
                    .to_f32()
                    .atan2((player.pos.y - camera.pos.y).to_f32()),
            );
            let focus = player.pos.xy();
            if (camera.pos.xy() - focus).magnitude_squared() > Fp::from_f32(1.5.powi(2)) {
                camera.pos = (focus + (camera.pos.xy() - focus).normalized() * Fp::from_f32(1.5))
                    .with_z(camera.pos.z);
            }
            if (camera.pos.xy() - focus).magnitude_squared() < Fp::from_f32(1.1.powi(2)) {
                camera.pos = (focus + (camera.pos.xy() - focus).normalized() * Fp::from_f32(1.1))
                    .with_z(camera.pos.z);
            }
            camera.pos.z = player.pos.z + Fp::from_f32(0.75);
        }
        metrics.phys_timer.stop(phys_start);

        // Rendering
        let render_start = metrics.render_timer.start();
        {
            // Select mode 5, then flip the display buffer
            DISPCNT.write(
                DisplayControl::new()
                    .with_video_mode(VideoMode::_5)
                    .with_show_frame1(flip)
                    .with_show_bg2(true),
            );
            flip = !flip;

            BG2PA.write(const { Fixed::<i16, 8>::from_raw((256.0 * Fb::W as f32 / 240.0) as i16) });
            BG2PD.write(const { Fixed::<i16, 8>::from_raw((256.0 * Fb::H as f32 / 160.0) as i16) });

            let frame_idx = if cfg!(feature = "capture_frame") {
                (!flip) as usize
            } else {
                flip as usize
            };
            let fb = Fb::new(VIDEO5_VRAM.get_frame(frame_idx).unwrap());

            fb.clear(Color::CYAN);

            #[cfg(feature = "capture_frame")]
            for _ in 0..2000000 {
                black_box(());
            }

            let cam_output = camera.to_output();

            // player
            {
                let player_figure = figure::load(FigureId::Mario);
                figure::render(&player_figure, player.pos, &cam_output, fb, &metrics);

                if let Some(floor_z) = player.floor_z {
                    let shadow_tri = cam_output.to_screen.transform(Vec3 {
                        z: floor_z,
                        ..player.pos
                    });
                    fb.render_tri(
                        shadow_tri + Vec3::unit_y() * Fp::from_f32(0.5),
                        shadow_tri - Vec3::unit_x() * Fp::from_f32(0.65),
                        shadow_tri + Vec3::unit_x() * Fp::from_f32(0.65),
                        Vec2::zero(), // TODO
                        Vec2::zero(), // TODO
                        Vec2::zero(), // TODO
                        Fill::Flat(FlatFill(Color::BLACK.0)),
                        Color::BLACK.0,
                        &metrics,
                    );
                }
            }

            stage::render(&stage.data, &stage.tex_cache, &cam_output, fb, &metrics);
            stage.tex_cache.refresh();
        }
        metrics.render_timer.stop(render_start);

        let frame_end = black_box(TIMER2_COUNT.read());
        if tick % 8 == 0 {
            let fps =
                (16_780_000 / 1024) as f32 / frame_end.saturating_sub(last_frame).max(1) as f32;
            logln!("fps = {fps:.2}");
            metrics.display();
        }
        tick += 1;
        // Handling edge case where the cycle counter overflows
        if frame_end > last_frame {
            // 16MHz = (1 << 24)
            // Cycle counter is in units of 1024 = (1 << 10)
            // Fixed-point requires left shift of 8
            // So, right shift of 24 - 8 - 10 = 16
            dt = (Fp::from_i32((frame_end - last_frame) as i32 >> 6) / Fp::from_i32(256))
                .min(Fp::from_f32(1.0 / 8.0));
        }

        last_frame = frame_end;
    }
}
