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
    #[inline(never)]
    #[instruction_set(arm::a32)]
    pub fn put_tri(
        self,
        a: (i32, i32),
        b: (i32, i32),
        c: (i32, i32),
        uv_a: Vec2<Fp>,
        uv_b: Vec2<Fp>,
        uv_c: Vec2<Fp>,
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
        if w < 1 || h < 1 {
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
        // edge_c += dx_c.max(0);
        // edge_a += dx_a.max(0);
        // edge_b += dx_b.max(0);
        // edge_c += dy_c.max(0);
        // edge_a += dy_a.max(0);
        // edge_b += dy_b.max(0);

        let mut ptr = unsafe { self.ptr_at(min.0 as usize, min.1 as usize) as *mut u16 };
        let box_end = unsafe { self.ptr_at(min.0 as usize, (min.1 + h) as usize) as *mut u16 };

        let line_skip = Self::STRIDE as isize - w as isize;

        // The color word gets negated to indicate that this pixel has been written to
        // We do this to prevent overdraw, and because on the GBA the top two color bits go unused so they can be
        // treated as a sign bit
        let px_data = px.0 | 0x8000;

        const BITS: u32 = 12;

        let div = Fp::<BITS>::one() / Fp::<BITS>::from_i32(area);
        let uv_a =
            uv_a.map(|e| Fp::<BITS>::from_i32((e * Fp::from_i32(256)).int()) / Fp::from_i32(256));
        let uv_b =
            uv_b.map(|e| Fp::<BITS>::from_i32((e * Fp::from_i32(256)).int()) / Fp::from_i32(256));
        let uv_c =
            uv_c.map(|e| Fp::<BITS>::from_i32((e * Fp::from_i32(256)).int()) / Fp::from_i32(256));

        // black_box((ptr, box_end, edge_c, edge_a, edge_b, line_skip));

        let wa_dx = Fp::<BITS>::from_i32(dx_a) * div;
        let wb_dx = Fp::<BITS>::from_i32(dx_b) * div;
        let wc_dx = Fp::<BITS>::from_i32(dx_c) * div;
        let wa_dn = Fp::<BITS>::from_i32(dn_a) * div;
        let wb_dn = Fp::<BITS>::from_i32(dn_b) * div;
        let wc_dn = Fp::<BITS>::from_i32(dn_c) * div;

        let mut wa = Fp::<BITS>::from_i32(edge_a) * div;
        let mut wb = Fp::<BITS>::from_i32(edge_b) * div;
        let mut wc = Fp::<BITS>::from_i32(edge_c) * div;
        let mut uv = uv_a * wa + uv_b * wb + uv_c * wc;
        let uv_dx = uv_a * wa_dx + uv_b * wb_dx + uv_c * wc_dx;
        let uv_dn = uv_a * wa_dn + uv_b * wb_dn + uv_c * wc_dn;

        let mut printed = false;
        // logln!("{:?} / {:?} = {:?}", Fp::<8>::from_i32(edge_a), Fp::<8>::from_i32(area), Fp::<8>::from_i32(edge_a) / Fp::<8>::from_i32(area));

        while ptr != box_end {
            let row_end = unsafe { ptr.add(w as usize) };

            while ptr != row_end {
                let old_px = unsafe { (ptr as *mut i16).read() };
                if old_px >= 0 {
                    if (edge_a | edge_b | edge_c) >= 0 {
                        // if !printed {
                        //     logln!("wa = {wa:?}, wb = {wb:?}, wc = {wc:?}, edge_a = {edge_a:?}, edge_b = {edge_b:?}, edge_c = {edge_c:?}, area = {:?}, div = {div:?}, one = {:?}", Fp::<16>::from_i32(area), Fp::<16>::one());
                        //     printed = true;
                        // }

                        // let wa = edge_a * div;
                        // let wb = edge_b * div;
                        // let wc = edge_c * div;

                        // let wa = Fp::<BITS>::from_i32(edge_a) * div;
                        // let wb = Fp::<BITS>::from_i32(edge_b) * div;
                        // let wc = Fp::<BITS>::from_i32(edge_c) * div;
                        // let uv = uv_a * wa + uv_b * wb + uv_c * wc;
                        // let uv = Fp::from_i32(a.0) * wa + Fp::from_i32(b.0) * wb + Fp::from_i32(c.0) * wc;

                        let uv = (uv * Fp::from_i32(256)).map(|e| e.int() as u8);
                        let px_data = if false {
                            //(uv.x.int() as u16 ^ uv.y.int() as u16) & 1 == 0 {
                            // px_data
                            Color::new()
                                .with_red((uv.x as u16) / 8)
                                .with_green((uv.y as u16) / 8)
                                .0
                                | 0x8000
                        } else {
                            px_data
                        };

                        // let z =
                        //     a_z * Fp::from_raw(wa) + b_z * Fp::from_raw(wb) + c_z * Fp::from_raw(wc);

                        // Always within bounds
                        unsafe {
                            ptr.write_volatile(px_data);
                        }
                        metrics.pixels_drawn.count(1);
                    }
                }

                metrics.pixels_tested.count(1);

                edge_a += dx_a;
                edge_b += dx_b;
                edge_c += dx_c;
                uv += uv_dx;
                // wa += wa_dx;
                // wb += wb_dx;
                // wc += wc_dx;
                ptr = unsafe { ptr.add(1) };
            }

            edge_a += dn_a;
            edge_b += dn_b;
            edge_c += dn_c;
            uv += uv_dn;
            // wa += wa_dn;
            // wb += wb_dn;
            // wc += wc_dn;
            ptr = unsafe { ptr.offset(line_skip) };
        }

        // while ptr != box_end {
        //     let mut start_ptr = ptr;
        //     let mut end_ptr = unsafe { start_ptr.add(w as usize) };

        //     let mut edge_a_start = edge_a;
        //     let mut edge_b_start = edge_b;
        //     let mut edge_c_start = edge_c;
        //     loop {
        //         if (edge_a_start | edge_b_start | edge_c_start) >= 0 || start_ptr == end_ptr {
        //             break;
        //         }
        //         edge_a_start += dx_a;
        //         edge_b_start += dx_b;
        //         edge_c_start += dx_c;
        //         start_ptr = unsafe { start_ptr.add(1) };
        //     }

        //     let mut edge_a_end = edge_a + dx_a * w;
        //     let mut edge_b_end = edge_b + dx_b * w;
        //     let mut edge_c_end = edge_c + dx_c * w;
        //     if start_ptr != end_ptr {
        //         loop {
        //             edge_a_end -= dx_a;
        //             edge_b_end -= dx_b;
        //             edge_c_end -= dx_c;
        //             end_ptr = unsafe { end_ptr.sub(1) };

        //             if (edge_a_end | edge_b_end | edge_c_end) >= 0 {
        //                 break;
        //             }
        //         }
        //     }

        //     while start_ptr != end_ptr {
        //         unsafe { start_ptr.write_volatile(px); }
        //         start_ptr = unsafe { start_ptr.add(1) };
        //     }

        //     // unsafe { gba::mem_fns::__aeabi_memset(start_ptr as _, end_ptr.offset_from(start_ptr) as usize * 2, px.0 as i32); }

        //     unsafe { start_ptr.write_volatile(px); }

        //     edge_c += dy_c;
        //     edge_a += dy_a;
        //     edge_b += dy_b;
        //     ptr = unsafe { ptr.add(Self::STRIDE) };
        // }
    }

    #[link_section = ".iwram"]
    #[inline]
    #[instruction_set(arm::a32)]
    pub fn render_tri_part(
        self,
        a: Vec3<Fp>,
        b: Vec3<Fp>,
        c: Vec3<Fp>,
        uv_a: Vec2<Fp>,
        uv_b: Vec2<Fp>,
        uv_c: Vec2<Fp>,
        color: Color,
        metrics: &mut Metrics,
    ) {
        let to_px = |p: Vec3<Fp>| {
            // SAFETY: We already clipped anything off-screen
            let stretch = unsafe { recip::<{ Self::HALF_W }>(p.z.int()) };

            (
                (p.x * stretch).int() + Fb::HALF_W,
                (p.y * stretch).int() + Fb::HALF_H,
            )
        };

        self.put_tri(
            to_px(a),
            to_px(b),
            to_px(c),
            uv_a,
            uv_b,
            uv_c,
            color,
            metrics,
        );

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
        uv_a: Vec2<Fp>,
        uv_b: Vec2<Fp>,
        uv_c: Vec2<Fp>,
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
            let t = (NEAR - a.z) / (b.z - a.z); // * unsafe { recip::<1>(b.z - a.z) };
            Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, NEAR)
        }

        match (a.z >= NEAR, b.z >= NEAR, c.z >= NEAR) {
            // All behind near plane
            (false, false, false) => {}
            // All in front of near plane
            (true, true, true) => self.render_tri_part(a, b, c, uv_a, uv_b, uv_c, color, metrics),
            // One in front of near plane
            (true, false, false) => self.render_tri_part(
                a,
                intersect_near(a, b),
                intersect_near(a, c),
                Vec2::zero(), // TODO
                Vec2::zero(), // TODO
                Vec2::zero(), // TODO
                color,
                metrics,
            ),
            (false, true, false) => self.render_tri_part(
                intersect_near(a, b),
                b,
                intersect_near(b, c),
                Vec2::zero(), // TODO
                Vec2::zero(), // TODO
                Vec2::zero(), // TODO
                color,
                metrics,
            ),
            (false, false, true) => self.render_tri_part(
                intersect_near(a, c),
                intersect_near(b, c),
                c,
                Vec2::zero(), // TODO
                Vec2::zero(), // TODO
                Vec2::zero(), // TODO
                color,
                metrics,
            ),
            // Two in front of near plane
            (false, true, true) => {
                let ab = intersect_near(a, b);
                self.render_tri_part(
                    ab,
                    b,
                    c,
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    color,
                    metrics,
                );
                self.render_tri_part(
                    ab,
                    c,
                    intersect_near(a, c),
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    color,
                    metrics,
                );
            }
            (true, false, true) => {
                let bc = intersect_near(b, c);
                self.render_tri_part(
                    bc,
                    c,
                    a,
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    color,
                    metrics,
                );
                self.render_tri_part(
                    bc,
                    a,
                    intersect_near(a, b),
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    color,
                    metrics,
                );
            }
            (true, true, false) => {
                let ca = intersect_near(c, a);
                self.render_tri_part(
                    ca,
                    a,
                    b,
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    color,
                    metrics,
                );
                self.render_tri_part(
                    ca,
                    b,
                    intersect_near(b, c),
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    Vec2::zero(), // TODO
                    color,
                    metrics,
                );
            }
        }
    }
}
