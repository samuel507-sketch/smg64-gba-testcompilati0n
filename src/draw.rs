use super::*;

use common::UV_BITS;

pub struct FlatFill(u16);
pub struct TextureFill(&'static Texture, &'static Texture);

trait Filler {
    type Selected;
    fn select(&self, uv_dx: Vec2<Fp<UV_BITS>>, uv_dy: Vec2<Fp<UV_BITS>>) -> Self::Selected;
    fn sample(selection: &Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> u16;
}

#[derive(Copy, Clone)]
pub enum Fill {
    Flat(u16),
    Texture(&'static Texture, &'static Texture),
}

const UV_SCALE: u32 = 1;

impl Filler for TextureFill {
    type Selected = &'static Texture;
    #[inline(always)]
    fn select(&self, uv_dx: Vec2<Fp<UV_BITS>>, uv_dy: Vec2<Fp<UV_BITS>>) -> Self::Selected {
        // Choose mipmap level based on the greatest possible change in UV per pixel
        if uv_dx
            .map(Fp::abs)
            .reduce_max()
            .max(uv_dy.map(Fp::abs).reduce_max())
            .shl(Texture::DIM_L2 as u32)
            .shr(UV_SCALE)
            < Fp::from_i32(4)
        {
            self.0
        } else {
            self.1
        }
    }
    #[inline(always)]
    fn sample(selection: &Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> u16 {
        let uv_tiled = uv.map(|e| {
            e.shl(Texture::DIM_L2 as u32).shr(UV_SCALE).int() as u32 % Texture::DIM as u32
        });
        let uv_idx = uv_tiled.y * Texture::DIM as u32 + uv_tiled.x;
        unsafe { *selection.texels.get_unchecked(uv_idx as usize) }
    }
}

impl Filler for FlatFill {
    type Selected = u16;
    #[inline(always)]
    fn select(&self, uv_dx: Vec2<Fp<UV_BITS>>, uv_dy: Vec2<Fp<UV_BITS>>) -> Self::Selected {
        self.0 | 0x8000
    }
    #[inline(always)]
    fn sample(selection: &Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> u16 {
        *selection
    }
}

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
    pub unsafe fn put_tri<F: Filler>(
        self,
        a: Vec2<i32>,
        b: Vec2<i32>,
        c: Vec2<i32>,
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        fill: F,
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

        // Order polygons so that the top is in the middle
        // Required for future steps
        let min_y = a.y.min(b.y).min(c.y);
        let (a, b, c, uv_a, uv_b, uv_c) = if min_y == a.y {
            (c, a, b, uv_c, uv_a, uv_b)
        } else if min_y == b.y {
            (a, b, c, uv_a, uv_b, uv_c)
        } else {
            (b, c, a, uv_b, uv_c, uv_a)
        };

        #[inline(always)]
        fn get_deltas(a: Vec2<i32>, b: Vec2<i32>) -> (i32, i32) {
            let dx = a.y - b.y;
            let dy = b.x - a.x;
            (dx, dy)
        }

        let (dx_c, dy_c) = get_deltas(a, b);
        let (dx_a, dy_a) = get_deltas(b, c);
        let (dx_b, dy_b) = get_deltas(c, a);

        let div_inv = Fp::from_i32(1 << UV_SCALE) / Fp::from_i32(area);
        // logln!("Hi");
        let uv_dx =
            (uv_a.map(|e| e * dx_a) + uv_b.map(|e| e * dx_b) + uv_c.map(|e| e * dx_c)) * div_inv;
        // logln!("Hi2");
        let uv_dy =
            (uv_a.map(|e| e * dy_a) + uv_b.map(|e| e * dy_b) + uv_c.map(|e| e * dy_c)) * div_inv;

        let selection = fill.select(uv_dx, uv_dy);

        let raster_start = metrics.raster_timer.start();

        // let px = px.0 | 0x8000;

        let dx_to = |a: Vec2<i32>, b: Vec2<i32>| {
            if a.y == b.y {
                Fp::<8>::zero()
            } else {
                Fp::from_i32(b.x - a.x) * recip::<1>(b.y - a.y)
                // Fp::from_i32(b.x - a.x) / Fp::from_i32(b.y - a.y)
            }
        };
        let mut x = Fp::from_i32(b.x)..Fp::from_i32(b.x);
        let mut y = b.y;
        let mut dx = dx_to(b, a)..dx_to(b, c);
        let (next_y, last_y) = if a.y < c.y { (a.y, c.y) } else { (c.y, a.y) };
        let mut row_ptr = self.ptr_at(0, y as usize) as *mut u16;
        let mut uv = uv_b;
        let uv_dx = uv_dx;
        let mut uv_dx_row = uv_dx * dx.start.conv() + uv_dy;

        while y != last_y {
            if y == next_y {
                if a.y < c.y {
                    x.start = Fp::from_i32(a.x);
                    dx.start = dx_to(a, c);
                    uv = uv_a;
                    uv_dx_row = uv_dx * dx.start.conv() + uv_dy;
                } else {
                    x.end = Fp::from_i32(c.x);
                    dx.end = dx_to(c, a);
                }
            }

            {
                let mut uv = uv;
                let mut ptr = row_ptr.add(x.start.int() as usize);
                let ptr_end = row_ptr.add(x.end.int() as usize);

                while ptr <= ptr_end {
                    let old_px = ptr.cast::<i16>().read();
                    ptr = ptr.add(1);
                    if old_px >= 0 {
                        ptr.sub(1).write(F::sample(&selection, uv));
                        metrics.pixels_drawn.count(1);
                    }
                    metrics.pixels_tested.count(1);

                    uv += uv_dx;
                }
            }

            x.start += dx.start;
            x.end += dx.end;
            // uv += uv_dy;
            uv += uv_dx_row;
            row_ptr = row_ptr.add(Self::STRIDE);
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
        fill: Fill,
        metrics: &Metrics,
    ) {
        let to_px = |p: Vec3<Fp>| {
            // SAFETY: We already clipped anything off-screen
            // The shifts give us extra position
            let stretch_x = unsafe { recip::<{ Self::HALF_W * 8 }>(p.z.shl(3).int().min(2047)) };
            let stretch_y = unsafe { recip::<{ Self::HALF_H * 8 }>(p.z.shl(3).int().min(2047)) };

            Vec2::new(
                (p.x * stretch_x).int() + Fb::HALF_W,
                (p.y * stretch_y).int() + Fb::HALF_H,
            )
        };

        let a = to_px(a);
        let b = to_px(b);
        let c = to_px(c);

        let a = a.map2(Vec2::new(Fb::W, Fb::H), |e, sz| e.clamp(0, sz as i32));
        let b = b.map2(Vec2::new(Fb::W, Fb::H), |e, sz| e.clamp(0, sz as i32));
        let c = c.map2(Vec2::new(Fb::W, Fb::H), |e, sz| e.clamp(0, sz as i32));

        unsafe {
            match fill {
                Fill::Flat(col) => self.put_tri(a, b, c, uv_a, uv_b, uv_c, FlatFill(col), metrics),
                Fill::Texture(t0, t1) => {
                    self.put_tri(a, b, c, uv_a, uv_b, uv_c, TextureFill(t0, t1), metrics)
                }
            }
        }

        metrics.polygons_subclips.count(1);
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
        fill: Fill,
        metrics: &Metrics,
    ) {
        let is_inside = |p: Vec3<Fp>| p.z > Fp::one() && p.x.abs() < p.z && p.y.abs() < p.z;

        let inside_a = is_inside(a);
        let inside_b = is_inside(b);
        let inside_c = is_inside(c);

        if inside_a && inside_b && inside_c {
            let draw_start = metrics.draw_timer.start();
            self.render_tri_clipped(a, b, c, uv_a, uv_b, uv_c, fill, metrics);
            metrics.draw_timer.stop(draw_start);
            return;
        }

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

        metrics.polygons_drawn.count(1);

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
                                                    tri.b.attr, tri.c.attr, fill, metrics,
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
    #[link_section = ".iwram"]
    #[inline(always)]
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
                let ba = intersect(Edge::new(self.b, self.a), plane);
                f(Tri::new(ba, self.b, self.c));
                f(Tri::new(
                    ba,
                    self.c,
                    intersect(Edge::new(self.c, self.a), plane),
                ));
            }
            (false, true, false) => {
                let cb = intersect(Edge::new(self.c, self.b), plane);
                f(Tri::new(cb, self.c, self.a));
                f(Tri::new(
                    cb,
                    self.a,
                    intersect(Edge::new(self.a, self.b), plane),
                ));
            }
            (false, false, true) => {
                let ac = intersect(Edge::new(self.a, self.c), plane);
                f(Tri::new(ac, self.a, self.b));
                f(Tri::new(
                    ac,
                    self.b,
                    intersect(Edge::new(self.b, self.c), plane),
                ));
            }
        }
    }
}
