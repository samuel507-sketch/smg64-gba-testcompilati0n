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
    const ENABLED: bool = false;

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
        if Self::ENABLED {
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
        if Self::ENABLED {
            index(&self.usage, tex)
                .last_frame
                .write(index(&self.usage, tex).last_frame.read() + usage);
            self.get_cached(tex)
                .unwrap_or_else(|| index(&self.textures, tex).texels.as_ptr())
        } else {
            index(&self.textures, tex).texels.as_ptr()
        }
    }
}

pub trait Filler {
    type Selected;
    fn select(&self, uv_dx: Vec2<Fp>, uv_dy: Vec2<Fp>, usage: u32) -> Self::Selected;
    fn sample(selection: &mut Self::Selected, uv_idx_bytes: u32) -> Option<u16>;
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
    fn select(&self, uv_dx: Vec2<Fp>, uv_dy: Vec2<Fp>, usage: u32) -> Self::Selected {
        // Choose mipmap level based on the greatest possible change in UV per pixel
        self.cache.get_entry(
            if uv_dx
                .map(Fp::abs)
                .reduce_max()
                .max(uv_dy.map(Fp::abs).reduce_max())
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
    fn sample(selection: &mut Self::Selected, uv_idx_bytes: u32) -> Option<u16> {
        #[inline(always)]
        unsafe fn load_offset(base: *const u16, offset: usize) -> u16 {
            let mut val;
            #[cfg(target(arch = "arm"))]
            {
                core::arch::asm!(
                    "ldrh {val}, [{base}, {offset}]",
                    base = in(reg) base,
                    offset = in(reg) offset,
                    val = out(reg) val,
                );
            }
            #[cfg(not(target(arch = "arm")))]
            {
                val = base.byte_add(offset).read();
            }
            val
        }

        // assert!(uv_idx < Texture::DIM * Texture::DIM);
        let texel = unsafe { load_offset(*selection, uv_idx_bytes as usize) };
        if texel & 0x8000 != 0 || true {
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
    fn select(&self, uv_dx: Vec2<Fp>, uv_dy: Vec2<Fp>, usage: u32) -> Self::Selected {
        self.0 | 0x8000
    }
    #[inline(always)]
    fn sample(selection: &mut Self::Selected, uv_idx_bytes: u32) -> Option<u16> {
        Some(*selection)
    }
}

unsafe extern "C" fn irq_handler(irq: IrqBits) {
    if irq.vblank() {
        /*
        let (offset, from, dt) = *FRAME_OFFSET.get_unchecked();

        let time_since = TIMER2_COUNT.read().saturating_sub(from);
        let diff = Fp::from_f32((time_since.max(1) as u64 * 1024 * 1024 / (16_780_000)) as f32).shr(10);
        let frac = diff / dt;

        BG2X.write(Fixed::<i32, 8>::from_raw((-offset.x * frac * Fp::from_f32(3.5)).to_raw()));
        BG2Y.write(Fixed::<i32, 8>::from_raw((-offset.y * frac * Fp::from_f32(2.5)).to_raw()));
        */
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
        RUST_IRQ_HANDLER.write(Some(irq_handler));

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
    #[inline(always)]
    #[instruction_set(arm::a32)]
    unsafe fn put_tri_axis<
        F: Filler,
        const X_OFFSET: usize,
        const Y_OFFSET: usize,
        const WIDTH: usize,
        const HEIGHT: usize,
    >(
        self,
        a: Vec2<i32>,
        b: Vec2<i32>,
        c: Vec2<i32>,
        a_z: Fp,
        b_z: Fp,
        c_z: Fp,
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        fill: F,
        metrics: &Metrics,
    ) {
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

        let dab = a - b;
        let dbc = b - c;
        let dac = a - c;

        let area = dac.y * dab.x - dac.x * dab.y;

        // Backface culling
        if area <= 0 {
            return;
        }

        let (dx_c, dy_c) = (dab.y, -dab.x);
        let (dx_a, dy_a) = (dbc.y, -dbc.x);
        let (dx_b, dy_b) = (-dac.y, dac.x);

        // let z_dx = (a_z * (dx_a / area) + b_z * (dx_b / area) + c_z * (dx_c / area));
        // let z_dy = (a_z * (dy_a / area) + b_z * (dy_b / area) + c_z * (dy_c / area));

        let raster_start = metrics.raster_timer.start();

        #[inline(always)]
        #[track_caller]
        unsafe fn delta<T>(start: T, end: T, span: i32) -> T
        where
            T: core::ops::Sub<Output = T>,
            T: core::ops::Mul<Fp, Output = T>,
        {
            (end - start) * recip_clamped::<1>(span.max(1))
        }

        let mut x = (Fp::from_i32(b.x), Fp::from_i32(b.x));
        let mut y = b.y;
        let mut dx = (
            delta(Fp::from_i32(b.x), Fp::from_i32(a.x), a.y - b.y),
            delta(Fp::from_i32(b.x), Fp::from_i32(c.x), c.y - b.y),
        );

        let mut uv = (uv_b, uv_b);
        let mut uv_row = (
            (uv_a - uv_b).map(|e| (e * recip_clamped::<64>(a.y - b.y)).shr(6)),
            (uv_c - uv_b).map(|e| (e * recip_clamped::<64>(c.y - b.y)).shr(6)),
        );
        let uv_dx = if a.y < c.y {
            let x_r = x.1 + dx.1 * (a.y - b.y);
            let uv_r = uv_b + uv_row.1 * Fp::from_i32(a.y - b.y);
            ((uv_r - uv_a) * recip_clamped::<64>(x_r.int() - a.x)).map(|e| e.shr(6))
        } else {
            let x_l = x.0 + dx.0 * (c.y - b.y);
            let uv_l = uv_b + uv_row.0 * Fp::from_i32(c.y - b.y);
            ((uv_c - uv_l) * recip_clamped::<64>(c.x - x_l.int())).map(|e| e.shr(6))
        };
        let mut z = (b_z, b_z);
        let mut z_row = (
            (a_z - b_z) * recip_clamped::<1>(a.y - b.y).conv(),
            (c_z - b_z) * recip_clamped::<1>(c.y - b.y).conv(),
        );
        let z_dx = if a.y < c.y {
            let x_r = x.1 + dx.1 * (a.y - b.y);
            let z_r = b_z + z_row.1 * Fp::from_i32(a.y - b.y);
            (z_r - a_z) * recip_clamped::<1>(x_r.int() - a.x).conv()
        } else {
            let x_l = x.0 + dx.0 * (c.y - b.y);
            let z_l = b_z + z_row.0 * Fp::from_i32(c.y - b.y);
            (c_z - z_l) * recip_clamped::<1>(c.x - x_l.int()).conv()
        };

        let mut selection = fill.select(uv_dx, uv_dx /*uv_dy*/, area as u32);

        let mut uv = (to_combined_uv(uv.0), to_combined_uv(uv.1));
        let uv_dx = to_combined_uv(uv_dx);
        let mut uv_row = (to_combined_uv(uv_row.0), to_combined_uv(uv_row.1));

        // Places a 0.0-1.0 UV in a 32x32 texture to the top bits so that adding always wraps
        #[inline(always)]
        fn to_shifted_uv(tex: Fp) -> u32 {
            (tex.to_raw() as u32 & 0x1FFF) << 19
        }

        #[inline(always)]
        fn to_combined_uv(uv: Vec2<Fp>) -> u32 {
            ((uv.x.to_raw() as u32 & 0x1FFF) << 19) | ((uv.y.to_raw() as u32 & 0x1FFF) << 5)
        }

        #[inline(always)]
        unsafe fn fill_pixel<F: Filler, const X_OFFSET: usize>(
            ptr: &mut *mut u16,
            selection: &mut F::Selected,
            uv: &mut u32,
            uv_dx: u32,
            z: &mut Fp,
            z_dx: Fp,
            metrics: &Metrics,
        ) {
            let old_px = ptr.read();
            if old_px & 0x8000 == 0 {
                let uv_idx_bytes = (*uv | (*uv >> 13)).rotate_left(6) & 0x7FEu32;
                if let Some(sample) = F::sample(selection, uv_idx_bytes) {
                    ptr.write(sample);
                }
                metrics.pixels_drawn.count(1);
            }
            metrics.pixels_tested.count(1);

            *uv = uv.wrapping_add(uv_dx);
            *z += z_dx;
            *ptr = ptr.add(X_OFFSET);

            #[cfg(feature = "capture_frame")]
            for _ in 0..20000 {
                black_box(());
            }
        }

        #[inline(always)]
        unsafe fn fill_scanline<F: Filler, const X_OFFSET: usize, const WIDTH: usize>(
            row_ptr: *mut u16,
            x_range: (Fp, Fp),
            selection: &mut F::Selected,
            mut uv: u32,
            uv_dx: u32,
            mut z: Fp,
            z_dx: Fp,
            metrics: &Metrics,
        ) {
            let mut bounds = (x_range.0.int(), x_range.1.int());
            // if bounds.0 < 0 {
            //     let skip = (-bounds.0).min(bounds.1 - bounds.0);
            //     uv += uv_dx * skip as u32;
            //     z += z_dx * skip;
            //     bounds.0 += skip;
            // }
            // bounds.1 = bounds.1.min(WIDTH as i32);

            let mut ptr = row_ptr.add(bounds.0 as usize * X_OFFSET);
            let ptr_end = row_ptr.add(bounds.1 as usize * X_OFFSET);

            while ptr < ptr_end {
                fill_pixel::<F, X_OFFSET>(
                    &mut ptr, selection, &mut uv, uv_dx, &mut z, z_dx, metrics,
                );
            }
        }

        #[inline(always)]
        unsafe fn fill_half<
            F: Filler,
            const X_OFFSET: usize,
            const Y_OFFSET: usize,
            const WIDTH: usize,
            const HEIGHT: usize,
        >(
            mut row_ptr: *mut u16,
            x: &mut (Fp, Fp),
            dx: (Fp, Fp),
            selection: &mut F::Selected,
            uv: &mut u32,
            uv_row: u32,
            uv_dx: u32,
            z: &mut Fp,
            z_row: Fp,
            z_dx: Fp,
            y: &mut i32,
            end: i32,
            metrics: &Metrics,
        ) {
            // let end = end.min(HEIGHT as i32);
            // if *y < 0 {
            //     let skip = (-*y).min(end - *y);
            //     x.0 += dx.0 * skip;
            //     x.1 += dx.1 * skip;
            //     *uv = uv.wrapping_add(uv_row * skip as u32);
            //     *z += z_row * skip;
            //     row_ptr = row_ptr.add(Y_OFFSET * skip as usize);
            //     *y += skip;
            // }

            while *y < end {
                // if *y >= 0 && *y < HEIGHT as i32 {
                fill_scanline::<F, X_OFFSET, WIDTH>(
                    row_ptr,
                    x.clone(),
                    selection,
                    *uv,
                    uv_dx,
                    *z,
                    z_dx,
                    metrics,
                );
                // }
                x.0 += dx.0;
                x.1 += dx.1;
                *uv = uv.wrapping_add(uv_row);
                *z += z_row;
                *y += 1;
                row_ptr = row_ptr.add(Y_OFFSET);
            }
        }

        if a.y < c.y {
            fill_half::<F, X_OFFSET, Y_OFFSET, WIDTH, HEIGHT>(
                self.0.add(y as usize * Y_OFFSET) as _,
                &mut x,
                dx,
                &mut selection,
                &mut uv.0,
                uv_row.0,
                uv_dx,
                &mut z.0,
                z_row.0,
                z_dx,
                &mut y,
                a.y,
                metrics,
            );
            x.0 = Fp::from_i32(a.x);
            dx.0 = delta(Fp::from_i32(a.x), Fp::from_i32(c.x), c.y - a.y);
            // uv_row = uv_dx * dx.0.conv() + uv_dy;
            uv_row.0 = to_combined_uv((uv_c - uv_a).map(|e| e / (c.y - a.y).max(1)));
            uv.0 = to_combined_uv(uv_a);
            fill_half::<F, X_OFFSET, Y_OFFSET, WIDTH, HEIGHT>(
                self.0.add(y as usize * Y_OFFSET) as _,
                &mut x,
                dx,
                &mut selection,
                &mut uv.0,
                uv_row.0,
                uv_dx,
                &mut z.0,
                z_row.0,
                z_dx,
                &mut y,
                c.y,
                metrics,
            );
        } else {
            fill_half::<F, X_OFFSET, Y_OFFSET, WIDTH, HEIGHT>(
                self.0.add(y as usize * Y_OFFSET) as _,
                &mut x,
                dx,
                &mut selection,
                &mut uv.0,
                uv_row.0,
                uv_dx,
                &mut z.0,
                z_row.0,
                z_dx,
                &mut y,
                c.y,
                metrics,
            );
            x.1 = Fp::from_i32(c.x);
            dx.1 = delta(Fp::from_i32(c.x), Fp::from_i32(a.x), a.y - c.y);
            uv.1 = to_combined_uv(uv_c);
            fill_half::<F, X_OFFSET, Y_OFFSET, WIDTH, HEIGHT>(
                self.0.add(y as usize * Y_OFFSET) as _,
                &mut x,
                dx,
                &mut selection,
                &mut uv.0,
                uv_row.0,
                uv_dx,
                &mut z.0,
                z_row.0,
                z_dx,
                &mut y,
                a.y,
                metrics,
            );
        }

        metrics.raster_timer.stop(raster_start);
    }

    #[link_section = ".iwram"]
    #[inline(always)]
    #[instruction_set(arm::a32)]
    pub unsafe fn put_tri<F: Filler>(
        self,
        a: Vec2<i32>,
        b: Vec2<i32>,
        c: Vec2<i32>,
        a_z: Fp,
        b_z: Fp,
        c_z: Fp,
        uv_a: Vec2<Fp<UV_BITS>>,
        uv_b: Vec2<Fp<UV_BITS>>,
        uv_c: Vec2<Fp<UV_BITS>>,
        fill: F,
        metrics: &Metrics,
    ) {
        let min = Vec2::<i32>::min(Vec2::min(a, b), c);
        let max = Vec2::<i32>::max(Vec2::max(a, b), c);

        // Don't do extra work if the polygon is OOB
        // if min.x >= Fb::W as i32 || max.x <= 0 {
        //     return;
        // }

        if true
        /*max.x - min.x > max.y - min.y*/
        {
            self.put_tri_axis::<_, 1, { Fb::STRIDE as usize }, { Fb::W }, { Fb::H }>(
                a, b, c, a_z, b_z, c_z, uv_a, uv_b, uv_c, fill, metrics,
            );
        } else {
            self.put_tri_axis::<_, { Fb::STRIDE as usize }, 1, { Fb::H }, { Fb::W }>(
                a.yx(),
                c.yx(),
                b.yx(),
                a_z,
                c_z,
                b_z,
                uv_a,
                uv_c,
                uv_b,
                fill,
                metrics,
            );
        }
    }

    #[link_section = ".iwram"]
    #[inline(never)]
    #[instruction_set(arm::a32)]
    pub fn render_tri_clipped(
        self,
        a: Vec3<Fp>,
        b: Vec3<Fp>,
        c: Vec3<Fp>,
        mut uv_a: Vec2<Fp<UV_BITS>>,
        mut uv_b: Vec2<Fp<UV_BITS>>,
        mut uv_c: Vec2<Fp<UV_BITS>>,
        fill: Fill,
        prng: u16,
        metrics: &Metrics,
    ) {
        let draw_start = metrics.draw_timer.start();

        metrics.polygons_subclips.count(1);

        let to_px = |p: Vec3<Fp>| {
            // SAFETY: We already clipped anything in front of the near plane
            // The shifts give us extra precision
            let stretch = unsafe {
                Vec2::new(
                    recip::<{ Self::HALF_W << 3 }>(p.z.shl(3).int().min(2047)),
                    recip::<{ Self::HALF_H << 3 }>(p.z.shl(3).int().min(2047)),
                )
            };

            let p = (p.xy() * stretch).map2(Vec2::new(Fb::HALF_W, Fb::HALF_H), |e, half| {
                (e + Fp::from_f32(0.5)).int() + half
            });

            Vec2::min(
                Vec2::max(Vec2::zero(), p),
                Vec2::new(Fb::W as i32, Fb::H as i32),
            )
        };

        let (a_z, b_z, c_z) = (a.z, b.z, c.z);

        let mut a = to_px(a);
        let mut b = to_px(b);
        let mut c = to_px(c);

        unsafe {
            match fill {
                Fill::Flat(flat) => {
                    self.put_tri(a, b, c, a_z, b_z, c_z, uv_a, uv_b, uv_c, flat, metrics)
                }
                Fill::Texture(tex) => {
                    // self.put_tri(a, b, c, a_z, b_z, c_z, uv_a, uv_b, uv_c, FlatFill(prng), metrics)
                    self.put_tri(a, b, c, a_z, b_z, c_z, uv_a, uv_b, uv_c, tex, metrics)
                }
            }
        }
        metrics.draw_timer.stop(draw_start);
    }

    // #[link_section = ".ewram"]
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
        a_clip: u8,
        b_clip: u8,
        c_clip: u8,
        fill: Fill,
        prng: u16,
        metrics: &Metrics,
    ) {
        metrics.polygons_drawn.count(1);

        let clip_mask = a_clip | b_clip | c_clip;

        if clip_mask == 0 {
            self.render_tri_clipped(a, b, c, uv_a, uv_b, uv_c, fill, prng, metrics);
            return;
        }

        let clip_start = metrics.clip_timer.start();

        let tri = Tri {
            a: Vertex { pos: a, attr: uv_a },
            b: Vertex { pos: b, attr: uv_b },
            c: Vertex { pos: c, attr: uv_c },
        };

        const PN: Plane = Plane {
            pos: Vec3::new(Fp::zero(), Fp::zero(), Fp::one()),
            dir: Vec3::new(Fp::zero(), Fp::zero(), Fp::one()),
        };
        const PT: Plane = Plane {
            pos: Vec3::new(Fp::zero(), Fp::zero(), Fp::zero()),
            dir: Vec3::new(Fp::zero(), Fp::from_i32(-1), Fp::one()),
        };
        const PB: Plane = Plane {
            pos: Vec3::new(Fp::zero(), Fp::zero(), Fp::zero()),
            dir: Vec3::new(Fp::zero(), Fp::one(), Fp::one()),
        };
        const PL: Plane = Plane {
            pos: Vec3::new(Fp::zero(), Fp::zero(), Fp::zero()),
            dir: Vec3::new(Fp::from_i32(-1), Fp::zero(), Fp::one()),
        };
        const PR: Plane = Plane {
            pos: Vec3::new(Fp::zero(), Fp::zero(), Fp::zero()),
            dir: Vec3::new(Fp::one(), Fp::zero(), Fp::one()),
        };

        let mut prng = prng;

        /*
        let mut stopped = false;
        tri.clip_side(
            metrics,
            &PN,
            |p| p.z < Fp::one(),
            |tri| {
                tri.clip_side(
                    metrics,
                    &PB,
                    |p| -p.y > p.z,
                    |tri| {
                        tri.clip_side(
                            metrics,
                            &PT,
                            |p| p.y > p.z,
                            |tri| {
                                tri.clip_side(
                                    metrics,
                                    &PL,
                                    |p| p.x > p.z,
                                    |tri| {
                                        tri.clip_side(
                                            metrics,
                                            &PR,
                                            |p| -p.x > p.z,
                                            |tri| {
                                                prng = prng.wrapping_add(13223);
                                                if !stopped { metrics.clip_timer.stop(clip_start); stopped = true }
                                                self.render_tri_clipped(
                                                    tri.a.pos, tri.b.pos, tri.c.pos, tri.a.attr,
                                                    tri.b.attr, tri.c.attr, fill/*Fill::Flat(FlatFill(prng))*/, prng, metrics,
                                                );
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
        return;
        */

        #[link_section = ".iwram"]
        static CLIP_QUEUE: GlobalState<[Option<Tri<Vec3<Fp>, Vec2<Fp<UV_BITS>>>>; 16]> =
            GlobalState::new([None; 16]);
        let mut clip_queue = unsafe { CLIP_QUEUE.get_mut_unchecked() };

        clip_queue[0] = Some(tri);
        let mut clip_len = 1;

        macro_rules! do_clip {
            ($plane:expr, $is_clip:expr) => {
                let plane = $plane;
                let is_clip = $is_clip;
                for idx in 0..clip_len {
                    if let Some(tri) = &clip_queue[idx] {
                        match (is_clip(tri.a.pos), is_clip(tri.b.pos), is_clip(tri.c.pos)) {
                            // All clipped, skip
                            (true, true, true) => *clip_queue.get_unchecked_mut(idx) = None,
                            // Non clipped, render as-is
                            (false, false, false) => {}
                            // Two vertices clipped, triangle dimensions get shrunk
                            (false, true, true) => {
                                *clip_queue.get_unchecked_mut(idx) = Some(Tri::new(
                                    tri.a,
                                    intersect(Edge::new(tri.a, tri.b), &plane),
                                    intersect(Edge::new(tri.a, tri.c), &plane),
                                ));
                            }
                            (true, false, true) => {
                                *clip_queue.get_unchecked_mut(idx) = Some(Tri::new(
                                    tri.b,
                                    intersect(Edge::new(tri.b, tri.c), &plane),
                                    intersect(Edge::new(tri.b, tri.a), &plane),
                                ));
                            }
                            (true, true, false) => {
                                *clip_queue.get_unchecked_mut(idx) = Some(Tri::new(
                                    tri.c,
                                    intersect(Edge::new(tri.c, tri.a), &plane),
                                    intersect(Edge::new(tri.c, tri.b), &plane),
                                ));
                            }
                            // One vertex clipped, triangle gets turned into two
                            (true, false, false) => {
                                let ba = intersect(Edge::new(tri.b, tri.a), &plane);
                                let a = Tri::new(ba, tri.b, tri.c);
                                let b =
                                    Tri::new(ba, tri.c, intersect(Edge::new(tri.c, tri.a), &plane));
                                *clip_queue.get_unchecked_mut(clip_len) = Some(a);
                                clip_len += 1;
                                *clip_queue.get_unchecked_mut(idx) = Some(b);
                            }
                            (false, true, false) => {
                                let cb = intersect(Edge::new(tri.c, tri.b), &plane);
                                let a = Tri::new(cb, tri.c, tri.a);
                                let b =
                                    Tri::new(cb, tri.a, intersect(Edge::new(tri.a, tri.b), &plane));
                                *clip_queue.get_unchecked_mut(clip_len) = Some(a);
                                clip_len += 1;
                                *clip_queue.get_unchecked_mut(idx) = Some(b);
                            }
                            (false, false, true) => {
                                let ac = intersect(Edge::new(tri.a, tri.c), &plane);
                                let a = Tri::new(ac, tri.a, tri.b);
                                let b =
                                    Tri::new(ac, tri.b, intersect(Edge::new(tri.b, tri.c), &plane));
                                *clip_queue.get_unchecked_mut(clip_len) = Some(a);
                                clip_len += 1;
                                *clip_queue.get_unchecked_mut(idx) = Some(b);
                            }
                        }
                    }
                }
            };
        }

        unsafe {
            do_clip!(PN, |p: Vec3<Fp>| p.z < Fp::one());
            if clip_mask & 0b0100 != 0 {
                do_clip!(PB, |p: Vec3<Fp>| -p.y > p.z);
            }
            if clip_mask & 0b1000 != 0 {
                do_clip!(PT, |p: Vec3<Fp>| p.y > p.z);
            }
            if clip_mask & 0b0001 != 0 {
                do_clip!(PL, |p: Vec3<Fp>| p.x > p.z);
            }
            if clip_mask & 0b0010 != 0 {
                do_clip!(PR, |p: Vec3<Fp>| -p.x > p.z);
            }
        }

        metrics.clip_timer.stop(clip_start);

        for tri in &clip_queue[..clip_len] {
            if let Some(tri) = tri {
                prng = prng.wrapping_add(13223);
                self.render_tri_clipped(
                    tri.a.pos, tri.b.pos, tri.c.pos, tri.a.attr, tri.b.attr, tri.c.attr,
                    /*Fill::Flat(FlatFill(prng))*/ fill, prng, metrics,
                );
            }
        }

        return;
    }
}

// The edge must intersect or touch the plane
#[inline]
fn intersect<A>(edge: Edge<Vec3<Fp>, A>, plane: &Plane) -> Vertex<Vec3<Fp>, A>
where
    A: Lerp<Fp<12>, Output = A>,
{
    let ba = (edge.a.pos - edge.b.pos).dot(plane.dir);
    if ba == Fp::zero() {
        edge.a
    } else {
        let t = ((edge.a.pos - plane.pos).dot(plane.dir).conv()
            * unsafe { recip::<64>(ba.int()).conv() })
        .shr(6);
        // let t = (edge.a.pos - plane.pos).dot(plane.dir).conv() / ba.conv();
        // let t = t.clamp(Fp::zero(), Fp::one());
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

#[inline]
pub fn clip_for(cam_output: &CameraOutput, p: Vec3<Fp>) -> u8 {
    let behind_plane = |pos, dir| {
        Vertex { pos, attr: () }.is_clipped_by(&Plane {
            pos: cam_output.camera.pos,
            dir,
        })
    };

    // let mut mask = 0;

    // if behind_plane(p, cam_output.frustum[0]) {
    //     mask |= 0b0001;
    // } else if behind_plane(p, cam_output.frustum[1]) {
    //     mask |= 0b0010;
    // }

    // if behind_plane(p, cam_output.frustum[2]) {
    //     mask |= 0b1000;
    // } else if behind_plane(p, cam_output.frustum[3]) {
    //     mask |= 0b0100;
    // }

    // mask

    (behind_plane(p, cam_output.frustum[0]) as u8) << 0
        | (behind_plane(p, cam_output.frustum[1]) as u8) << 1
        | (behind_plane(p, cam_output.frustum[2]) as u8) << 3
        | (behind_plane(p, cam_output.frustum[3]) as u8) << 2
}
