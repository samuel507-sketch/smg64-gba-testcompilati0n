#![feature(generic_const_exprs, core_intrinsics)]
#![allow(incomplete_features)]
#![no_std]
#![no_main]

use common::{ModelPos, ModelTri};

use core::{
    fmt::Write,
    hint::black_box,
    intrinsics::{likely, unlikely},
};
use gba::prelude::*;

type Fp = Fixed<i32, 8>;

#[panic_handler]
fn panic_handler(info: &core::panic::PanicInfo) -> ! {
    if let Ok(mut logger) = MgbaBufferedLogger::try_new(MgbaMessageLevel::Fatal) {
        writeln!(logger, "{info:?}").ok();
    }
    loop {}
}

#[derive(Copy, Clone)]
struct Fb<const W: usize, const H: usize, const STRIDE: usize>(*mut Color);

impl<const W: usize, const H: usize, const STRIDE: usize> Fb<W, H, STRIDE> {
    pub fn new<const ROWS: usize>(grid: VolGrid2d<Color, Safe, Safe, STRIDE, ROWS>) -> Self
    where
        [(); STRIDE * ROWS]:,
    {
        let ptr = unsafe {
            VolGrid2d::<Color, Safe, Safe, STRIDE, ROWS>::new(grid.as_usize())
                .into_block::<{ STRIDE * ROWS }>()
                .as_mut_ptr()
        };
        Self(ptr)
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    pub fn clear(&self, px: Color) {
        unsafe {
            // (0..W * H).for_each(|i| self.0.add(i).write_volatile(px));

            #[repr(align(32))]
            struct DmaData(Color);
            static mut DMA_SRC: DmaData = DmaData(Color::WHITE);
            DMA_SRC.0 = px;

            DMA3_SRC.write(core::ptr::addr_of!(DMA_SRC) as *const _);
            DMA3_DEST.write(self.0 as *mut _);
            DMA3_COUNT.write((STRIDE * (H + 10)) as u16);
            DMA3_CONTROL.write(
                DmaControl::new()
                    .with_dest_addr_control(DestAddrControl::Increment)
                    .with_src_addr_control(SrcAddrControl::Fixed)
                    .with_transfer_32bit(false)
                    .with_start_time(DmaStartTime::Immediate)
                    .with_enabled(true),
            );
        }
    }

    /*
    #[link_section = ".iwram"]
    #[inline(never)]
    pub unsafe fn put(&self, x: usize, y: usize, px: Color) {
        unsafe {
            self.0.add(STRIDE * y + x).write_volatile(px);
        }
    }
    */

    #[link_section = ".iwram"]
    #[inline(never)]
    #[instruction_set(arm::a32)]
    pub fn put_polygon(
        self,
        a: (i32, i32),
        b: (i32, i32),
        c: (i32, i32),
        px: Color,
        draws: &mut usize,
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
        let max = (
            a.0.max(b.0).max(c.0).min(W as i32),
            a.1.max(b.1).max(c.1).min(H as i32),
        );

        let w = max.0 - min.0;
        let h = max.1 - min.1;

        // Offscreen culling
        if (w | h) < 0 {
            return;
        }

        // bc: Boundary condition: make sure we don't underfill on the positive edges

        let (mut inside_ab, dx_ab, dy_ab) = inside(a, b, min);
        let dn_ab = dy_ab - dx_ab * w;
        let (mut inside_bc, dx_bc, dy_bc) = inside(b, c, min);
        let dn_bc = dy_bc - dx_bc * w;
        let (mut inside_ca, dx_ca, dy_ca) = inside(c, a, min);
        let dn_ca = dy_ca - dx_ca * w;

        // Boundary condition: make sure we don't underdraw on the positive edges, leading to gaps
        inside_ab += dx_ab.max(0);
        inside_bc += dx_bc.max(0);
        inside_ca += dx_ca.max(0);
        inside_ab += dy_ab.max(0);
        inside_bc += dy_bc.max(0);
        inside_ca += dy_ca.max(0);

        let mut ptr = unsafe { self.0.offset((min.1 * STRIDE as i32 + min.0) as isize) };
        let line_skip = STRIDE as isize - w as isize;

        let mut row_end = unsafe { ptr.add(STRIDE * h as usize) };

        while ptr != row_end {
            let row_end = unsafe { ptr.add(w as usize) };

            while ptr != row_end {
                if (inside_ab | inside_bc | inside_ca) >= 0 {
                    unsafe {
                        // Always within bounds
                        ptr.write_volatile(px);
                    }
                    // *draws += 1;
                }

                unsafe {
                    ptr = ptr.add(1);
                }

                inside_ab += dx_ab;
                inside_bc += dx_bc;
                inside_ca += dx_ca;
            }

            inside_ab += dn_ab;
            inside_bc += dn_bc;
            inside_ca += dn_ca;
            ptr = unsafe { ptr.offset(line_skip) };
        }
    }
}

static CASTLE: [u8; 17500] = *include_bytes!("../processed/castle.data");

#[no_mangle]
#[link_section = ".iwram"]
extern "C" fn main() -> ! {
    let mut logger = MgbaBufferedLogger::try_new(MgbaMessageLevel::Info).unwrap();

    writeln!(logger, "Starting...").unwrap();

    let castle = bytemuck::cast_slice::<_, ModelTri>(&CASTLE[..]);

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

    let mut pos_x = 0.0;
    let mut pos_y = 0.0;
    let mut angle = 1.0;
    let mut scale = 1.8;

    loop {
        let mut draws = 0;

        let keys = KEYINPUT.read();

        DISPCNT.write(
            DisplayControl::new()
                .with_video_mode(VideoMode::_5)
                .with_show_frame1(flip)
                .with_show_bg2(true),
        );
        flip = !flip;

        BG2PA.write(Fixed::<i16, 8>::from_raw(/*171*/ 137));
        BG2PD.write(Fixed::<i16, 8>::from_raw(/*207*/ 154));

        let fb = Fb::<128, 96, 160>::new(VIDEO5_VRAM.get_frame(flip as usize).unwrap());

        fb.clear(Color::GREEN);

        if keys.left() {
            angle += 0.1;
        }
        if keys.right() {
            angle -= 0.1;
        }
        if keys.up() {
            scale *= 1.03;
        }
        if keys.down() {
            scale /= 1.03;
        }

        // let angle = tick as f32 * 0.1;
        // let angle = 1.3;

        use core::f32::consts::TAU;
        use micromath::F32Ext;
        let to_fp = |x| Fp::from_raw((x * 256.0) as i32);
        let dir_x = (angle.sin(), angle.cos());
        let dir_z = ((angle + TAU / 4.0).sin(), (angle + TAU / 4.0).cos());

        if keys.up() {
            pos_x += dir_z.0;
            pos_y += dir_z.1;
        }

        let render_start = black_box(TIMER2_COUNT.read());

        let (ox, oy, oz) = black_box((
            Fp::wrapping_from(64),
            Fp::wrapping_from(0),
            Fp::wrapping_from(48),
        ));
        let (vx, vy, vz) = black_box((
            (to_fp(dir_x.0 * scale), to_fp(0.0), to_fp(dir_x.1 * scale)),
            (to_fp(0.0), to_fp(scale), to_fp(0.0)),
            (
                to_fp(dir_z.0 * scale),
                to_fp(-0.65 * scale),
                to_fp(dir_z.1 * scale),
            ),
        ));

        for tri in &*castle {
            if (tri.a.x - tri.b.x).abs() > 10000 {
                continue;
            }
            let transform = |p: ModelPos| {
                let p = (
                    Fp::from_raw(p.x as i32 * 2),
                    Fp::from_raw(p.y as i32 * 2),
                    Fp::from_raw(p.z as i32 * 2),
                );
                (
                    vx.0 * p.0 + vx.1 * p.1 + vx.2 * p.2 + ox,
                    vy.0 * p.0 + vy.1 * p.1 + vy.2 * p.2 + oy,
                    vz.0 * p.0 + vz.1 * p.1 + vz.2 * p.2 + oz,
                )
            };

            let a = transform(tri.a);
            let b = transform(tri.b);
            let c = transform(tri.c);

            fb.put_polygon(
                (a.0.into_raw() >> 8, a.2.into_raw() >> 8),
                (c.0.into_raw() >> 8, c.2.into_raw() >> 8),
                (b.0.into_raw() >> 8, b.2.into_raw() >> 8),
                Color(tri.color),
                // Color::BLACK
                //     .with_red((tri.a.y + 000) as u16 / 10)
                //     .with_green((tri.a.x + 000) as u16 / 10)
                //     .with_blue((tri.a.z + 000) as u16 / 10),
                &mut draws,
            );
        }

        // let swing = ((tick as isize % 32) - 16).abs() * 2;
        // fb.put_polygon(
        //     (0, 0),
        //     (128, 0),
        //     (0, 96),
        //     Color::GREEN,
        // );

        let render_end = black_box(TIMER2_COUNT.read());

        // VBlankIntrWait();
        tick += 1;

        let frame_end = black_box(TIMER2_COUNT.read());
        if tick % 8 == 0 {
            let ms = ((render_end.saturating_sub(render_start).max(1) as u32 * 1024 * 1000)
                / (16_780_000 / 1000)) as f32
                * 0.001;
            let fps = (16_780_000 / 1024) / frame_end.saturating_sub(last_frame).max(1) as u32;
            writeln!(logger, "fps = {fps}, ms = {ms}").unwrap();
            writeln!(logger, "draws = {draws}, ideal = {}", 128 * 96).unwrap();
        }
        last_frame = frame_end;
    }
}
