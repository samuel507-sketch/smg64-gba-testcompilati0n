use super::*;

#[derive(Copy, Clone)]
pub struct Fb(*mut Color);

const UV_BITS: u32 = 10;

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
        tex: [&Texture; 2],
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

        // Order polygons so that the top is in the middle
        // Required for future steps
        let (a, b, c, uv_a, uv_b, uv_c) = if min.y == a.0.y {
            (c, a, b, uv_c, uv_a, uv_b)
        } else if min.y == b.0.y {
            (a, b, c, uv_a, uv_b, uv_c)
        } else {
            (b, c, a, uv_b, uv_c, uv_a)
        };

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

        const UV_SCALE: u32 = 18;
        let div_inv = (1 << UV_SCALE) / area;
        let wa_dx = dx_a * div_inv; //Fp::<UV_BITS>::from_i32(dx_a) * div;
        let wb_dx = dx_b * div_inv; //Fp::<UV_BITS>::from_i32(dx_b) * div;
        let wc_dx = dx_c * div_inv; //Fp::<UV_BITS>::from_i32(dx_c) * div;
        let wa_dy = dy_a * div_inv; //Fp::<UV_BITS>::from_i32(dx_a) * div;
        let wb_dy = dy_b * div_inv; //Fp::<UV_BITS>::from_i32(dx_b) * div;
        let wc_dy = dy_c * div_inv; //Fp::<UV_BITS>::from_i32(dx_c) * div;
        let wa_dn = dn_a * div_inv; //Fp::<UV_BITS>::from_i32(dn_a) * div;
        let wb_dn = dn_b * div_inv; //Fp::<UV_BITS>::from_i32(dn_b) * div;
        let wc_dn = dn_c * div_inv; //Fp::<UV_BITS>::from_i32(dn_c) * div;

        let mut wa = edge_a * div_inv; //Fp::<UV_BITS>::from_i32(edge_a);// * div;
        let mut wb = edge_b * div_inv; //Fp::<UV_BITS>::from_i32(edge_b);// * div;
        let mut wc = edge_c * div_inv; //Fp::<UV_BITS>::from_i32(edge_c);// * div;

        // Convert to texture coordinates
        let uv_a = (uv_a * Fp::from_i32(32)).map(Fp::int);
        let uv_b = (uv_b * Fp::from_i32(32)).map(Fp::int);
        let uv_c = (uv_c * Fp::from_i32(32)).map(Fp::int);

        let mut uv = uv_a * wa + uv_b * wb + uv_c * wc;
        let uv_dx = uv_a * wa_dx + uv_b * wb_dx + uv_c * wc_dx;
        let uv_dy = uv_a * wa_dy + uv_b * wb_dy + uv_c * wc_dy;
        let uv_dn = uv_a * wa_dn + uv_b * wb_dn + uv_c * wc_dn;

        // Choose mipmap level based on the greatest possible change in UV per pixel
        let tex = if uv_dx
            .map(i32::abs)
            .reduce_max()
            .max(uv_dy.map(i32::abs).reduce_max())
            / (1 << UV_SCALE)
            < 6
        {
            &tex[0]
        } else {
            &tex[1]
        };

        // black_box((
        //     uv,
        //     uv_dx,
        //     uv_dn,
        //     edge_a,
        //     edge_b,
        //     edge_c,
        //     ptr,
        //     box_end,
        //     line_skip,
        //     tex,
        // ));
        // return;

        while ptr != box_end {
            let row_end = unsafe { ptr.add(w as usize) };

            while ptr != row_end {
                if (edge_a | edge_b | edge_c) >= 0 {
                    let old_px = unsafe { (ptr as *mut i16).read() };
                    if old_px >= 0 {
                        let uv_idx = ((uv.y as u32 >> UV_SCALE) % 32) * 32
                            + ((uv.x as u32 >> UV_SCALE) % 32);
                        let texel = unsafe { *tex.texels.get_unchecked(uv_idx as usize) };
                        if texel & 0x8000 != 0 {
                            unsafe {
                                ptr.write_volatile(texel);
                            }

                            metrics.pixels_drawn.count(1);
                        }
                    }
                }

                metrics.pixels_tested.count(1);

                edge_a += dx_a;
                edge_b += dx_b;
                edge_c += dx_c;
                uv += uv_dx;
                ptr = unsafe { ptr.add(1) };
            }

            edge_a += dn_a;
            edge_b += dn_b;
            edge_c += dn_c;
            uv += uv_dn;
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
        tex: [&Texture; 2],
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
        tex: [&Texture; 2],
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
            (a + (b - a) * t).with_z(NEAR)
        }

        fn lerp_uv(
            a: Vec2<Fp<UV_BITS>>,
            b: Vec2<Fp<UV_BITS>>,
            a_z: Fp,
            b_z: Fp,
            t: Fp,
        ) -> Vec2<Fp<UV_BITS>> {
            let t = t.conv();
            // let t = Fp::from_f32(t.to_f32());
            // let a = a.map(Fp::conv) * unsafe { recip::<1>(a_z.int()) };
            // let b = b.map(Fp::conv) * unsafe { recip::<1>(b_z.int()) };

            // ((a + (b - a) * t) * NEAR).map(Fp::conv)

            a + (b - a) * t
        }

        // #[link_section = ".iwram"]
        static ERROR: Texture = Texture {
            texels: [Color::MAGENTA.0 | 0x8000; 32 * 32],
        };

        let clipped_tex = tex; //[&ERROR; 2];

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
                    lerp_uv(uv_a, uv_b, a.z, b.z, t0),
                    lerp_uv(uv_a, uv_c, a.z, c.z, t1),
                    clipped_tex, //tex,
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
                    lerp_uv(uv_a, uv_b, a.z, b.z, t0),
                    uv_b,
                    lerp_uv(uv_b, uv_c, b.z, c.z, t1),
                    clipped_tex, //tex,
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
                    lerp_uv(uv_a, uv_c, a.z, c.z, t0),
                    lerp_uv(uv_b, uv_c, b.z, c.z, t1),
                    uv_c,
                    clipped_tex, //tex,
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
                    lerp_uv(uv_a, uv_b, a.z, b.z, t0),
                    uv_b,
                    uv_c,
                    clipped_tex, //tex,
                    color,
                    metrics,
                );
                self.render_tri_part(
                    ab,
                    c,
                    lerp_pos(a, c, t1),
                    lerp_uv(uv_a, uv_b, a.z, b.z, t0),
                    uv_c,
                    lerp_uv(uv_a, uv_c, a.z, c.z, t1),
                    clipped_tex, //tex,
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
                    lerp_uv(uv_b, uv_c, b.z, c.z, t0),
                    uv_c,
                    uv_a,
                    clipped_tex, //tex,
                    color,
                    metrics,
                );
                self.render_tri_part(
                    bc,
                    a,
                    lerp_pos(a, b, t1),
                    lerp_uv(uv_b, uv_c, b.z, c.z, t0),
                    uv_a,
                    lerp_uv(uv_a, uv_b, a.z, b.z, t1),
                    clipped_tex, //tex,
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
                    lerp_uv(uv_c, uv_a, c.z, a.z, t0),
                    uv_a,
                    uv_b,
                    clipped_tex, //tex,
                    color,
                    metrics,
                );
                self.render_tri_part(
                    ca,
                    b,
                    lerp_pos(b, c, t1),
                    lerp_uv(uv_c, uv_a, c.z, a.z, t0),
                    uv_b,
                    lerp_uv(uv_b, uv_c, b.z, c.z, t1),
                    clipped_tex, //tex,
                    color,
                    metrics,
                );
            }
        }
    }
}

#[derive(Copy, Clone)]
pub struct Plane {
    pos: Vec3<Fp>,
    dir: Vec3<Fp>,
}

#[derive(Copy, Clone)]
pub struct Vertex<P, A> {
    pos: P,
    attr: A,
}

impl<A> Vertex<Vec3<Fp>, A> {
    #[inline]
    pub fn is_clipped_by(&self, plane: &Plane) -> bool {
        (self.pos - plane.pos).dot(plane.dir) < Fp::zero()
    }
}

#[derive(Copy, Clone)]
pub struct Edge<P, A> {
    a: Vertex<P, A>,
    b: Vertex<P, A>,
}

impl<P, A> Edge<P, A> {
    #[inline]
    pub fn new(a: Vertex<P, A>, b: Vertex<P, A>) -> Self {
        Self { a, b }
    }
}

impl<A> Edge<Vec3<Fp>, A>
where
    A: Lerp<Fp, Output = A>,
{
    #[inline]
    pub fn lerp(self, t: Fp) -> Vertex<Vec3<Fp>, A> {
        debug_assert!(t >= Fp::zero() && t <= Fp::one());
        Vertex {
            pos: Lerp::lerp_unclamped(self.a.pos, self.b.pos, t),
            attr: Lerp::lerp_unclamped(self.a.attr, self.b.attr, t),
        }
    }

    // The edge must intersect or touch the plane
    #[inline]
    pub fn intersect(self, plane: &Plane) -> Vertex<Vec3<Fp>, A> {
        let t = (plane.pos - self.a.pos).dot(plane.dir) / (self.b.pos - self.a.pos).dot(plane.dir);
        self.lerp(t)
    }
}

#[derive(Copy, Clone)]
pub struct Tri<P, VA, TA> {
    a: Vertex<P, VA>,
    b: Vertex<P, VA>,
    c: Vertex<P, VA>,
    attr: TA,
}

impl<P, VA, TA> Tri<P, VA, TA> {
    pub fn new(a: Vertex<P, VA>, b: Vertex<P, VA>, c: Vertex<P, VA>, attr: TA) -> Self {
        Self { a, b, c, attr }
    }
}

impl<VA, TA> Tri<Vec3<Fp>, VA, TA>
where
    VA: Lerp<Fp, Output = VA> + Copy,
    TA: Copy,
{
    #[inline]
    pub fn clip_with<const PLANES: usize>(
        self,
        planes: &[Plane; PLANES],
        buf: &mut TriBuf<Vec3<Fp>, VA, TA>,
    ) {
        buf.push(self);

        for plane in planes {
            let range = 0..buf.len;
            for i in range {
                let Some(Tri { a, b, c, attr }) = buf.tris[i] else {
                    continue;
                };

                match (
                    a.is_clipped_by(plane),
                    b.is_clipped_by(plane),
                    c.is_clipped_by(plane),
                ) {
                    // All vertices clipped, entire triangle gets clipped
                    (true, true, true) => buf.tris[i] = None,
                    // Two vertices clipped, triangle dimensions get shrunk
                    (false, true, true) => {
                        buf.tris[i] = Some(Tri::new(
                            a,
                            Edge::new(a, b).intersect(plane),
                            Edge::new(a, c).intersect(plane),
                            attr,
                        ))
                    }
                    (true, false, true) => {
                        buf.tris[i] = Some(Tri::new(
                            b,
                            Edge::new(b, c).intersect(plane),
                            Edge::new(b, a).intersect(plane),
                            attr,
                        ))
                    }
                    (true, true, false) => {
                        buf.tris[i] = Some(Tri::new(
                            c,
                            Edge::new(c, a).intersect(plane),
                            Edge::new(c, b).intersect(plane),
                            attr,
                        ))
                    }
                    // One vertex clipped, triangle gets turned into two
                    (true, false, false) => {
                        buf.tris[i] = Some(Tri::new(Edge::new(a, b).intersect(plane), b, c, attr));
                        buf.push(Tri::new(
                            Edge::new(a, b).intersect(plane),
                            c,
                            Edge::new(a, c).intersect(plane),
                            attr,
                        ));
                    }
                    _ => todo!(),
                }
            }
        }
    }
}

const TRIBUF_CAP: usize = 1024;
pub struct TriBuf<P, VA, TA> {
    tris: [Option<Tri<P, VA, TA>>; TRIBUF_CAP],
    len: usize,
}

impl<P, VA, TA> TriBuf<P, VA, TA> {
    #[inline]
    pub fn reset(&mut self) {
        self.len = 0;
    }

    #[inline]
    pub fn push(&mut self, tri: Tri<P, VA, TA>) {
        self.tris[self.len] = Some(tri);
        self.len += 1;
    }
}
