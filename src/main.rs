#![feature(
    generic_const_exprs,
    core_intrinsics,
    const_fn_floating_point_arithmetic,
    inline_const,
    cell_update
)]
#![allow(incomplete_features, internal_features)]
#![no_std]
#![no_main]

mod camera;
mod draw;
mod phys;
mod stage;
mod util;

use crate::{
    camera::{Camera, CameraOutput},
    draw::Fb,
    phys::Mario,
    stage::StageId,
    util::{index, GlobalState, Metrics},
};
use common::{
    math::{recip, Edge, Fp, Plane, Transform, Vertex},
    ModelTri, Stage, Texture,
};

use core::{
    cell::{Cell, UnsafeCell},
    f32::consts::TAU,
    fmt::{self, Write as _},
    hint::black_box,
    intrinsics::likely,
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
#[link_section = ".iwram"]
extern "C" fn main() -> ! {
    let mut metrics = Metrics::default();

    logln!("Starting...");

    let mut current_stage = StageId::Castle;
    let mut stage = stage::load(current_stage);

    // Enable vblank
    DISPSTAT.write(DisplayStatus::new().with_irq_vblank(true));
    IE.write(IrqBits::VBLANK);
    IME.write(true);

    // Enable clock
    TIMER2_CONTROL.write(
        TimerControl::new()
            .with_scale(TimerScale::_1024)
            .with_enabled(true),
    );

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

    let mut mario = Mario::new();

    loop {
        metrics.new_frame();

        let input_start = metrics.input_timer.start();
        {
            let keys = KEYINPUT.read();

            if keys.select() {
                current_stage = match current_stage {
                    StageId::BobombBattlefield => StageId::Castle,
                    StageId::Castle => StageId::BobombBattlefield,
                };
                stage = stage::load(current_stage);
                mario = Mario::new();
            }

            if keys.l() {
                mario.pos.z -= Fp::from_f32(10.0) * dt;
            }
            if keys.r() {
                mario.pos.z += Fp::from_f32(10.0) * dt;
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
                mario.pos -= Vec3::new(
                    Fp::from_f32(dir_y.0) * amount_y + Fp::from_f32(dir_x.0) * amount_x,
                    Fp::from_f32(dir_y.1) * amount_y + Fp::from_f32(dir_x.1) * amount_x,
                    Fp::zero(),
                );
            }
            mario.handle_input(dt, keys);
        }
        metrics.input_timer.stop(input_start);

        // Physics
        let phys_start = metrics.phys_timer.start();
        {
            mario.tick(dt, &stage);

            // Orient camera toward Mario
            camera.ori.x = Fp::from_f32(
                (camera.pos.x - mario.pos.x)
                    .to_f32()
                    .atan2((mario.pos.y - camera.pos.y).to_f32()),
            );
            let focus = mario.pos.xy();
            if (camera.pos.xy() - focus).magnitude_squared() > Fp::from_f32(2.0.powi(2)) {
                camera.pos = (focus + (camera.pos.xy() - focus).normalized() * Fp::from_f32(2.0))
                    .with_z(camera.pos.z);
            }
            if (camera.pos.xy() - focus).magnitude_squared() < Fp::from_f32(1.5.powi(2)) {
                camera.pos = (focus + (camera.pos.xy() - focus).normalized() * Fp::from_f32(1.5))
                    .with_z(camera.pos.z);
            }
            camera.pos.z = mario.pos.z + Fp::from_f32(1.0);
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

            let fb = Fb::new(VIDEO5_VRAM.get_frame(flip as usize).unwrap());

            fb.clear(Color::CYAN);

            let cam_output = camera.to_output();

            // player
            {
                static RED: Texture = Texture {
                    texels: [Color::RED.0 | 0x8000; 32 * 32],
                };
                static BLACK: Texture = Texture {
                    texels: [Color::BLACK.0 | 0x8000; 32 * 32],
                };

                if let Some(floor_z) = mario.floor_z {
                    let shadow_tri = cam_output.to_screen.transform(Vec3 {
                        z: floor_z,
                        ..mario.pos
                    });
                    fb.render_tri(
                        shadow_tri + Vec3::unit_y() * Fp::from_f32(0.5),
                        shadow_tri - Vec3::unit_x() * Fp::from_f32(0.65),
                        shadow_tri + Vec3::unit_x() * Fp::from_f32(0.65),
                        Vec2::zero(), // TODO
                        Vec2::zero(), // TODO
                        Vec2::zero(), // TODO
                        [&BLACK; 2],
                        Color::BLACK,
                        &metrics,
                    );
                }
                let mario_tri = cam_output.to_screen.transform(mario.pos);
                fb.render_tri(
                    mario_tri - Vec3::unit_y() * Fp::from_f32(2.0),
                    mario_tri + Vec3::unit_x() * Fp::from_f32(0.65),
                    mario_tri - Vec3::unit_x() * Fp::from_f32(0.65),
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    [&RED; 2],
                    Color::RED,
                    &metrics,
                );
            }

            stage::render(&stage, &cam_output, fb, &metrics);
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
            dt = Fp::from_i32((frame_end - last_frame) as i32 >> 6) / Fp::from_i32(256);
        }

        last_frame = frame_end;
    }
}
