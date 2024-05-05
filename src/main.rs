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
mod math;
mod util;

use crate::{
    camera::Camera,
    draw::Fb,
    math::{Fp, Transform, Vec3},
    util::Metrics,
};
use common::{Castle, ModelPos, ModelTri};

use core::{
    fmt::Write,
    hint::black_box,
    // intrinsics::{likely, unlikely},
};
use gba::prelude::*;

#[panic_handler]
fn panic_handler(info: &core::panic::PanicInfo) -> ! {
    if let Ok(mut logger) = MgbaBufferedLogger::try_new(MgbaMessageLevel::Fatal) {
        writeln!(logger, "{info:?}").ok();
    }
    loop {}
}

static CASTLE: [u8; 27872] = *include_bytes!("../processed/castle.data");

#[no_mangle]
#[link_section = ".iwram"]
extern "C" fn main() -> ! {
    let mut metrics = Metrics::default();

    let mut logger = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info).unwrap();

    writeln!(logger, "Starting...").unwrap();

    let castle: &Castle = bytemuck::from_bytes(&CASTLE[..]);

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

    let mut player = Vec3::zero();

    loop {
        metrics.new_frame();

        let keys = KEYINPUT.read();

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
            player.z -= Fp::from_f32(10.0) * dt;
        }
        if keys.r() {
            player.z += Fp::from_f32(10.0) * dt;
        }

        use core::f32::consts::TAU;
        use micromath::F32Ext;

        let dir_x = (
            (camera.ori.x.to_f32() - TAU * 0.25).sin(),
            -(camera.ori.x.to_f32() - TAU * 0.25).cos(),
        );
        let dir_y = (camera.ori.x.to_f32().sin(), -camera.ori.x.to_f32().cos());
        if keys.up() || keys.down() || keys.left() || keys.right() {
            let amount_x = Fp::from_f32(keys.right() as i32 as f32 - keys.left() as i32 as f32)
                * Fp::from_f32(10.0)
                * dt;
            let amount_y = Fp::from_f32(keys.up() as i32 as f32 - keys.down() as i32 as f32)
                * Fp::from_f32(10.0)
                * dt;
            player -= Vec3::new(
                Fp::from_f32(dir_y.0) * amount_y + Fp::from_f32(dir_x.0) * amount_x,
                Fp::from_f32(dir_y.1) * amount_y + Fp::from_f32(dir_x.1) * amount_x,
                Fp::zero(),
            );

            camera.ori.x = Fp::from_f32(
                (camera.pos.x - player.x)
                    .to_f32()
                    .atan2((player.y - camera.pos.y).to_f32()),
            );
        }

        let focus = player + Vec3::new(Fp::zero(), Fp::zero(), Fp::from_i32(3));
        if (camera.pos - focus).magnitude_sq() > Fp::from_i32(10 * 10) {
            camera.pos = focus + (camera.pos - focus).normalized() * Vec3::splat(Fp::from_i32(10));
        }
        if (camera.pos - focus).magnitude_sq() < Fp::from_i32(8 * 8) {
            camera.pos = focus + (camera.pos - focus).normalized() * Vec3::splat(Fp::from_i32(8));
        }

        let render_start = black_box(TIMER2_COUNT.read());

        let cam_output = camera.to_output();

        let axes = [
            (&castle.axis_neg_x, -Vec3::unit_x()),
            (&castle.axis_pos_x, Vec3::unit_x()),
            (&castle.axis_neg_y, -Vec3::unit_y()),
            (&castle.axis_pos_y, Vec3::unit_y()),
            (&castle.axis_neg_z, -Vec3::unit_z()),
            (&castle.axis_pos_z, Vec3::unit_z()),
        ];
        let axis = axes
            .iter()
            .max_by_key(|(_, dir)| cam_output.dir.dot(*dir))
            .unwrap()
            .0;

        for e in axis {
            let tri = castle.tris[e.tri_idx as usize];

            let transform = |p: ModelPos| {
                let p = Vec3::new(
                    Fp::from_raw(p.x as i32),
                    Fp::from_raw(p.y as i32),
                    Fp::from_raw(p.z as i32),
                );
                p.apply(&cam_output.to_screen)
            };

            let a = transform(tri.a);
            let b = transform(tri.b);
            let c = transform(tri.c);

            fb.render_tri(a, b, c, Color(tri.color), &mut metrics);
        }

        // player
        {
            let player_tri = player.apply(&cam_output.to_screen);
            fb.render_tri(
                player_tri - Vec3::unit_x() * Vec3::splat(Fp::from_i32(10)),
                player_tri + Vec3::unit_x() * Vec3::splat(Fp::from_i32(10)),
                player_tri - Vec3::unit_y() * Vec3::splat(Fp::from_i32(10)),
                Color::RED,
                &mut metrics,
            );
        }

        let render_end = black_box(TIMER2_COUNT.read());

        let frame_end = black_box(TIMER2_COUNT.read());
        if tick % 8 == 0 {
            let ms = ((render_end.saturating_sub(render_start).max(1) as u64 * 1024 * 1000)
                / (16_780_000 / 1000)) as f32
                * 0.001;
            let fps = (16_780_000 / 1024) / frame_end.saturating_sub(last_frame).max(1) as u32;
            writeln!(logger, "fps = {fps}, dt = {}, ms = {ms}", dt.to_f32()).unwrap();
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
