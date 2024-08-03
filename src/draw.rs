use super::*;

use common::{ColorConstants, UV_BITS};

#[derive(Copy, Clone)]
#[repr(transparent)]
pub struct Textures<'a> {
    textures: *const Texture,
    phantom: PhantomData<&'a ()>,
}

fn palette() -> &'static [Color; 256] {
    static PALETTE: Align<[u8; 512]> = Align(*include_bytes!("../processed/palette.data"));
    unsafe {
        &*bytemuck::from_bytes::<[u16; 256]>(&PALETTE.0[..])
            .as_ptr()
            .cast()
    }
}

pub fn init_palette() {
    // Set up mode 4 palette
    unsafe {
        (*BG_PALETTE.as_slice_mut_ptr()).copy_from_slice(&palette()[..]);
    }
}

pub fn color_constants() -> &'static ColorConstants {
    static COLOUR_CONSTANTS: Align<[u8; 2]> =
        Align(*include_bytes!("../processed/color_constants.data"));
    bytemuck::from_bytes(&COLOUR_CONSTANTS.0[..])
}

impl<'a> Textures<'a> {
    pub fn new(textures: &'a [Texture]) -> Self {
        Self {
            textures: textures.as_ptr(),
            phantom: PhantomData,
        }
    }

    pub fn single(texture: &'a Texture) -> Self {
        Self {
            textures: texture as _,
            phantom: PhantomData,
        }
    }

    #[inline]
    pub unsafe fn get_entry(&self, tex: usize) -> *const u8 {
        unsafe { &*self.textures.add(tex) }.texels.as_ptr()
    }
}

pub trait Filler {
    type Selected;
    unsafe fn select(&self, uv_dx: Vec2<Fp>, uv_dy: Vec2<Fp>) -> Self::Selected;
    unsafe fn write_pixel(
        selection: &mut Self::Selected,
        uv_idx_bytes: u32,
        half_uv_idx_bytes: u32,
        px: *mut u16,
    );
}

#[derive(Copy, Clone)]
pub enum Fill<'a> {
    Flat(TextureFill<'a, false, false, true>),
    FlatAlpha(TextureFill<'a, true, false, true>),
    Texture(TextureFill<'a, false, false, false>),
    TextureAlpha(TextureFill<'a, true, false, false>),
    TextureDouble(TextureFill<'a, false, true, false>),
    TextureAlphaDouble(TextureFill<'a, true, true, false>),
}

#[derive(Copy, Clone)]
pub struct TextureFill<'a, const ALPHA: bool, const DOUBLE: bool, const FLAT: bool> {
    pub textures: Textures<'a>,
    pub m0: usize,
    pub m1: usize,
    pub color: u16,
}

impl<'a, const ALPHA: bool, const DOUBLE: bool, const FLAT: bool> Filler
    for TextureFill<'a, ALPHA, DOUBLE, FLAT>
{
    type Selected = (*const u8, u8);
    #[inline]
    unsafe fn select(&self, uv_dx: Vec2<Fp>, uv_dy: Vec2<Fp>) -> Self::Selected {
        // Choose mipmap level based on the greatest possible change in UV per pixel
        let tex = self.textures.get_entry(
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
        );

        (tex, self.color as u8)
    }
    #[inline]
    unsafe fn write_pixel(
        (tex, color): &mut Self::Selected,
        uv_idx_bytes: u32,
        half_uv_idx_bytes: u32,
        px: *mut u16,
    ) {
        #[inline]
        unsafe fn load_offset(base: *const u8, mut val: u32) -> u32 {
            #[cfg(target(arch = "arm"))]
            {
                core::arch::asm!(
                    "ldrb {val}, [{base}, {val}]",
                    base = in(reg) base,
                    val = inlateout(reg) val,
                    options(pure, nostack, readonly, preserves_flags),
                );
            }
            #[cfg(not(target(arch = "arm")))]
            {
                val = base.byte_add(offset).read() as u32;
            }
            val
        }

        // TODO: This is stupid, find another way to stop the compiler screwing codegen
        let tx0 = core::mem::transmute::<_, u32>(load_offset(*tex, uv_idx_bytes as u32)) as u8;

        if tx0 > 0 || !ALPHA {
            if FLAT {
                px.cast::<u8>().write(*color);
            } else if DOUBLE {
                let mut tx1 =
                    core::mem::transmute::<_, u32>(load_offset(*tex, half_uv_idx_bytes as u32))
                        as u8;

                // Edge case: when the second texel is transparent, just reuse the first texel
                if tx1 == 0 && ALPHA {
                    tx1 = tx0;
                }

                px.write(tx0 as u16 | ((tx1 as u16) << 8));
            } else {
                px.cast::<u8>().write(tx0);
            }
        }
    }
}

#[derive(Copy, Clone)]
pub struct FlatFill(pub u16);

impl Filler for FlatFill {
    type Selected = u8;
    #[inline]
    unsafe fn select(&self, _uv_dx: Vec2<Fp>, _uv_dy: Vec2<Fp>) -> Self::Selected {
        self.0 as u8
    }
    #[inline]
    unsafe fn write_pixel(
        selection: &mut Self::Selected,
        _uv_idx_bytes: u32,
        _half_uv_idx_bytes: u32,
        px: *mut u16,
    ) {
        px.cast::<u8>().write(*selection);
    }
}

#[derive(Copy, Clone)]
pub struct Fb(*mut u16);

impl Fb {
    pub const W: usize = 120;
    // pub const H: usize = 80;
    // pub const W: usize = 160;
    // pub const H: usize = 128;
    pub const STRIDE: usize = 120;
    pub const ROWS: usize = 160;
    pub const DOUBLE_TEXTURE_MAPPING: bool = false;

    pub const HALF_W: i32 = Self::W as i32 / 2;
    // pub const HALF_H: i32 = Self::H as i32 / 2;

    pub fn new(ptr: *mut u16) -> Self {
        Self(ptr)
    }

    pub fn clear(&self, px: u8, config: &Config) {
        unsafe {
            // (0..W * H).for_each(|i| self.0.add(i).write_volatile(px));

            static mut DMA_SRC: GbaCell<u32> = GbaCell::new(0);
            DMA_SRC.write(px as u32 | (px as u32) << 8 | (px as u32) << 16 | (px as u32) << 24);
            // DMA_SRC.write(Color(0));

            DMA3_SRC.write(core::ptr::addr_of!(DMA_SRC) as *const _);
            DMA3_COUNT.write(Self::W as u16 / 2);

            for j in 0..config.screen_height {
                DMA3_DEST.write(self.ptr_at(0, j) as *mut _);
                DMA3_CONTROL.write(
                    DmaControl::new()
                        .with_dest_addr_control(DestAddrControl::Increment)
                        .with_src_addr_control(SrcAddrControl::Fixed)
                        .with_transfer_32bit(true)
                        .with_start_time(DmaStartTime::Immediate)
                        .with_enabled(true),
                );
            }
        }
    }

    pub fn apply_background(self, background: &Background, offset: Vec2<Fp>, config: &Config) {
        unsafe {
            let scale = Fp::from_i32((Fb::ROWS / config.screen_height) as i32);
            for row in 0..config.screen_height {
                let offset = Vec2::new(
                    (offset.x * Fp::from_f32(-4.0 / TAU) * Fp::from_i32(Background::DIM as i32))
                        .int(),
                    (offset.y * Fp::from_i32(-120)
                        + Fp::from_i32(row as i32 - config.screen_height as i32 / 2) * scale)
                        .int()
                        + Background::DIM as i32 / 2,
                );

                let src = (background.texels.as_ptr() as *const u8)
                    .add(offset.x.rem_euclid(Background::DIM as i32) as usize)
                    .add(offset.y.clamp(0, Background::DIM as i32 - 2) as usize * Background::DIM);
                let src = src
                    .add(src.align_offset(core::mem::size_of::<u16>()))
                    .cast::<u16>();

                // let mut src = src;
                // let mut dst = self.ptr_at(0, row);
                // for i in 0..Self::W {
                //     dst.write(src.read());
                //     src = src.add(1);
                //     dst = dst.add(1);
                // }

                DMA3_SRC.write(src as _);
                DMA3_COUNT.write(Self::W as u16);

                DMA3_DEST.write(self.ptr_at(0, row) as *mut _);
                DMA3_CONTROL.write(
                    DmaControl::new()
                        .with_dest_addr_control(DestAddrControl::Increment)
                        .with_src_addr_control(SrcAddrControl::Increment)
                        .with_start_time(DmaStartTime::Immediate)
                        .with_transfer_32bit(false)
                        .with_enabled(true),
                );
            }
        }
    }

    #[inline]
    pub unsafe fn ptr_at(self, x: usize, y: usize) -> *mut u16 {
        self.0.add(Self::STRIDE * y + x)
    }

    #[link_section = ".fast_text"]
    #[inline]
    #[instruction_set(arm::a32)]
    unsafe fn put_tri_axis<F: Filler, const X_OFFSET: usize, const Y_OFFSET: usize>(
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

        let area = (a.y - c.y) * (a.x - b.x) - (a.x - c.x) * (a.y - b.y);

        // Backface culling
        if area <= 0 {
            metrics.late_backface_culls.count(1);
            return;
        }

        #[inline]
        #[track_caller]
        unsafe fn delta<T>(start: T, end: T, span: i32) -> T
        where
            T: core::ops::Sub<Output = T>,
            T: core::ops::Mul<Fp, Output = T>,
        {
            (end - start) * recip::<1>(span)
        }

        // Calculate scanline position deltas

        let mut x = (Fp::from_i32(b.x), Fp::from_i32(b.x));
        let mut dx = (
            delta(x.0, Fp::from_i32(a.x), a.y - b.y),
            delta(x.1, Fp::from_i32(c.x), c.y - b.y),
        );

        // Calculate texture deltas

        let uv_row = delta(uv_b, uv_a, a.y - b.y);
        let (uv_dx, uv_dy) = {
            let (dx_c, dy_c) = (a.y - b.y, b.x - a.x);
            let (dx_a, dy_a) = (b.y - c.y, c.x - b.x);
            let (dx_b, dy_b) = (c.y - a.y, a.x - c.x);

            let div_inv = recip::<{ 1 << 6 >> 2 }>((area >> 2).clamp(1, 2047));
            let dx_a_inv = div_inv * dx_a;
            let dx_b_inv = div_inv * dx_b;
            let dx_c_inv = div_inv * dx_c;
            (
                (uv_a * dx_a_inv + uv_b * dx_b_inv + uv_c * dx_c_inv).map(|e| e.shr(6)),
                (uv_a * dx_a_inv + uv_b * dx_b_inv + uv_c * dx_c_inv).map(|e| e.shr(6)),
            )
        };

        // Select the texture mipmap
        let mut selection = fill.select(uv_dx, uv_dy);

        // Flatten the texture deltas into a single register
        let mut uv = to_combined_uv(uv_b);
        let mut uv_row = to_combined_uv(uv_row);
        let uv_dx_half = to_combined_uv(uv_dx.map(|e| e / 2));
        let uv_dx = to_combined_uv(uv_dx);

        // Places a 0.0-1.0 UV in a 32x32 texture to the top bits so that adding always wraps
        #[inline]
        fn to_combined_uv(uv: Vec2<Fp>) -> u32 {
            ((uv.x.to_raw() as u32 & 0x1FFF) << 19) | ((uv.y.to_raw() as u32 & 0x1FFF) << 5)
        }

        #[inline(always)]
        unsafe fn incr_by(mut a: u32, b: u32) -> u32 {
            core::arch::asm!(
                "add {a}, {a}, {b}",
                a = inlateout(reg) a,
                b = in(reg) b,
                options(pure, nostack, nomem, preserves_flags),
            );
            a
        }

        #[inline]
        unsafe fn fill_pixel<F: Filler, const X_OFFSET: usize>(
            ptr: *mut u16,
            selection: &mut F::Selected,
            uv: u32,
            uv_dx_half: u32,
            metrics: &Metrics,
        ) {
            // let old_px = ptr.read();
            // if old_px == 0 {
            let uv_idx_bytes = (uv | (uv >> 13)).rotate_left(5) & 0x3FFu32;

            let uv1 = uv.wrapping_add(uv_dx_half);
            let uv_idx_bytes1 = (uv1 | (uv1 >> 13)).rotate_left(5) & 0x3FFu32;

            F::write_pixel(selection, uv_idx_bytes, uv_idx_bytes1, ptr);
            metrics.pixels_drawn.count(1);
            // }
            metrics.pixels_tested.count(1);

            #[cfg(feature = "capture_frame")]
            for _ in 0..20000 {
                black_box(());
            }
        }

        #[inline]
        unsafe fn fill_scanline<F: Filler, const X_OFFSET: usize>(
            row_ptr: *mut u16,
            x_range: (Fp, Fp),
            selection: &mut F::Selected,
            mut uv: u32,
            uv_dx: u32,
            uv_dx_half: u32,
            metrics: &Metrics,
        ) {
            let bounds = (
                x_range.0.int(), /*.max(0)*/
                x_range.1.int(), /*.min(Fb::W as i32)*/
            );
            // let skip = bounds.0 - x_range.0.int();
            // uv += uv_dx * skip as u32;

            let mut ptr = row_ptr.add(bounds.0 as usize * X_OFFSET);
            let ptr_end = row_ptr.add(bounds.1 as usize * X_OFFSET);

            while ptr < ptr_end {
                fill_pixel::<F, X_OFFSET>(ptr, selection, uv, uv_dx_half, metrics);

                uv = incr_by(uv, uv_dx);
                // uv = uv.wrapping_add(uv_dx);
                ptr = ptr.add(X_OFFSET);
            }
        }

        #[inline]
        unsafe fn fill_half<F: Filler, const X_OFFSET: usize, const Y_OFFSET: usize>(
            row_ptr: &mut *mut u16,
            x: &mut (Fp, Fp),
            dx: (Fp, Fp),
            selection: &mut F::Selected,
            uv: &mut u32,
            uv_row: u32,
            uv_dx: u32,
            uv_dx_half: u32,
            row_end: *mut u16,
            metrics: &Metrics,
        ) {
            while *row_ptr < row_end {
                fill_scanline::<F, X_OFFSET>(
                    *row_ptr,
                    x.clone(),
                    selection,
                    *uv,
                    uv_dx,
                    uv_dx_half,
                    metrics,
                );
                x.0 += dx.0;
                x.1 += dx.1;
                *uv = incr_by(*uv, uv_row);
                *row_ptr = row_ptr.add(Y_OFFSET);
            }
        }

        let raster_start = metrics.raster_timer.start();

        let mut row_ptr = self.0.add(b.y as usize * Y_OFFSET) as _;
        if a.y <= c.y {
            fill_half::<F, X_OFFSET, Y_OFFSET>(
                &mut row_ptr,
                &mut x,
                dx,
                &mut selection,
                &mut uv,
                uv_row,
                uv_dx,
                uv_dx_half,
                self.0.add(a.y as usize * Y_OFFSET) as _,
                metrics,
            );
            x.0 = Fp::from_i32(a.x);
            dx.0 = delta(Fp::from_i32(a.x), Fp::from_i32(c.x), c.y - a.y);
            uv_row = to_combined_uv(delta(uv_a, uv_c, c.y - a.y));
            uv = to_combined_uv(uv_a);
            fill_half::<F, X_OFFSET, Y_OFFSET>(
                &mut row_ptr,
                &mut x,
                dx,
                &mut selection,
                &mut uv,
                uv_row,
                uv_dx,
                uv_dx_half,
                self.0.add(c.y as usize * Y_OFFSET) as _,
                metrics,
            );
        } else {
            fill_half::<F, X_OFFSET, Y_OFFSET>(
                &mut row_ptr,
                &mut x,
                dx,
                &mut selection,
                &mut uv,
                uv_row,
                uv_dx,
                uv_dx_half,
                self.0.add(c.y as usize * Y_OFFSET) as _,
                metrics,
            );
            x.1 = Fp::from_i32(c.x);
            dx.1 = delta(Fp::from_i32(c.x), Fp::from_i32(a.x), a.y - c.y);
            fill_half::<F, X_OFFSET, Y_OFFSET>(
                &mut row_ptr,
                &mut x,
                dx,
                &mut selection,
                &mut uv,
                uv_row,
                uv_dx,
                uv_dx_half,
                self.0.add(a.y as usize * Y_OFFSET) as _,
                metrics,
            );
        }

        metrics.raster_timer.stop(raster_start);
    }

    #[link_section = ".fast_text"]
    #[inline]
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
        // let min = Vec2::<i32>::min(Vec2::min(a, b), c);
        // let max = Vec2::<i32>::max(Vec2::max(a, b), c);

        // Don't do extra work if the polygon is OOB
        // if min.x >= Fb::W as i32 || max.x <= 0 {
        //     return;
        // }

        if true
        /*max.x - min.x > max.y - min.y*/
        {
            self.put_tri_axis::<_, 1, { Fb::STRIDE as usize }>(
                a, b, c, uv_a, uv_b, uv_c, fill, metrics,
            );
        } else {
            self.put_tri_axis::<_, { Fb::STRIDE as usize }, 1>(
                a.yx(),
                c.yx(),
                b.yx(),
                uv_a,
                uv_c,
                uv_b,
                fill,
                metrics,
            );
        }
    }

    #[link_section = ".fast_text"]
    #[optimize(speed)]
    #[inline(never)]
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
        prng: u16,
        config: &Config,
        metrics: &Metrics,
    ) {
        let _ = prng;

        let draw_start = metrics.draw_timer.start();

        metrics.polygons_subclips.count(1);

        let half_h = config.screen_height as i32 / 2;

        let to_px = |p: Vec3<Fp>| {
            // SAFETY: We already clipped anything in front of the near plane
            // The shifts give us extra precision
            let stretch = unsafe {
                Vec2::new(
                    recip::<{ Self::HALF_W << 8 }>(p.z.shl(3).int()),
                    recip::<{ 8 << 8 }>(p.z.shl(3).int()) * (half_h / 8),
                )
            };

            let offset = Vec2::new(
                const { Fp::from_f32(Fb::HALF_W as f32 + 0.5) },
                Fp::from_i32(half_h),
            );

            let p = (p.xy() * stretch)
                .map(|e| e.shr(5))
                .map2(offset, |e, offset| (e + offset).int());

            p.clamped(
                Vec2::zero(),
                Vec2::new(Fb::W as i32, config.screen_height as i32),
            )
        };

        let a = to_px(a);
        let b = to_px(b);
        let c = to_px(c);

        unsafe {
            if false {
                self.put_tri(a, b, c, uv_a, uv_b, uv_c, FlatFill(prng), metrics);
            } else {
                match fill {
                    Fill::Flat(flat) => self.put_tri(a, b, c, uv_a, uv_b, uv_c, flat, metrics),
                    Fill::FlatAlpha(flat) => self.put_tri(a, b, c, uv_a, uv_b, uv_c, flat, metrics),
                    Fill::Texture(tex) => self.put_tri(a, b, c, uv_a, uv_b, uv_c, tex, metrics),
                    Fill::TextureAlpha(tex) => {
                        self.put_tri(a, b, c, uv_a, uv_b, uv_c, tex, metrics)
                    }
                    Fill::TextureDouble(tex) => {
                        self.put_tri(a, b, c, uv_a, uv_b, uv_c, tex, metrics)
                    }
                    Fill::TextureAlphaDouble(tex) => {
                        self.put_tri(a, b, c, uv_a, uv_b, uv_c, tex, metrics)
                    }
                }
            }
        }
        metrics.draw_timer.stop(draw_start);
    }

    // #[link_section = ".fast_text"]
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
        clip_mask: u8,
        fill: Fill,
        prng: u16,
        config: &Config,
        metrics: &Metrics,
    ) {
        metrics.polygons_drawn.count(1);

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
        let clip_queue = unsafe { CLIP_QUEUE.get_mut_unchecked() };

        clip_queue[0] = Some(tri);
        let mut clip_len = 1;

        macro_rules! do_clip {
            ($plane:expr, $is_clip:expr) => {
                let plane = $plane;
                let is_clip = $is_clip;
                for idx in 0..clip_len {
                    if let Some(tri) = &clip_queue[idx] {
                        match (is_clip(tri.a.pos), is_clip(tri.b.pos), is_clip(tri.c.pos)) {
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
                                    intersect(Edge::new(tri.b, tri.a), &plane),
                                    tri.b,
                                    intersect(Edge::new(tri.b, tri.c), &plane),
                                ));
                            }
                            (true, true, false) => {
                                *clip_queue.get_unchecked_mut(idx) = Some(Tri::new(
                                    intersect(Edge::new(tri.c, tri.a), &plane),
                                    intersect(Edge::new(tri.c, tri.b), &plane),
                                    tri.c,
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
                            // All clipped, skip
                            (true, true, true) => *clip_queue.get_unchecked_mut(idx) = None,
                            // Non clipped, render as-is
                            (false, false, false) => {}
                        }
                    }
                }
            };
        }

        unsafe {
            // if clip_mask & 0b10000 != 0 {
            do_clip!(PN, |p: Vec3<Fp>| p.z < Fp::one());
            // }
            if clip_mask & 0b00100 != 0 {
                do_clip!(PB, |p: Vec3<Fp>| -p.y > p.z);
            }
            if clip_mask & 0b01000 != 0 {
                do_clip!(PT, |p: Vec3<Fp>| p.y > p.z);
            }
            if clip_mask & 0b00001 != 0 {
                do_clip!(PL, |p: Vec3<Fp>| p.x > p.z);
            }
            if clip_mask & 0b00010 != 0 {
                do_clip!(PR, |p: Vec3<Fp>| -p.x > p.z);
            }
        }

        metrics.clip_timer.stop(clip_start);

        for tri in unsafe { clip_queue.get_unchecked(..clip_len) } {
            if let Some(tri) = tri {
                prng = prng.wrapping_add(13223);
                self.render_tri_clipped(
                    tri.a.pos, tri.b.pos, tri.c.pos, tri.a.attr, tri.b.attr, tri.c.attr,
                    /*Fill::Flat(FlatFill(prng))*/ fill, prng, config, metrics,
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
            * unsafe { recip::<{ 1 << 9 }>(ba.shl(3).int()).conv() })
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
