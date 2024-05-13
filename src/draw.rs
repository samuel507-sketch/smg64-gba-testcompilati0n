use super::*;

use common::UV_BITS;

pub struct TextureUsage {
    last_frame: GbaCell<u32>,
}

#[derive(Copy, Clone)]
pub struct TextureCacheEntry {
    occupant: Option<usize>,
    data: NonNull<[u16; Texture::DIM * Texture::DIM]>,
}

pub struct TextureCache {
    textures: &'static [Texture],
    usage: [TextureUsage; 512],
    entries: [Option<TextureCacheEntry>; 4],
}

impl TextureCache {
    pub fn new(
        textures: &'static [Texture],
        buffers: [Option<NonNull<[u16; Texture::DIM * Texture::DIM]>>; 4],
    ) -> Self {
        Self {
            textures,
            usage: [const {
                TextureUsage {
                    last_frame: GbaCell::new(0),
                }
            }; 512],
            entries: buffers.map(|data| {
                data.map(|data| TextureCacheEntry {
                    occupant: None,
                    data,
                })
            }),
        }
    }

    pub fn refresh(&mut self) {
        if let Some(max_not_cached) = (0..self.textures.len())
            .filter(|i| self.get_cached(*i).is_none())
            .max_by_key(|i| self.usage[*i].last_frame.read())
        {
            let last_usage = self.usage[max_not_cached].last_frame.read();
            // Find a slot for it
            if let Some(entry) = self
                .entries
                .iter_mut()
                .filter_map(|e| e.as_mut())
                .min_by_key(|e| e.occupant.map_or(0, |o| self.usage[o].last_frame.read()))
            {
                if entry
                    .occupant
                    .map_or(true, |o| self.usage[o].last_frame.read() < last_usage)
                {
                    // logln!("Swap {max_not_cached}, it had a usage of {}!", last_usage);
                    unsafe {
                        gba::mem_fns::__aeabi_memcpy2(
                            entry.data.as_ptr() as *mut _,
                            self.textures[max_not_cached].texels.as_ptr(),
                            Texture::DIM * Texture::DIM * core::mem::size_of::<u16>(),
                        );
                    }
                    entry.occupant = Some(max_not_cached);
                }
            }
        }
        self.usage.iter_mut().for_each(|u| {
            *u = TextureUsage {
                last_frame: GbaCell::new(0),
            }
        });
    }

    #[inline]
    pub fn get_cached(&self, tex: usize) -> Option<*const u16> {
        self.entries
            .iter()
            .filter_map(|e| e.as_ref())
            .find(|e| e.occupant == Some(tex))
            .map(|e| e.data.as_ptr() as *const _)
    }

    #[inline]
    pub fn get_entry(&self, tex: usize, usage: u32) -> *const u16 {
        index(&self.usage, tex)
            .last_frame
            .write(index(&self.usage, tex).last_frame.read() + usage);
        self.get_cached(tex)
            .unwrap_or_else(|| index(&self.textures, tex).texels.as_ptr())
    }
}

pub trait Filler {
    type Selected;
    fn select(
        &self,
        uv_dx: Vec2<Fp<UV_BITS>>,
        uv_dy: Vec2<Fp<UV_BITS>>,
        usage: u32,
    ) -> Self::Selected;
    fn sample(selection: &Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> Option<u16>;
}

#[derive(Copy, Clone)]
pub enum Fill<'a> {
    Flat(FlatFill),
    Texture(TextureFill<'a>),
}

#[derive(Copy, Clone)]
pub struct TextureFill<'a> {
    pub cache: &'a TextureCache,
    pub m0: usize,
    pub m1: usize,
}

impl<'a> Filler for TextureFill<'a> {
    type Selected = *const u16;
    #[inline(always)]
    fn select(
        &self,
        uv_dx: Vec2<Fp<UV_BITS>>,
        uv_dy: Vec2<Fp<UV_BITS>>,
        usage: u32,
    ) -> Self::Selected {
        // Choose mipmap level based on the greatest possible change in UV per pixel
        self.cache.get_entry(
            if uv_dx
                .map(Fp::abs)
                .reduce_max()
                .max(uv_dy.map(Fp::abs).reduce_max())
                .shl(Texture::DIM_L2 as u32)
                < Fp::from_i32(4)
            {
                self.m0
            } else {
                self.m1
            },
            usage,
        )
    }
    #[inline(always)]
    fn sample(selection: &Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> Option<u16> {
        let uv_tiled = uv.map(|e| e.shl(Texture::DIM_L2 as u32).int() as u32 % Texture::DIM as u32);
        let uv_idx = uv_tiled.y * Texture::DIM as u32 + uv_tiled.x;
        let texel = unsafe { selection.add(uv_idx as usize).read() };
        if texel & 0x8000 != 0 {
            Some(texel)
        } else {
            None
        }
    }
}

#[derive(Copy, Clone)]
pub struct FlatFill(pub u16);

impl Filler for FlatFill {
    type Selected = u16;
    #[inline(always)]
    fn select(
        &self,
        uv_dx: Vec2<Fp<UV_BITS>>,
        uv_dy: Vec2<Fp<UV_BITS>>,
        usage: u32,
    ) -> Self::Selected {
        self.0 | 0x8000
    }
    #[inline(always)]
    fn sample(selection: &Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> Option<u16> {
        Some(*selection)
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

    #[inline(always)]
    pub unsafe fn ptr_at(self, x: usize, y: usize) -> *mut Color {
        self.0.add(Self::STRIDE * y + x)
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    pub unsafe fn put_tri<F: Filler>(
        self,
        a: Vec2<i32>,
        b: Vec2<i32>,
        c: Vec2<i32>,
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        fill: F,
        x_bounds: (i32, i32),
        metrics: &Metrics,
    ) {
        let area = (c.y - a.y) * (b.x - a.x) - (c.x - a.x) * (b.y - a.y);

        // Backface culling
        if area <= 0 {
            return;
        }

        let min = Vec2::<i32>::min(Vec2::min(a, b), c);
        let max = Vec2::<i32>::max(Vec2::max(a, b), c);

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
        fn get_deltas(a: Vec2<i32>, b: Vec2<i32>) -> (i32, i32) {
            let dx = a.y - b.y;
            let dy = b.x - a.x;
            (dx, dy)
        }

        let (dx_c, dy_c) = get_deltas(a, b);
        let (dx_a, dy_a) = get_deltas(b, c);
        let (dx_b, dy_b) = get_deltas(c, a);

        // let inv = (1 << 13) / (area >> 3).max(1);
        // let uv_dx = Vec3::new(uv_a, uv_b, uv_c).map2(
        //     Vec3::new(dx_a, dx_b, dx_c),
        //     |uv, dx| uv * Fp::from_raw(dx * inv).shr(8)
        // )
        //     .sum();
        // let uv_dy = Vec3::new(uv_a, uv_b, uv_c).map2(
        //     Vec3::new(dy_a, dy_b, dy_c),
        //     |uv, dy| uv * Fp::from_raw(dy * inv).shr(8)
        // )
        //     .sum();
        let prec = 8; // Precision of division, used to speed things up
        let div = Fp::from_i32(area).shr(prec);
        let uv_dx = (uv_a.map(|e| e * dx_a) + uv_b.map(|e| e * dx_b) + uv_c.map(|e| e * dx_c))
            .map(|e| e.shr(prec))
            / div;
        let uv_dy = (uv_a.map(|e| e * dy_a) + uv_b.map(|e| e * dy_b) + uv_c.map(|e| e * dy_c))
            .map(|e| e.shr(prec))
            / div;

        let selection = fill.select(uv_dx, uv_dy, area as u32);

        let raster_start = metrics.raster_timer.start();

        let dx_to = |a: Vec2<i32>, b: Vec2<i32>| {
            if a.y == b.y {
                Fp::zero()
            } else {
                Fp::from_i32(b.x - a.x) * recip::<1>(b.y - a.y)
            }
        };
        let mut x = Fp::from_i32(b.x)..Fp::from_i32(b.x);
        let mut y = b.y;
        let mut dx = dx_to(b, a)..dx_to(b, c);
        let (next_y, last_y) = if a.y < c.y { (a.y, c.y) } else { (c.y, a.y) };
        let mut row_ptr = self.ptr_at(0, y as usize) as *mut u16;
        let uv_dx = uv_dx;
        let mut uv_dx_row = uv_dx * dx.start.conv() + uv_dy;
        let mut uv = uv_b;
        let prng = a.x as u16 | (b.x as u16) << 6 | (c.x as u16) << 12;

        #[inline]
        unsafe fn fill_scanline<F: Filler>(
            row_ptr: *mut u16,
            x_range: Range<Fp>,
            selection: &F::Selected,
            mut uv: Vec2<Fp>,
            uv_dx: Vec2<Fp>,
            x_bounds: (i32, i32),
            prng: u16,
            metrics: &Metrics,
        ) {
            let mut ptr = row_ptr.add(x_range.start.int().max(x_bounds.0) as usize);
            let ptr_end = row_ptr.add(x_range.end.int().min(x_bounds.1) as usize);

            while ptr <= ptr_end {
                let old_px = ptr.cast::<i16>().read();
                if old_px >= 0 {
                    if let Some(sample) = F::sample(&selection, uv) {
                        ptr.write(sample);
                    }
                    // ptr.write(prng);
                    metrics.pixels_drawn.count(1);
                }
                metrics.pixels_tested.count(1);

                uv += uv_dx;
                ptr = ptr.add(1);

                #[cfg(feature = "capture_frame")]
                for _ in 0..25000 {
                    black_box(());
                }
            }
        }

        // Fill top half of triangle
        while y < next_y {
            fill_scanline::<F>(
                row_ptr,
                x.clone(),
                &selection,
                uv,
                uv_dx,
                x_bounds,
                prng,
                metrics,
            );

            x.start += dx.start;
            x.end += dx.end;
            uv += uv_dx_row;
            row_ptr = row_ptr.add(Self::STRIDE);
            y += 1;
        }

        // Prepare for bottom half of triangle
        if a.y < c.y {
            dx.start = dx_to(a, c);
            x.start = Fp::from_i32(a.x);
            uv = uv_a;
            uv_dx_row = uv_dx * dx.start.conv() + uv_dy;
        } else {
            dx.end = dx_to(c, a);
            x.end = Fp::from_i32(c.x);
        }

        // Fill bottom half of triangle
        while y < last_y {
            fill_scanline::<F>(
                row_ptr,
                x.clone(),
                &selection,
                uv,
                uv_dx,
                x_bounds,
                prng,
                metrics,
            );

            x.start += dx.start;
            x.end += dx.end;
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
            // The shifts give us extra precision
            let stretch_x = unsafe { recip::<{ Self::HALF_W * 8 }>(p.z.shl(3).int().min(2047)) };
            let stretch_y = unsafe { recip::<{ Self::HALF_H * 8 }>(p.z.shl(3).int().min(2047)) };

            Vec2::new(
                (p.x * stretch_x).int() + Fb::HALF_W,
                (p.y * stretch_y).int() + Fb::HALF_H,
            )
        };

        let mut a = to_px(a);
        let mut b = to_px(b);
        let mut c = to_px(c);

        a.y = a.y.clamp(0, Fb::H as i32);
        b.y = b.y.clamp(0, Fb::H as i32);
        c.y = c.y.clamp(0, Fb::H as i32);

        let x_bounds = (0, Fb::W as i32 - 1);

        let draw_start = metrics.draw_timer.start();
        unsafe {
            match fill {
                Fill::Flat(flat) => {
                    self.put_tri(a, b, c, uv_a, uv_b, uv_c, flat, x_bounds, metrics)
                }
                Fill::Texture(tex) => {
                    self.put_tri(a, b, c, uv_a, uv_b, uv_c, tex, x_bounds, metrics)
                }
            }
        }
        metrics.draw_timer.stop(draw_start);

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
        let clip_start = metrics.clip_timer.start();

        let is_inside = |p: Vec3<Fp>| p.z > Fp::one() && p.y.abs() < p.z;

        let inside_a = is_inside(a);
        let inside_b = is_inside(b);
        let inside_c = is_inside(c);

        if inside_a && inside_b && inside_c {
            metrics.clip_timer.stop(clip_start);
            self.render_tri_clipped(a, b, c, uv_a, uv_b, uv_c, fill, metrics);
            metrics.polygons_drawn.count(1);
            return;
        } else if a.z < Fp::one() && b.z < Fp::one() && c.z < Fp::one() {
            metrics.clip_timer.stop(clip_start);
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
                    &pt,
                    |p| p.y > p.z,
                    |tri| {
                        tri.clip_side(
                            metrics,
                            &pb,
                            |p| -p.y > p.z,
                            |tri| {
                                metrics.clip_timer.stop(clip_start);
                                self.render_tri_clipped(
                                    tri.a.pos, tri.b.pos, tri.c.pos, tri.a.attr, tri.b.attr,
                                    tri.c.attr, fill, metrics,
                                );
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
