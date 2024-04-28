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

            DMA3_SRC.write(core::ptr::addr_of!(DMA_SRC) as *const _);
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
        a: (i32, i32),
        b: (i32, i32),
        c: (i32, i32),
        px: Color,
    ) {
        let inside = |a: (i32, i32), b: (i32, i32), p: (i32, i32)| {
            let d1 = (b.0 - a.0) * (p.1 - a.1);
            let d2 = (b.1 - a.1) * (p.0 - a.0);
            let dx = a.1 - b.1;
            let dy = b.0 - a.0;
            (d1 - d2, dx, dy)
        };

        // Backface culling
        if inside(a, b, c).0 <= 0 {
            return;
        }

        let min = (a.0.min(b.0).min(c.0).max(0), a.1.min(b.1).min(c.1).max(0));
        let max = (a.0.max(b.0).max(c.0).min(W as i32), a.1.max(b.1).max(c.1).min(H as i32));

        // Offscreen culling
        if max.0 <= min.0 || max.1 <= min.1 {
            return;
        }

        let mut ptr = self.0;

        let (mut inside_ab, dx_ab, dy_ab) = inside(a, b, min);
        let dn_ab = dy_ab - dx_ab * (max.0 - min.0);
        let (mut inside_bc, dx_bc, dy_bc) = inside(b, c, min);
        let dn_bc = dy_bc - dx_bc * (max.0 - min.0);
        let (mut inside_ca, dx_ca, dy_ca) = inside(c, a, min);
        let dn_ca = dy_ca - dx_ca * (max.0 - min.0);

        let mut inside_ab_bc = ((inside_ab + 0x8000) << 16) | (inside_bc + 0x8000);
        let mut dx_ab_bc = dx_ab * (1 << 16) + dx_bc;
        let mut dn_ab_bc = dn_ab * (1 << 16) + dn_bc;
        let mut inside_ca2 = ((inside_ca + 0x8000) << 16) | (/*inside_bc +*/ 0x8000);
        let mut dx_ca2 = dx_ca * (1 << 16) + dx_ca;
        let mut dn_ca2 = dn_ca * (1 << 16) + dn_ca;

        let mut ptr = unsafe { ptr.offset((min.1 * W as i32 + min.0) as isize) };
        let line_skip = W as isize - (max.0 - min.0) as isize;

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
            ptr = unsafe { ptr.offset(line_skip) };
        }
    }
}

static mut CASTLE: [u8; 15750] = *include_bytes!("../processed/castle.data");

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
struct ModelPos {
    x: i16,
    y: i16,
    z: i16,
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
struct ModelTri {
    a: ModelPos,
    b: ModelPos,
    c: ModelPos,
}

#[no_mangle]
#[link_section = ".iwram"]
extern "C" fn main() -> ! {
    let mut logger = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info).unwrap();

    writeln!(logger, "Starting...").unwrap();

    let castle = bytemuck::cast_slice_mut::<_, ModelTri>(unsafe { &mut CASTLE });
    castle.sort_unstable_by_key(|t| t.a.y);

    for tri in &castle[..30] {
        writeln!(logger, "Tri: {tri:?}");
    }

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
    let mut tick = 0;
    let mut last_frame = TIMER2_COUNT.read();
    loop {
        DISPCNT.write(DisplayControl::new()
            .with_video_mode(VideoMode::_5)
            .with_show_frame1(flip)
            .with_show_bg2(true));
        flip = !flip;

        BG2PA.write(Fixed::<i16, 8>::from_raw(/*171*/137));
        BG2PD.write(Fixed::<i16, 8>::from_raw(/*207*/167));

        let fb = Fb::<160, 128>::new(VIDEO5_VRAM.get_frame(flip as usize).unwrap());

        fb.clear(Color::BLUE);

        let render_start = black_box(TIMER2_COUNT.read());

        let swing = ((tick as isize % 32) - 16).abs() / 2;
        // for x in 0..16 {
        //     for y in 0..12 {
        //         fb.put_polygon(
        //             black_box((0 + x * 8, 0 + y * 8 + swing)),
        //             black_box((8 + x * 8, 8 + y * 8 + swing)),
        //             black_box((0 + x * 8, 8 + y * 8 + swing)),
        //             black_box(Color::WHITE),
        //         );
        //         fb.put_polygon(
        //             black_box((0 + x * 8, 0 + y * 8 + swing)),
        //             black_box((8 + x * 8, 0 + y * 8 + swing)),
        //             black_box((8 + x * 8, 8 + y * 8 + swing)),
        //             black_box(Color::RED),
        //         );
        //     }
        // }

        type Fp = Fixed<i32, 8>;

        use micromath::F32Ext;
        use core::f32::consts::TAU;

        let to_fp = |x| Fp::from_raw((x * 256.0) as i32);
        let dir_x = ((tick as f32 * 0.1).sin(), (tick as f32 * 0.1).cos());
        let dir_z = ((tick as f32 * 0.1 + TAU / 4.0).sin(), (tick as f32 * 0.1 + TAU / 4.0).cos());

        let (ox, oy, oz) = black_box((
            Fp::wrapping_from(64 + swing as i32),
            Fp::wrapping_from(0),
            Fp::wrapping_from(48),
        ));
        let (vx, vy, vz) = black_box((
            (to_fp(dir_x.0), Fp::wrapping_from(0), to_fp(dir_x.1)),
            (Fp::wrapping_from(0), Fp::wrapping_from(1), Fp::wrapping_from(0)),
            (to_fp(dir_z.0), Fp::wrapping_from(0), to_fp(dir_z.1)),
        ));

        for tri in &*castle {
            let transform = |p: ModelPos| {
                let p = (Fp::from_raw(p.x as i32 * 2), Fp::from_raw(p.y as i32 * 2), Fp::from_raw(p.z as i32 * 2));
                (
                    vx.0 * p.0 + vx.1 * p.1 + vx.2 * p.2 + ox,
                    //vy.0 * p.0 + vy.1 * p.1 + vy.2 * p.2 + oy,
                    vz.0 * p.0 + vz.1 * p.1 + vz.2 * p.2 + oz,
                )
            };

            let a = transform(tri.a);
            let b = transform(tri.b);
            let c = transform(tri.c);

            fb.put_polygon(
                (a.0.into_raw() >> 8, a.1.into_raw() >> 8),
                (c.0.into_raw() >> 8, c.1.into_raw() >> 8),
                (b.0.into_raw() >> 8, b.1.into_raw() >> 8),
                Color::BLACK
                    .with_red((tri.a.y + 000) as u16 / 10)
                    .with_green((tri.a.x + 000) as u16 / 10)
                    .with_blue((tri.a.z + 000) as u16 / 10),
            );
        }

        let swing = ((tick as isize % 32) - 16).abs() * 2;
        // fb.put_polygon(
        //     (10 + swing, 10),
        //     (130, 32 + swing),
        //     (40 - swing, 95),
        //     Color::GREEN,
        // );

        let render_end = black_box(TIMER2_COUNT.read());

        // VBlankIntrWait();
        tick += 1;

        let frame_end = black_box(TIMER2_COUNT.read());
        if tick % 8 == 0 {
            let ms = (render_end.saturating_sub(render_start).max(1) as u32 * 1024) * 1000 / 16_780_000;
            let fps = (16_780_000 / 1024) / frame_end.saturating_sub(last_frame).max(1) as u32;
            writeln!(logger, "fps = {fps}, ms = {ms}");
        }
        last_frame = frame_end;
    }
}
