#![feature(
    generic_const_exprs,
    core_intrinsics,
    const_fn_floating_point_arithmetic,
    inline_const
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
    util::Metrics,
};
use common::{
    math::{normalize, normalize2, recip, Fp, Transform},
    ModelPos, ModelTri, Stage,
};

use core::{
    fmt::Write,
    hint::black_box,
    // intrinsics::{likely, unlikely},
};
use gba::prelude::*;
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
    ($($x:tt)*) => { writeln!(MgbaBufferedLogger::try_new(MgbaMessageLevel::Info).unwrap(), $($x)*).unwrap() };
}

#[no_mangle]
#[link_section = ".iwram"]
extern "C" fn main() -> ! {
    let mut metrics = Metrics::default();

    let mut logger = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info).unwrap();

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

        let keys = KEYINPUT.read();

        if keys.select() {
            current_stage = match current_stage {
                StageId::BobombBattlefield => StageId::Castle,
                StageId::Castle => StageId::BobombBattlefield,
            };
            stage = stage::load(current_stage);
            mario = Mario::new();
        }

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

        if keys.l() {
            mario.pos.z -= Fp::from_f32(10.0) * dt;
        }
        if keys.r() {
            mario.pos.z += Fp::from_f32(10.0) * dt;
        }

        use core::f32::consts::TAU;
        use micromath::F32Ext;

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

        // Physics
        let phys_start = black_box(TIMER2_COUNT.read());
        {
            mario.tick(dt, &stage);

            // Orient camera toward Mario
            camera.ori.x = Fp::from_f32(
                (camera.pos.x - mario.pos.x)
                    .to_f32()
                    .atan2((mario.pos.y - camera.pos.y).to_f32()),
            );
            let focus = mario.pos.xy();
            if (camera.pos.xy() - focus).magnitude_squared() > Fp::from_i32(3 * 3) {
                camera.pos = (focus + normalize2(camera.pos.xy() - focus) * Fp::from_i32(3))
                    .with_z(camera.pos.z);
            }
            if (camera.pos.xy() - focus).magnitude_squared() < Fp::from_i32(2 * 2) {
                camera.pos = (focus + normalize2(camera.pos.xy() - focus) * Fp::from_i32(2))
                    .with_z(camera.pos.z);
            }
            camera.pos.z = mario.pos.z + Fp::from_f32(1.5);
        }
        let phys_end = black_box(TIMER2_COUNT.read());

        // Rendering
        let render_start = black_box(TIMER2_COUNT.read());
        {
            let cam_output = camera.to_output();

            // player
            {
                if let Some(floor_z) = mario.floor_z {
                    let shadow_tri = cam_output.to_screen.transform(Vec3 {
                        z: floor_z,
                        ..mario.pos
                    });
                    fb.render_tri(
                        shadow_tri + Vec3::unit_y() * Fp::from_f32(1.0),
                        shadow_tri - Vec3::unit_x() * Fp::from_f32(1.5),
                        shadow_tri + Vec3::unit_x() * Fp::from_f32(1.5),
                        Color::BLACK,
                        &mut metrics,
                    );
                }
                let mario_tri = cam_output.to_screen.transform(mario.pos);
                fb.render_tri(
                    mario_tri - Vec3::unit_y() * Fp::from_f32(3.0),
                    mario_tri + Vec3::unit_x() * Fp::from_f32(1.0),
                    mario_tri - Vec3::unit_x() * Fp::from_f32(1.0),
                    Color::RED,
                    &mut metrics,
                );
            }

            stage::render(&stage, &cam_output, fb, &mut metrics);
        }
        let render_end = black_box(TIMER2_COUNT.read());

        let frame_end = black_box(TIMER2_COUNT.read());
        if tick % 8 == 0 {
            let ms_between = |a: u16, b: u16| {
                ((b.saturating_sub(a).max(1) as u64 * 1024 * 1000) / (16_780_000 / 1000)) as f32
                    * 0.001
            };
            let render_ms = ms_between(render_start, render_end);
            let phys_ms = ms_between(phys_start, phys_end);
            let fps = (16_780_000 / 1024) / frame_end.saturating_sub(last_frame).max(1) as u32;
            writeln!(
                logger,
                "fps = {fps}, render = {render_ms}, physics = {phys_ms}"
            )
            .unwrap();
            metrics.display(&mut logger);
        }
        tick += 1;
        // Handling edge case where the cycle counter overflows
        if frame_end > last_frame {
            // 16MHz = (1 << 24)
            // Cycle counter is in units of 1024 = (1 << 10)
            // Fixed-point requires left shift of 8
            // So, right shift of 24 - 8 - 10 = 16
            dt = Fp::from_raw((frame_end - last_frame) as i32 >> 6);
        }

        last_frame = frame_end;
    }
}
