use super::*;

#[derive(Copy, Clone)]
pub struct Fb(*mut Color);

impl Fb {
    pub const W: usize = 120;
    pub const H: usize = 80;
    // pub const W: usize = 160;
    // pub const H: usize = 128;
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

    #[inline(always)]
    pub unsafe fn ptr_at(self, x: usize, y: usize) -> *mut Color {
        self.0.add(Self::STRIDE * y + x)
    }

    #[link_section = ".iwram"]
    #[inline]
    #[instruction_set(arm::a32)]
    pub fn put_tri(
        self,
        a: (i32, i32),
        b: (i32, i32),
        c: (i32, i32),
        a_z: Fp,
        b_z: Fp,
        c_z: Fp,
        px: Color,
        metrics: &mut Metrics,
    ) {
        #[inline(always)]
        fn edge(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> i32 {
            (c.1 - a.1) * (b.0 - a.0) - (c.0 - a.0) * (b.1 - a.1)
        }

        let area = edge(a, b, c);

        // Backface culling
        if area <= 0 {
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

        let (mut edge_c, dx_c, dy_c) = inside(a, b, min);
        let dn_c = dy_c - dx_c * w;
        let (mut edge_a, dx_a, dy_a) = inside(b, c, min);
        let dn_a = dy_a - dx_a * w;
        let (mut edge_b, dx_b, dy_b) = inside(c, a, min);
        let dn_b = dy_b - dx_b * w;

        // Boundary condition: make sure we don't underdraw on the positive edges, leading to gaps
        edge_c += dx_c.max(0);
        edge_a += dx_a.max(0);
        edge_b += dx_b.max(0);
        edge_c += dy_c.max(0);
        edge_a += dy_a.max(0);
        edge_b += dy_b.max(0);

        let mut ptr = unsafe { self.ptr_at(min.0 as usize, min.1 as usize) };
        let box_end = unsafe { self.ptr_at(min.0 as usize, (min.1 + h) as usize) };

        let line_skip = Self::STRIDE as isize - w as isize;

        let div = (256 * 256) / area.min(256 * 256);

        // black_box((ptr, box_end, edge_c, edge_a, edge_b, line_skip));

        while ptr != box_end {
            let row_end = unsafe { ptr.add(w as usize) };

            while ptr != row_end {
                if (edge_c | edge_a | edge_b) >= 0 {
                    let wa = edge_a * div;
                    let wb = edge_b * div;
                    let wc = edge_c * div;

                    let z =
                        a_z * Fp::from_raw(wa) + b_z * Fp::from_raw(wb) + c_z * Fp::from_raw(wc);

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

                edge_c += dx_c;
                edge_a += dx_a;
                edge_b += dx_b;
            }

            edge_c += dn_c;
            edge_a += dn_a;
            edge_b += dn_b;
            ptr = unsafe { ptr.offset(line_skip) };
        }
    }

    #[link_section = ".iwram"]
    #[inline]
    #[instruction_set(arm::a32)]
    pub fn render_tri_part(
        self,
        a: Vec3<Fp>,
        b: Vec3<Fp>,
        c: Vec3<Fp>,
        color: Color,
        metrics: &mut Metrics,
    ) {
        let to_px = |p: Vec3<Fp>| {
            // SAFETY: We already clipped anything off-screen
            let stretch_x = unsafe { recip::<{ Self::HALF_W }>(p.z.int()) };
            let stretch_y = unsafe { recip::<{ -Self::HALF_H }>(p.z.int()) };

            (
                (p.x * stretch_x).int() + Fb::HALF_W,
                (p.y * stretch_y).int() + Fb::HALF_H,
            )
        };

        self.put_tri(to_px(a), to_px(b), to_px(c), a.z, b.z, c.z, color, metrics);

        metrics.polygons_drawn.count(1);
    }

    #[link_section = ".iwram"]
    #[inline]
    #[instruction_set(arm::a32)]
    pub fn render_tri(
        self,
        a: Vec3<Fp>,
        b: Vec3<Fp>,
        c: Vec3<Fp>,
        color: Color,
        metrics: &mut Metrics,
    ) {
        const NEAR: Fp = Fp::from_f32(2.0);
        const FAR: Fp = Fp::from_f32(256.0);

        if a.z > FAR || b.z > FAR || c.z > FAR {
            return;
        }

        fn intersect_near(a: Vec3<Fp>, b: Vec3<Fp>) -> Vec3<Fp> {
            //let frac = (b.z - a.z).to_raw() / 64;//.clamp(-1024, 1024);
            // TODO: Remove this division
            let t = (NEAR - a.z) / (b.z - a.z); // * unsafe { recip::<4>(frac) };
            Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, NEAR)
        }

        match (a.z >= NEAR, b.z >= NEAR, c.z >= NEAR) {
            // All behind near plane
            (false, false, false) => {}
            // All in front of near plane
            (true, true, true) => self.render_tri_part(a, b, c, color, metrics),
            // One in front of near plane
            (true, false, false) => self.render_tri_part(
                a,
                intersect_near(a, b),
                intersect_near(a, c),
                color,
                metrics,
            ),
            (false, true, false) => self.render_tri_part(
                intersect_near(a, b),
                b,
                intersect_near(b, c),
                color,
                metrics,
            ),
            (false, false, true) => self.render_tri_part(
                intersect_near(a, c),
                intersect_near(b, c),
                c,
                color,
                metrics,
            ),
            // Two in front of near plane
            (false, true, true) => {
                let ab = intersect_near(a, b);
                self.render_tri_part(ab, b, c, color, metrics);
                self.render_tri_part(ab, c, intersect_near(a, c), color, metrics);
            }
            (true, false, true) => {
                let bc = intersect_near(b, c);
                self.render_tri_part(bc, c, a, color, metrics);
                self.render_tri_part(bc, a, intersect_near(a, b), color, metrics);
            }
            (true, true, false) => {
                let ca = intersect_near(c, a);
                self.render_tri_part(ca, a, b, color, metrics);
                self.render_tri_part(ca, b, intersect_near(b, c), color, metrics);
            }
        }
    }
}
