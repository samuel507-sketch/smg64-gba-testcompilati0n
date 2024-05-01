use super::*;

#[derive(Copy, Clone)]
pub struct Fb(*mut Color);

impl Fb {
    pub const W: usize = 120;
    pub const H: usize = 80;
    pub const STRIDE: usize = 160;
    pub const ROWS: usize = 128;

    pub const HALF_W: i32 = Self::W as i32 / 2;
    pub const HALF_H: i32 = Self::H as i32 / 2;

    pub fn new(grid: VolGrid2d<Color, Safe, Safe, { Self::STRIDE }, { Self::ROWS }>) -> Self {
        let ptr = unsafe {
            VolGrid2d::<Color, Safe, Safe, { Self::STRIDE }, { Self::ROWS }>::new(grid.as_usize())
                .into_block::<{ Self::STRIDE * Self::ROWS }>()
                .as_mut_ptr()
        };
        Self(ptr)
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    pub fn clear(&self, px: Color) {
        unsafe {
            // (0..W * H).for_each(|i| self.0.add(i).write_volatile(px));

            static mut DMA_SRC: GbaCell<Color> = GbaCell::new(Color::WHITE);
            DMA_SRC.write(px);

            DMA3_SRC.write(core::ptr::addr_of!(DMA_SRC) as *const _);
            DMA3_DEST.write(self.0 as *mut _);
            DMA3_COUNT.write((Self::STRIDE * Self::H) as u16);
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
        metrics: &mut Metrics,
    ) {
        #[inline(always)]
        fn edge(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> i32 {
            (c.1 - a.1) * (b.0 - a.0) - (c.0 - a.0) * (b.1 - a.1)
        }

        let area = edge(a, b, c);

        // Backface culling
        if area < 0 {
            return;
        }

        let min = (a.0.min(b.0).min(c.0).max(0), a.1.min(b.1).min(c.1).max(0));
        let max = (
            a.0.max(b.0).max(c.0).min(Self::W as i32),
            a.1.max(b.1).max(c.1).min(Self::H as i32),
        );

        let w = max.0 - min.0;
        let h = max.1 - min.1;

        // Offscreen culling
        if (w | h) < 0 {
            return;
        }

        #[inline(always)]
        fn inside(a: (i32, i32), b: (i32, i32), p: (i32, i32)) -> (i32, i32, i32) {
            let dx = a.1 - b.1;
            let dy = b.0 - a.0;
            let d1 = (p.1 - a.1) * dy;
            let d2 = (p.0 - a.0) * dx;
            (d1 + d2, dx, dy)
        }

        let (mut inside_c, dx_c, dy_c) = inside(a, b, min);
        let dn_c = dy_c - dx_c * w;
        let (mut inside_a, dx_a, dy_a) = inside(b, c, min);
        let dn_a = dy_a - dx_a * w;
        let (mut inside_b, dx_b, dy_b) = inside(c, a, min);
        let dn_b = dy_b - dx_b * w;

        // Boundary condition: make sure we don't underdraw on the positive edges, leading to gaps
        inside_c += dx_c.max(0);
        inside_a += dx_a.max(0);
        inside_b += dx_b.max(0);
        inside_c += dy_c.max(0);
        inside_a += dy_a.max(0);
        inside_b += dy_b.max(0);

        let mut ptr = unsafe {
            self.0
                .offset((min.1 * Self::STRIDE as i32 + min.0) as isize)
        };
        let line_skip = Self::STRIDE as isize - w as isize;

        let box_end = unsafe { ptr.add(Self::STRIDE * h as usize) };

        while ptr != box_end {
            let row_end = unsafe { ptr.add(w as usize) };

            while ptr != row_end {
                if (inside_c | inside_a | inside_b) >= 0 {
                    unsafe {
                        // Always within bounds
                        ptr.write_volatile(px);
                    }
                    metrics.pixels_drawn.count(1);
                }

                metrics.pixels_tested.count(1);

                unsafe {
                    ptr = ptr.add(1);
                }

                inside_c += dx_c;
                inside_a += dx_a;
                inside_b += dx_b;
            }

            inside_c += dn_c;
            inside_a += dn_a;
            inside_b += dn_b;
            ptr = unsafe { ptr.offset(line_skip) };
        }
    }
}
