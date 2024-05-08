use super::*;

#[derive(Copy, Clone)]
pub struct Fb(*mut Color);

const UV_BITS: u32 = 12;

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
        a: (Vec2<i32>, Fp),
        b: (Vec2<i32>, Fp),
        c: (Vec2<i32>, Fp),
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        tex: &Texture,
        px: Color,
        metrics: &mut Metrics,
    ) {
        #[inline(always)]
        fn edge(a: Vec2<i32>, b: Vec2<i32>, c: Vec2<i32>) -> i32 {
            (c.y - a.y) * (b.x - a.x) - (c.x - a.x) * (b.y - a.y)
        }

        let area = edge(a.0, b.0, c.0);

        // Backface culling
        if area <= 0 {
            return;
        }

        let min = Vec2::new(
            a.0.x.min(b.0.x).min(c.0.x).max(0),
            a.0.y.min(b.0.y).min(c.0.y).max(0),
        );
        let max = Vec2::new(
            a.0.x.max(b.0.x).max(c.0.x).min(Self::W as i32),
            a.0.y.max(b.0.y).max(c.0.y).min(Self::H as i32),
        );

        let w = max.x - min.x;
        let h = max.y - min.y;

        // Offscreen culling
        if w < 1 || h < 1 {
            return;
        }

        #[inline(always)]
        fn inside(a: Vec2<i32>, b: Vec2<i32>, p: Vec2<i32>) -> (i32, i32, i32) {
            let dx = a.y - b.y;
            let dy = b.x - a.x;
            let d1 = (p.y - a.y) * dy;
            let d2 = (p.x - a.x) * dx;
            (d1 + d2, dx, dy)
        }

        let (mut edge_c, dx_c, dy_c) = inside(a.0, b.0, min);
        let dn_c = dy_c - dx_c * w;
        let (mut edge_a, dx_a, dy_a) = inside(b.0, c.0, min);
        let dn_a = dy_a - dx_a * w;
        let (mut edge_b, dx_b, dy_b) = inside(c.0, a.0, min);
        let dn_b = dy_b - dx_b * w;

        // Boundary condition: make sure we don't underdraw on the positive edges, leading to gaps
        edge_c += dx_c.max(0);
        edge_a += dx_a.max(0);
        edge_b += dx_b.max(0);
        edge_c += dy_c.max(0);
        edge_a += dy_a.max(0);
        edge_b += dy_b.max(0);

        let mut ptr = unsafe { self.ptr_at(min.x as usize, min.y as usize) as *mut u16 };
        let box_end = unsafe { self.ptr_at(min.x as usize, (min.y + h) as usize) as *mut u16 };

        let line_skip = Self::STRIDE as isize - w as isize;

        // The color word gets negated to indicate that this pixel has been written to
        // We do this to prevent overdraw, and because on the GBA the top two color bits go unused so they can be
        // treated as a sign bit
        let px_data = px.0 | 0x8000;

        let div = Fp::<UV_BITS>::one() / Fp::<UV_BITS>::from_i32(area);
        // let uv_a =
        //     uv_a.map(|e| Fp::<UV_BITS>::from_i32((e * Fp::from_i32(256)).int()) / Fp::from_i32(256));
        // let uv_b =
        //     uv_b.map(|e| Fp::<UV_BITS>::from_i32((e * Fp::from_i32(256)).int()) / Fp::from_i32(256));
        // let uv_c =
        //     uv_c.map(|e| Fp::<UV_BITS>::from_i32((e * Fp::from_i32(256)).int()) / Fp::from_i32(256));

        // black_box((ptr, box_end, edge_c, edge_a, edge_b, line_skip));

        // let div = unsafe { recip::<32>(area.clamp(0, 2047)).conv() };
        let div = Fp::from_i32(32) / Fp::from_i32(area);

        let wa_dx = Fp::<UV_BITS>::from_i32(dx_a) * div;
        let wb_dx = Fp::<UV_BITS>::from_i32(dx_b) * div;
        let wc_dx = Fp::<UV_BITS>::from_i32(dx_c) * div;
        let wa_dn = Fp::<UV_BITS>::from_i32(dn_a) * div;
        let wb_dn = Fp::<UV_BITS>::from_i32(dn_b) * div;
        let wc_dn = Fp::<UV_BITS>::from_i32(dn_c) * div;

        let mut wa = Fp::<UV_BITS>::from_i32(edge_a) * div;
        let mut wb = Fp::<UV_BITS>::from_i32(edge_b) * div;
        let mut wc = Fp::<UV_BITS>::from_i32(edge_c) * div;
        // logln!("Hi, wa = {wa:?}, wb = {wb:?}, wc = {wc:?}");
        let mut uv = uv_a * wa + uv_b * wb + uv_c * wc;
        let uv_dx = uv_a * wa_dx + uv_b * wb_dx + uv_c * wc_dx;
        let uv_dn = uv_a * wa_dn + uv_b * wb_dn + uv_c * wc_dn;
        let mut z = a.1.conv() * wa + b.1.conv() * wb + c.1.conv() * wc;
        let z_dx = a.1.conv() * wa_dx + b.1.conv() * wb_dx + c.1.conv() * wc_dx;
        let z_dn = a.1.conv() * wa_dn + b.1.conv() * wb_dn + c.1.conv() * wc_dn;

        // let uv_a = uv_a * unsafe { recip::<32>(a.1.int().clamp(0, 2047)).conv() };
        // let uv_b = uv_b * unsafe { recip::<32>(b.1.int().clamp(0, 2047)).conv() };
        // let uv_c = uv_c * unsafe { recip::<32>(c.1.int().clamp(0, 2047)).conv() };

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

                        // let wa = Fp::<UV_BITS>::from_i32(edge_a) * div;
                        // let wb = Fp::<UV_BITS>::from_i32(edge_b) * div;
                        // let wc = Fp::<UV_BITS>::from_i32(edge_c) * div;
                        // let wc = Fp::one() - wa - wb;
                        // let uv = uv_a * wa + uv_b * wb + uv_c * wc;
                        // let uv = Fp::from_i32(a.0) * wa + Fp::from_i32(b.0) * wb + Fp::from_i32(c.0) * wc;

                        // let z_recip = unsafe { recip::<32>(z.int().clamp(0, 2047)).conv() };
                        // let uv = uv_a * wa// * z_recip
                        //     + uv_b * wb// * z_recip
                        //     + uv_c * wc// * z_recip
                        // ;
                        // let uv = uv * z_recip;

                        // let z = a.1.conv() * wa + b.1.conv() * wb + c.1.conv() * wc;

                        let uv = Vec2::new(
                            uv.x.shr(0).int() as u32 & 0b11111,
                            uv.y.shr(0).int() as u32 & 0b11111,
                        );
                        let px_data = if false {
                            Some(
                                Color::new()
                                    // .with_red(uv.x as u16)
                                    // .with_green(uv.y as u16)
                                    .with_blue(z.int() as u16 * 2)
                                    .0
                                    | 0x8000,
                            )
                        } else if true {
                            let uv_idx = uv.y * 32 + uv.x;
                            let texel = tex.texels[uv_idx as usize];
                            if texel == Color::WHITE.0 {
                                None
                            } else {
                                Some(texel)
                            }
                        } else {
                            Some(px_data)
                        };

                        // Always within bounds
                        if let Some(px_data) = px_data {
                            unsafe {
                                ptr.write_volatile(px_data | 0x8000);
                            }
                        }
                        metrics.pixels_drawn.count(1);
                    }
                }

                metrics.pixels_tested.count(1);

                edge_a += dx_a;
                edge_b += dx_b;
                edge_c += dx_c;
                uv += uv_dx;
                z += z_dx;
                wa += wa_dx;
                wb += wb_dx;
                wc += wc_dx;
                ptr = unsafe { ptr.add(1) };
            }

            edge_a += dn_a;
            edge_b += dn_b;
            edge_c += dn_c;
            uv += uv_dn;
            z += z_dn;
            wa += wa_dn;
            wb += wb_dn;
            wc += wc_dn;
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
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        tex: &Texture,
        color: Color,
        metrics: &mut Metrics,
    ) {
        let to_px = |p: Vec3<Fp>| {
            // SAFETY: We already clipped anything off-screen
            let stretch = unsafe { recip::<{ Self::HALF_W }>(p.z.int()) };

            (
                Vec2::new(
                    (p.x * stretch).int() + Fb::HALF_W,
                    (p.y * stretch).int() + Fb::HALF_H,
                ),
                p.z,
            )
        };

        let a = to_px(a);
        let b = to_px(b);
        let c = to_px(c);

        self.put_tri(a, b, c, uv_a, uv_b, uv_c, tex, color, metrics);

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
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        tex: &Texture,
        color: Color,
        metrics: &mut Metrics,
    ) {
        const NEAR: Fp = Fp::from_f32(2.0);
        const FAR: Fp = Fp::from_f32(256.0);

        if a.z > FAR || b.z > FAR || c.z > FAR {
            return;
        }

        fn frac(a: Vec3<Fp>, b: Vec3<Fp>) -> Fp {
            //let frac = (b.z - a.z).to_raw() / 64;//.clamp(-1024, 1024);
            // TODO: Remove this division
            (NEAR - a.z) / (b.z - a.z)
            // Fp::from_f32((NEAR.to_f32() - a.z.to_f32()) / (b.z.to_f32() - a.z.to_f32()))
        }

        fn lerp_pos(a: Vec3<Fp>, b: Vec3<Fp>, t: Fp) -> Vec3<Fp> {
            Vec3::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, NEAR)
        }

        fn lerp_uv(a: Vec2<Fp<UV_BITS>>, b: Vec2<Fp<UV_BITS>>, t: Fp) -> Vec2<Fp<UV_BITS>> {
            let t = t.conv();
            // let t = Fp::from_f32(t.to_f32());
            Vec2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
        }

        match (a.z >= NEAR, b.z >= NEAR, c.z >= NEAR) {
            // All behind near plane
            (false, false, false) => {}
            // All in front of near plane
            (true, true, true) => {
                self.render_tri_part(a, b, c, uv_a, uv_b, uv_c, tex, color, metrics)
            }
            // One in front of near plane
            (true, false, false) => {
                let t0 = frac(a, b);
                let t1 = frac(a, c);
                self.render_tri_part(
                    a,
                    lerp_pos(a, b, t0),
                    lerp_pos(a, c, t1),
                    uv_a,
                    lerp_uv(uv_a, uv_b, t0),
                    lerp_uv(uv_a, uv_c, t1),
                    tex,
                    color,
                    metrics,
                )
            }
            (false, true, false) => {
                let t0 = frac(a, b);
                let t1 = frac(b, c);
                self.render_tri_part(
                    lerp_pos(a, b, t0),
                    b,
                    lerp_pos(b, c, t1),
                    lerp_uv(uv_a, uv_b, t0),
                    uv_b,
                    lerp_uv(uv_b, uv_c, t1),
                    tex,
                    color,
                    metrics,
                )
            }
            (false, false, true) => {
                let t0 = frac(a, c);
                let t1 = frac(b, c);
                self.render_tri_part(
                    lerp_pos(a, c, t0),
                    lerp_pos(b, c, t1),
                    c,
                    lerp_uv(uv_a, uv_c, t0),
                    lerp_uv(uv_b, uv_c, t1),
                    uv_c,
                    tex,
                    color,
                    metrics,
                )
            }
            // Two in front of near plane
            (false, true, true) => {
                let t0 = frac(a, b);
                let t1 = frac(a, c);
                let ab = lerp_pos(a, b, t0);
                self.render_tri_part(
                    ab,
                    b,
                    c,
                    lerp_uv(uv_a, uv_b, t0),
                    uv_b,
                    uv_c,
                    tex,
                    color,
                    metrics,
                );
                self.render_tri_part(
                    ab,
                    c,
                    lerp_pos(a, c, t1),
                    lerp_uv(uv_a, uv_b, t0),
                    uv_c,
                    lerp_uv(uv_a, uv_c, t1),
                    tex,
                    color,
                    metrics,
                );
            }
            (true, false, true) => {
                let t0 = frac(b, c);
                let t1 = frac(a, b);
                let bc = lerp_pos(b, c, t0);
                self.render_tri_part(
                    bc,
                    c,
                    a,
                    lerp_uv(uv_b, uv_c, t0),
                    uv_c,
                    uv_a,
                    tex,
                    color,
                    metrics,
                );
                self.render_tri_part(
                    bc,
                    a,
                    lerp_pos(a, b, t1),
                    lerp_uv(uv_b, uv_c, t0),
                    uv_a,
                    lerp_uv(uv_a, uv_b, t1),
                    tex,
                    color,
                    metrics,
                );
            }
            (true, true, false) => {
                let t0 = frac(c, a);
                let t1 = frac(b, c);
                let ca = lerp_pos(c, a, t0);
                self.render_tri_part(
                    ca,
                    a,
                    b,
                    lerp_uv(uv_c, uv_a, t0),
                    uv_a,
                    uv_b,
                    tex,
                    color,
                    metrics,
                );
                self.render_tri_part(
                    ca,
                    b,
                    lerp_pos(b, c, t1),
                    lerp_uv(uv_c, uv_a, t0),
                    uv_b,
                    lerp_uv(uv_b, uv_c, t1),
                    tex,
                    color,
                    metrics,
                );
            }
        }
    }
}
