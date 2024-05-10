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
    pub fn put_tri<const FLAT_SHADED: bool>(
        self,
        a: Vec2<i32>,
        b: Vec2<i32>,
        c: Vec2<i32>,
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        tex: [&Texture; 2],
        px: Color,
        metrics: &Metrics,
    ) {
        #[inline(always)]
        fn edge(a: Vec2<i32>, b: Vec2<i32>, c: Vec2<i32>) -> i32 {
            (c.y - a.y) * (b.x - a.x) - (c.x - a.x) * (b.y - a.y)
        }

        let area = edge(a, b, c);

        // Backface culling
        if area <= 0 {
            return;
        }

        let min = Vec2::new(a.x.min(b.x).min(c.x).max(0), a.y.min(b.y).min(c.y).max(0));
        let max = Vec2::new(
            a.x.max(b.x).max(c.x).min(Self::W as i32),
            a.y.max(b.y).max(c.y).min(Self::H as i32),
        );

        let w = max.x - min.x;
        let h = max.y - min.y;

        // Offscreen culling
        if w < 1 || h < 1 {
            return;
        }

        // Order polygons so that the top is in the middle
        // Required for future steps
        let (a, b, c, uv_a, uv_b, uv_c) = if min.y == a.y {
            (c, a, b, uv_c, uv_a, uv_b)
        } else if min.y == b.y {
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
        //     uv_dy,
        //     box_end,
        //     line_skip,
        //     tex,
        // ));
        // return;

        let raster_start = metrics.raster_timer.start();

        if false {
            while ptr != box_end {
                let row_end = unsafe { ptr.add(w as usize) };

                {
                    let mut uv = uv;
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
                }

                edge_a += dn_a;
                edge_b += dn_b;
                edge_c += dn_c;
                uv += uv_dy;
                ptr = unsafe { ptr.offset(line_skip) };
            }
            metrics.raster_timer.stop(raster_start);
            return;
        }

        let dx_to = |a: Vec2<i32>, b: Vec2<i32>| {
            if a.y == b.y {
                Fp::zero()
            } else {
                Fp::<8>::from_i32(b.x - a.x) * unsafe { recip::<16>(b.y - a.y).shr(4) }
            }
        };
        let mut x = Fp::from_i32(b.x)..Fp::from_i32(b.x + 1);
        let mut y = b.y;
        let mut dx = dx_to(b, a)..dx_to(b, c);
        let (next_y, last_y) = if a.y < c.y { (a.y, c.y) } else { (c.y, a.y) };
        let px = px.0 | 0x8000;
        while y < last_y {
            if y == next_y {
                if a.y < c.y {
                    x.start = Fp::from_i32(a.x);
                    dx.start = dx_to(a, c);
                } else {
                    x.end = Fp::from_i32(c.x + 1);
                    dx.end = dx_to(c, a);
                }
            }

            let mut ptr = unsafe { self.ptr_at(x.start.int() as usize, y as usize) as *mut u16 };

            {
                let mut uv = uv + uv_dx * (x.start.int() - min.x);
                for _ in x.start.int()..x.end.int() {
                    let old_px = unsafe { (ptr as *mut i16).read() };
                    if old_px >= 0 {
                        if FLAT_SHADED {
                            unsafe {
                                ptr.write(px);
                            }
                        } else {
                            let uv_idx = ((uv.y as u32 >> UV_SCALE) % 32) * 32
                                + ((uv.x as u32 >> UV_SCALE) % 32);
                            let texel = unsafe { *tex.texels.get_unchecked(uv_idx as usize) };
                            if texel & 0x8000 != 0 {
                                unsafe {
                                    ptr.write(texel);
                                }
                                metrics.pixels_drawn.count(1);
                            }
                        }
                    }
                    metrics.pixels_tested.count(1);

                    ptr = unsafe { ptr.add(1) };
                    uv += uv_dx;
                }
            }

            x.start += dx.start;
            x.end += dx.end;
            uv += uv_dy;
            y += 1;
        }

        metrics.raster_timer.stop(raster_start);
    }

    #[link_section = ".iwram"]
    #[inline]
    #[instruction_set(arm::a32)]
    pub fn render_tri_clipped(
        self,
        a: Vec3<Fp>,
        b: Vec3<Fp>,
        c: Vec3<Fp>,
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        tex: [&Texture; 2],
        color: Color,
        metrics: &Metrics,
    ) {
        let to_px = |p: Vec3<Fp>| {
            // SAFETY: We already clipped anything off-screen
            let stretch = unsafe { recip::<{ Self::HALF_W }>(p.z.int().max(1)) };

            Vec2::new(
                (p.x * stretch).int() + Fb::HALF_W,
                (p.y * stretch).int() + Fb::HALF_H,
            )
        };

        let a = to_px(a);
        let b = to_px(b);
        let c = to_px(c);

        let a = a.map2(Vec2::new(Fb::W, Fb::H), |e, sz| e.clamp(0, sz as i32));
        let b = b.map2(Vec2::new(Fb::W, Fb::H), |e, sz| e.clamp(0, sz as i32));
        let c = c.map2(Vec2::new(Fb::W, Fb::H), |e, sz| e.clamp(0, sz as i32));

        self.put_tri::<false>(a, b, c, uv_a, uv_b, uv_c, tex, color, metrics);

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
        tex: [&'static Texture; 2],
        color: Color,
        metrics: &Metrics,
    ) {
        let tri = Tri {
            a: Vertex { pos: a, attr: uv_a },
            b: Vertex { pos: b, attr: uv_b },
            c: Vertex { pos: c, attr: uv_c },
        };

        let pn = Plane {
            pos: Vec3::unit_z(),
            dir: Vec3::unit_z(),
        };
        let pl = Plane {
            pos: Vec3::zero(),
            dir: -Vec3::unit_x() + Vec3::unit_z(),
        };
        let pr = Plane {
            pos: Vec3::zero(),
            dir: Vec3::unit_x() + Vec3::unit_z(),
        };
        let pt = Plane {
            pos: Vec3::zero(),
            dir: -Vec3::unit_y() + Vec3::unit_z(),
        };
        let pb = Plane {
            pos: Vec3::zero(),
            dir: Vec3::unit_y() + Vec3::unit_z(),
        };

        tri.clip_side(
            metrics,
            &pn,
            |p| p.z < Fp::one(),
            |tri| {
                tri.clip_side(
                    metrics,
                    &pl,
                    |p| p.x > p.z,
                    |tri| {
                        tri.clip_side(
                            metrics,
                            &pr,
                            |p| -p.x > p.z,
                            |tri| {
                                tri.clip_side(
                                    metrics,
                                    &pt,
                                    |p| p.y > p.z,
                                    |tri| {
                                        tri.clip_side(
                                            metrics,
                                            &pb,
                                            |p| -p.y > p.z,
                                            |tri| {
                                                let draw_start = metrics.draw_timer.start();
                                                self.render_tri_clipped(
                                                    tri.a.pos, tri.b.pos, tri.c.pos, tri.a.attr,
                                                    tri.b.attr, tri.c.attr, tex, color, metrics,
                                                );
                                                metrics.draw_timer.stop(draw_start);
                                            },
                                        )
                                    },
                                )
                            },
                        )
                    },
                )
            },
        );
    }
}

// The edge must intersect or touch the plane
#[inline]
fn intersect<A>(edge: Edge<Vec3<Fp>, A>, plane: &Plane) -> Vertex<Vec3<Fp>, A>
where
    A: Lerp<Fp<12>, Output = A>,
{
    let ba = (edge.b.pos - edge.a.pos).dot(plane.dir).conv();
    if ba == Fp::zero() {
        edge.a
    } else {
        let t = (plane.pos - edge.a.pos).dot(plane.dir).conv() / ba;
        let t = t.clamp(Fp::zero(), Fp::one());
        Lerp::lerp_unclamped(edge.a, edge.b, t)
    }
}

#[derive(Copy, Clone)]
pub struct Tri<P, VA> {
    pub a: Vertex<P, VA>,
    pub b: Vertex<P, VA>,
    pub c: Vertex<P, VA>,
}

impl<P, VA> Tri<P, VA> {
    #[inline]
    pub fn new(a: Vertex<P, VA>, b: Vertex<P, VA>, c: Vertex<P, VA>) -> Self {
        Self { a, b, c }
    }
}

impl<VA> Tri<Vec3<Fp>, VA>
where
    VA: Lerp<Fp<12>, Output = VA> + Copy + fmt::Debug,
{
    pub fn clip_side<F, G>(self, metrics: &Metrics, plane: &Plane, mut is_clip: G, mut f: F)
    where
        F: FnMut(Tri<Vec3<Fp>, VA>),
        G: FnMut(Vec3<Fp>) -> bool,
    {
        match (
            is_clip(self.a.pos),
            is_clip(self.b.pos),
            is_clip(self.c.pos),
        ) {
            // All clipped, skip
            (true, true, true) => metrics.clipped_polygons.count(1),
            // Non clipped, render as-is
            (false, false, false) => f(self),
            // Two vertices clipped, triangle dimensions get shrunk
            (false, true, true) => f(Tri::new(
                self.a,
                intersect(Edge::new(self.a, self.b), plane),
                intersect(Edge::new(self.a, self.c), plane),
            )),
            (true, false, true) => f(Tri::new(
                self.b,
                intersect(Edge::new(self.b, self.c), plane),
                intersect(Edge::new(self.b, self.a), plane),
            )),
            (true, true, false) => f(Tri::new(
                self.c,
                intersect(Edge::new(self.c, self.a), plane),
                intersect(Edge::new(self.c, self.b), plane),
            )),
            // One vertex clipped, triangle gets turned into two
            (true, false, false) => {
                let ab = intersect(Edge::new(self.a, self.b), plane);
                f(Tri::new(ab, self.b, self.c));
                f(Tri::new(
                    ab,
                    self.c,
                    intersect(Edge::new(self.a, self.c), plane),
                ));
            }
            (false, true, false) => {
                let bc = intersect(Edge::new(self.b, self.c), plane);
                f(Tri::new(bc, self.c, self.a));
                f(Tri::new(
                    bc,
                    self.a,
                    intersect(Edge::new(self.b, self.a), plane),
                ));
            }
            (false, false, true) => {
                let ca = intersect(Edge::new(self.c, self.a), plane);
                f(Tri::new(ca, self.a, self.b));
                f(Tri::new(
                    ca,
                    self.b,
                    intersect(Edge::new(self.c, self.b), plane),
                ));
            }
        }
    }
}
