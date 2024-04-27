#![feature(generic_const_exprs)]

#![no_std]
#![no_main]

use gba::prelude::*;
use core::{
    hint::black_box,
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

#[derive(Copy, Clone)]
struct Fb<const W: usize, const H: usize>(*mut Color);

impl<const W: usize, const H: usize> Fb<W, H> {
    pub fn new(grid: VolGrid2d<Color, Safe, Safe, W, H>) -> Self
    where
        [(); W * H]:
    {
        let ptr = unsafe { VolGrid2d::<Color, Safe, Safe, W, H>::new(grid.as_usize())
            .into_block::<{ W * H }>()
            .as_mut_ptr() };
        Self(ptr)
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    pub fn clear(&self, px: Color) {
        unsafe {
            // (0..W * H).for_each(|i| self.0.add(i).write_volatile(px));

            #[repr(align(32))]
            struct DmaData(Color);
            static mut DMA_SRC: DmaData= DmaData(Color::WHITE);
            unsafe { DMA_SRC.0 = px; }

            DMA3_SRC.write(&DMA_SRC as *const _ as *const _);
            DMA3_DEST.write(self.0 as *mut _);
            DMA3_COUNT.write((W * H) as u16);
            DMA3_CONTROL.write(DmaControl::new()
                .with_dest_addr_control(DestAddrControl::Increment)
                .with_src_addr_control(SrcAddrControl::Fixed)
                .with_transfer_32bit(false)
                .with_start_time(DmaStartTime::Immediate)
                .with_enabled(true));
        }
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    pub unsafe fn put(&self, x: usize, y: usize, px: Color) {
        unsafe {
            self.0.add(W * y + x).write_volatile(px);
        }
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    #[instruction_set(arm::a32)]
    pub fn put_polygon(
        self,
        a: (isize, isize),
        b: (isize, isize),
        c: (isize, isize),
        px: Color,
    ) {
        let min = (a.0.min(b.0).min(c.0).max(0), a.1.min(b.1).min(c.1).max(0));
        let max = (a.0.max(b.0).max(c.0).min(W as isize), a.1.max(b.1).max(c.1).min(H as isize));

        let mut ptr = self.0;

        let inside = |a: (isize, isize), b: (isize, isize), p: (isize, isize)| {
            let d1 = (b.0 - a.0) * (p.1 - a.1);
            let d2 = (b.1 - a.1) * (p.0 - a.0);
            let dx = a.1 - b.1;
            let dy = b.0 - a.0;
            let dnext = dy - dx * (max.0 - min.0);
            (d1 - d2, dx, dy, dnext)
        };

        // Backface culling
        if inside(a, b, c).0 <= 0 {
            return;
        }

        let (mut inside_ab, dx_ab, dy_ab, dn_ab) = inside(a, b, min);
        let (mut inside_bc, dx_bc, dy_bc, dn_bc) = inside(b, c, min);
        let (mut inside_ca, dx_ca, dy_ca, dn_ca) = inside(c, a, min);

        let mut inside_ab_bc = ((inside_ab + 0x8000) << 16) | (inside_bc + 0x8000);
        let mut dx_ab_bc = dx_ab * (1 << 16) + dx_bc;
        let mut dn_ab_bc = dn_ab * (1 << 16) + dn_bc;
        let mut inside_ca2 = ((inside_ca + 0x8000) << 16) | (/*inside_bc +*/ 0x8000);
        let mut dx_ca2 = dx_ca * (1 << 16) + dx_ca;
        let mut dn_ca2 = dn_ca * (1 << 16) + dn_ca;

        let mut ptr = unsafe { ptr.offset(min.1 * W as isize + min.0) };
        let skip = W as isize - (max.0 - min.0);

        for y in min.1..max.1 {
            for x in min.0..max.0 {
                if /*inside_ab_bc as usize & inside_ca2 as usize & 0x80008000 == 0x80008000*/ (inside_ab | inside_bc | inside_ca) >= 0 {
                    // Always within bounds
                    unsafe { ptr.write_volatile(px); }
                }

                inside_ab += dx_ab;
                inside_bc += dx_bc;
                inside_ca += dx_ca;
                inside_ab_bc += dx_ab_bc;
                inside_ca2 += dx_ca2;
                ptr = unsafe { ptr.add(1) };
            }

            inside_ab += dn_ab;
            inside_bc += dn_bc;
            inside_ca += dn_ca;
            inside_ab_bc += dn_ab_bc;
            inside_ca2 += dn_ca2;
            ptr = unsafe { ptr.offset(skip) };
        }
    }
}

#[no_mangle]
extern "C" fn main() -> ! {
    let mut logger = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info).unwrap();

    writeln!(logger, "Starting...").unwrap();

    writeln!(logger, "Polygon at {:?}", Fb::<160, 128>::put_polygon as fn(_, _, _, _, _));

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

        let fb = Fb::<160, 128>::new(VIDEO5_VRAM.get_frame(flip as usize).unwrap());

        fb.clear(Color::BLUE);

        let poly_start = TIMER2_COUNT.read();

        black_box(());
        let swing = ((i as isize % 32) - 16).abs() / 2;
        for x in 0..16 {
            for y in 0..12 {
                fb.put_polygon(
                    black_box((0 + x * 8, 0 + y * 8 + swing)),
                    black_box((8 + x * 8, 8 + y * 8 + swing)),
                    black_box((0 + x * 8, 8 + y * 8 + swing)),
                    black_box(Color::WHITE),
                );
                fb.put_polygon(
                    black_box((0 + x * 8, 0 + y * 8 + swing)),
                    black_box((8 + x * 8, 0 + y * 8 + swing)),
                    black_box((8 + x * 8, 8 + y * 8 + swing)),
                    black_box(Color::RED),
                );
            }
        }
        black_box(());
        let swing = ((i as isize % 32) - 16).abs() * 2;
        fb.put_polygon(
            (10 + swing, 10),
            (130, 32 + swing),
            (40 - swing, 95),
            Color::GREEN,
        );

        let frame_end = TIMER2_COUNT.read();
        let ms = (frame_end.saturating_sub(poly_start).max(1) as u32 * 1024) * 1000 / 16_780_000;
        let fps = (16_780_000 / 1024) / frame_end.saturating_sub(frame_start).max(1) as u32;
        writeln!(logger, "fps = {fps}, ms = {ms}");

        VBlankIntrWait();
        i += 1;
    }
}
