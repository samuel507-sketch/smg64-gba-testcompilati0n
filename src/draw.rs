use super::*;

#[derive(Copy, Clone)]
pub struct Fb<const W: usize, const H: usize, const STRIDE: usize>(*mut Color);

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
        metrics: &mut Metrics,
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

        let box_end = unsafe { ptr.add(STRIDE * h as usize) };

        while ptr != box_end {
            let row_end = unsafe { ptr.add(w as usize) };

            while ptr != row_end {
                if (inside_ab | inside_bc | inside_ca) >= 0 {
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
