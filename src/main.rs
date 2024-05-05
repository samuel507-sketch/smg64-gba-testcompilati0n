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
    util::{Counter, Metrics},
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

static CASTLE: [u8; 28000] = *include_bytes!("../processed/castle.data");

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

    let mut camera = Camera::new(Vec3::new(Fp::zero(), Fp::zero(), Fp::from_f32(4.0)));

    let mut scale = 1.8;
    let mut dt = Fp::from_f32(1.0 / 30.0); // Optimistic!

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

        if keys.left() {
            camera.ori.x += Fp::from_f32(3.0) * dt;
        }
        if keys.right() {
            camera.ori.x -= Fp::from_f32(3.0) * dt;
        }
        if keys.l() {
            camera.pos.z -= Fp::from_f32(10.0) * dt;
        }
        if keys.r() {
            camera.pos.z += Fp::from_f32(10.0) * dt;
        }

        use core::f32::consts::TAU;
        use micromath::F32Ext;

        if keys.up() || keys.down() {
            let dir_y = (camera.ori.x.to_f32().sin(), -camera.ori.x.to_f32().cos());
            let amount = Fp::from_f32(keys.up() as i32 as f32 - keys.down() as i32 as f32)
                * Fp::from_f32(10.0)
                * dt;
            camera.pos -= Vec3::new(
                Fp::from_f32(dir_y.0) * amount,
                Fp::from_f32(dir_y.1) * amount,
                Fp::zero(),
            );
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

            const NEAR: Fp = Fp::from_f32(2.0);
            const FAR: Fp = Fp::from_f32(256.0);

            if a.z > FAR || b.z > FAR || c.z > FAR {
                continue;
            }

            let intersect_near = |mut a: Vec3, mut b: Vec3| {
                let frac = (b.z - a.z).int().clamp(-1024, 1024);
                let t = (NEAR - a.z) * unsafe { math::recip::<1>(frac) };
                Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, NEAR)
            };

            match (a.z >= NEAR, b.z >= NEAR, c.z >= NEAR) {
                // All behind near plane
                (false, false, false) => {}
                // All in front of near plane
                (true, true, true) => fb.render_tri(a, b, c, Color(tri.color), &mut metrics),
                // One in front of near plane
                (true, false, false) => fb.render_tri(
                    a,
                    intersect_near(a, b),
                    intersect_near(a, c),
                    Color(tri.color),
                    &mut metrics,
                ),
                (false, true, false) => fb.render_tri(
                    intersect_near(a, b),
                    b,
                    intersect_near(b, c),
                    Color(tri.color),
                    &mut metrics,
                ),
                (false, false, true) => fb.render_tri(
                    intersect_near(a, c),
                    intersect_near(b, c),
                    c,
                    Color(tri.color),
                    &mut metrics,
                ),
                // Two in front of near plane
                (false, true, true) => {
                    let ab = intersect_near(a, b);
                    fb.render_tri(ab, b, c, Color(tri.color), &mut metrics);
                    fb.render_tri(ab, c, intersect_near(a, c), Color(tri.color), &mut metrics);
                }
                (true, false, true) => {
                    let bc = intersect_near(b, c);
                    fb.render_tri(bc, c, a, Color(tri.color), &mut metrics);
                    fb.render_tri(bc, a, intersect_near(a, b), Color(tri.color), &mut metrics);
                }
                (true, true, false) => {
                    let ca = intersect_near(c, a);
                    fb.render_tri(ca, a, b, Color(tri.color), &mut metrics);
                    fb.render_tri(ca, b, intersect_near(b, c), Color(tri.color), &mut metrics);
                }
            }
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
