#![feature(generic_const_exprs)]

#![no_std]
#![no_main]

use gba::prelude::*;
use core::{
    fmt::Write,
    marker::PhantomData,
};

#[panic_handler]
fn panic_handler(info: &core::panic::PanicInfo) -> ! {
    if let Ok(mut logger) = MgbaBufferedLogger::try_new(MgbaMessageLevel::Fatal) {
        writeln!(logger, "{info:?}").ok();
    }
    loop {}
}

#[derive(Default)]
struct Fb<P, const W: usize, const H: usize>(usize, PhantomData<P>);

impl<P: Copy, const W: usize, const H: usize> Fb<P, W, H> {
    pub fn new(grid: VolGrid2d<P, Safe, Safe, W, H>) -> Self {
        Self(grid.as_usize(), PhantomData)
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    pub fn clear(&self, px: P) where [(); W * H]: {
        unsafe {
            VolGrid2d::<P, Safe, Safe, W, H>::new(self.0)
                .into_block::<{ W * H }>()
                .iter_range(0..W * H)
                .for_each(|addr| addr.write(px));
        }
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    pub unsafe fn put(&self, x: usize, y: usize, px: P) {
        unsafe {
            VolGrid2d::<P, Safe, Safe, W, H>::new(self.0)
                .get(x, y)
                .unwrap_unchecked()
                .write(px);
        }
    }

    #[link_section = ".iwram"]
    // #[inline(never)]
    pub fn put_polygon(&self, a: (isize, isize), b: (isize, isize), c: (isize, isize), px: P) where [(); W * H]: {
        let min = (a.0.min(b.0).min(c.0).max(0), a.1.min(b.1).min(c.1).max(0));
        let max = (a.0.max(b.0).max(c.0).min(W as isize), a.1.max(b.1).max(c.1).min(H as isize));

        let mut ptr = unsafe { VolGrid2d::<P, Safe, Safe, W, H>::new(self.0).into_block::<{ W * H }>().as_mut_ptr() };

        let inside = |a: (isize, isize), b: (isize, isize)| {
            let d1 = (b.0 - a.0) * (min.1 - a.1);
            let d2 = (b.1 - a.1) * (min.0 - a.0);
            let dx = a.1 - b.1;
            let dy = b.0 - a.0;
            let dnext = dy - dx * (max.0 - min.0);
            (d1 - d2, dx, dy, dnext)
        };

        let (mut inside_ab, dx_ab, dy_ab, dn_ab) = inside(a, b);
        let (mut inside_bc, dx_bc, dy_bc, dn_bc) = inside(b, c);
        let (mut inside_ca, dx_ca, dy_ca, dn_ca) = inside(c, a);

        let mut ptr = unsafe { ptr.offset(min.1 * W as isize + min.0) };
        let skip = W as isize - (max.0 - min.0);

        for y in min.1..max.1 {
            for x in min.0..max.0 {
                if (inside_ab | inside_bc | inside_ca) >= 0 {
                    // Always within bounds
                    unsafe { ptr.write(px); }
                }

                inside_ab += dx_ab;
                inside_bc += dx_bc;
                inside_ca += dx_ca;
                ptr = unsafe { ptr.add(1) };
            }

            inside_ab += dn_ab;
            inside_bc += dn_bc;
            inside_ca += dn_ca;
            ptr = unsafe { ptr.offset(skip) };
        }

        // for y in min.1..max.1 {
        //     let mut from = -9999;
        //     let mut until = 9999;
        //     if dx_ab > 0 { from = from.max(-inside_ab / dx_ab); } else if dx_ab < 0 { until = until.min(-inside_ab / dx_ab); }
        //     if dx_bc > 0 { from = from.max(-inside_bc / dx_bc); } else if dx_bc < 0 { until = until.min(-inside_bc / dx_bc); }
        //     if dx_ca > 0 { from = from.max(-inside_ca / dx_ca); } else if dx_ca < 0 { until = until.min(-inside_ca / dx_ca); }

        //     let mut ptr = unsafe { ptr.offset(y * W as isize + min.0 + from) };

        //     for _ in from..until {
        //         // Always within bounds
        //         unsafe { ptr.write(px); }
        //         ptr = unsafe { ptr.add(1) };
        //     }

        //     inside_ab += dy_ab;
        //     inside_bc += dy_bc;
        //     inside_ca += dy_ca;
        // }
    }
}

#[no_mangle]
#[link_section = ".iwram"]
extern "C" fn main() -> ! {
    let mut logger = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info).unwrap();

    writeln!(logger, "Starting...").unwrap();

    // Enable vblank
    DISPSTAT.write(DisplayStatus::new()
        .with_irq_vblank(true));
    IE.write(IrqBits::VBLANK);
    IME.write(true);

    // Enable clock
    TIMER2_CONTROL.write(TimerControl::new()
        .with_scale(TimerScale::_1024)
        .with_enabled(true));

    let mut flip = true;
    let mut i = 0;
    loop {
        let frame_start = TIMER2_COUNT.read();

        DISPCNT.write(DisplayControl::new()
            .with_video_mode(VideoMode::_5)
            .with_show_frame1(flip)
            .with_show_bg2(true));
        flip = !flip;

        BG2PA.write(Fixed::<i16, 8>::from_raw(/*171*/137));
        BG2PD.write(Fixed::<i16, 8>::from_raw(/*207*/167));

        let fb = Fb::<Color, 160, 128>::new(VIDEO5_VRAM.get_frame(flip as usize).unwrap());

        fb.clear(Color::BLUE);

        let swing = ((i as isize % 32) - 16).abs() / 2;
        for x in 0..16 {
            for y in 0..12 {
                fb.put_polygon(
                    (0 + x * 8, 0 + y * 8 + swing),
                    (8 + x * 8, 8 + y * 8 + swing),
                    (0 + x * 8, 8 + y * 8 + swing),
                    Color::WHITE,
                );
                fb.put_polygon(
                    (0 + x * 8, 0 + y * 8 + swing),
                    (8 + x * 8, 0 + y * 8 + swing),
                    (8 + x * 8, 8 + y * 8 + swing),
                    Color::RED,
                );
            }
        }
        let swing = ((i as isize % 32) - 16).abs() * 2;
        // fb.put_polygon(
        //     (10 + swing, 10),
        //     (130, 32 + swing),
        //     (40 - swing, 95),
        //     Color::GREEN,
        // );

        let frame_end = TIMER2_COUNT.read();
        writeln!(logger, "FPS = {}", (16_780_000 / 1024) / frame_end.saturating_sub(frame_start).max(1) as u32);

        VBlankIntrWait();
        i += 1;
    }
}
