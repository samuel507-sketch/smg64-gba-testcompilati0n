use super::*;

use common::ColorConstants;

#[cfg(not(platform = "gba"))]
pub static CURRENT_PALETTE: std::sync::Mutex<[u16; 256]> = std::sync::Mutex::new([0; 256]);

pub fn set_palette(palette: &[u16; 256]) {
    // Set up mode 4 palette
    #[cfg(platform = "gba")]
    unsafe {
        (*BG_PALETTE.as_slice_mut_ptr().cast::<[u16; 256]>()).copy_from_slice(&palette[..]);
    }
    #[cfg(not(platform = "gba"))]
    {
        *CURRENT_PALETTE.lock().unwrap() = *palette;
    }
}

#[inline]
pub fn color_constants() -> &'static ColorConstants {
    asset!("../processed/color_constants.data" => ColorConstants)
}

pub trait Filler {
    type Selected;
    unsafe fn select(&self, uv_dx: Vec2<F32>, uv_dy: Vec2<F32>) -> Self::Selected;
    unsafe fn write_pixel(
        selection: &mut Self::Selected,
        uv_idx_bytes: u32,
        half_uv_idx_bytes: u32,
        px: *mut u16,
    );
}

#[inline(always)]
pub unsafe fn write_px(ptr: *mut u16, px: u8) {
    #[cfg(platform = "gba")]
    {
        ptr.cast::<u8>().write(px);
    }
    #[cfg(not(platform = "gba"))]
    {
        ptr.write(px as u16 | (px as u16) << 8);
    }
}

#[derive(Copy, Clone)]
#[repr(transparent)]
pub struct Fill<'a, const ALPHA: bool, const DOUBLE: bool, const FLAT: bool> {
    pub data: FillData<'a>,
}

#[derive(Copy, Clone)]
pub struct FillData<'a> {
    pub color: u16,
    pub tex: &'a Texture,
}

const ALPHA: bool = true;
const DOUBLE: bool = true;
const FLAT: bool = true;

impl<'a, const ALPHA: bool, const DOUBLE: bool, const FLAT: bool> Filler
    for Fill<'a, ALPHA, DOUBLE, FLAT>
{
    type Selected = (*const u8, u8);
    #[inline(always)]
    unsafe fn select(&self, uv_dx: Vec2<F32>, uv_dy: Vec2<F32>) -> Self::Selected {
        // Choose mipmap level based on the greatest possible change in UV per pixel
        let delta = uv_dx
            .map(F32::abs)
            .reduce_max()
            .max(uv_dy.map(F32::abs).reduce_max());
        let mipmap = if delta < F32::from_int(6) {
            &self.data.tex.texels[0]
        } else {
            &self.data.tex.texels[1]
        };

        (mipmap.as_ptr(), self.data.color as u8)
    }
    #[inline(always)]
    unsafe fn write_pixel(
        (tex, color): &mut Self::Selected,
        uv_idx_bytes: u32,
        half_uv_idx_bytes: u32,
        px: *mut u16,
    ) {
        // TODO: This is stupid, find another way to stop the compiler screwing codegen
        let tx0 = util::load_offset(*tex, uv_idx_bytes as u32);

        if !ALPHA || tx0 > 0 {
            if FLAT {
                px.cast::<u8>().write(*color);
            } else if DOUBLE {
                let mut tx1 = util::load_offset(*tex, half_uv_idx_bytes as u32);

                // Edge case: when the second texel is transparent, just reuse the first texel
                if tx1 == 0 && ALPHA {
                    tx1 = tx0 as u8;
                }

                px.write(tx0 as u16 | ((tx1 as u16) << 8));
            } else {
                write_px(px, tx0);
            }
        }
    }
}

#[derive(Copy, Clone)]
pub struct FlatFill(pub u16);

impl Filler for FlatFill {
    type Selected = u8;
    #[inline]
    unsafe fn select(&self, _uv_dx: Vec2<F32>, _uv_dy: Vec2<F32>) -> Self::Selected {
        self.0 as u8
    }
    #[inline]
    unsafe fn write_pixel(
        selection: &mut Self::Selected,
        _uv_idx_bytes: u32,
        _half_uv_idx_bytes: u32,
        px: *mut u16,
    ) {
        write_px(px, *selection);
    }
}

#[derive(Copy, Clone)]
pub struct MapFill<'a>(pub &'a [u8; 256]);

impl<'a> Filler for MapFill<'a> {
    type Selected = &'a [u8; 256];
    #[inline]
    unsafe fn select(&self, _uv_dx: Vec2<F32>, _uv_dy: Vec2<F32>) -> Self::Selected {
        self.0
    }
    #[inline]
    unsafe fn write_pixel(
        selection: &mut Self::Selected,
        _uv_idx_bytes: u32,
        _half_uv_idx_bytes: u32,
        px: *mut u16,
    ) {
        let i = px.cast::<u8>().read();
        let o = selection[i as usize];
        write_px(px, o);
    }
}

pub struct Fb<E: Env> {
    ptr: *mut u16,
    ndc_scale: Vec2<i32>,
    ndc_offset: Vec2<F32>,
    phantom: PhantomData<E>,
}

impl<E: Env> Copy for Fb<E> {}
impl<E: Env> Clone for Fb<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E: Env> Fb<E> {
    pub const W: usize = E::W;
    pub const H: usize = E::H;
    pub const STRIDE: usize = E::STRIDE;
    pub const ROWS: usize = E::ROWS;

    pub const HALF_W: i32 = Self::W as i32 / 2;

    #[inline]
    pub fn new(ptr: *mut u16, config: &Config) -> Self {
        let half_h = config.screen_height as i32 >> 1;
        Self {
            ptr,
            ndc_scale: Vec2::new(Self::HALF_W, half_h),
            ndc_offset: Vec2::new(
                const { F32::from_f32(Self::HALF_W as f32 + 0.5) },
                F32::from_int(half_h) + F32::from_f32(0.5),
            ),
            phantom: PhantomData,
        }
    }

    #[inline(never)]
    #[cfg_attr(platform = "gba", link_section = ".fast_text")]
    #[cfg_attr(platform = "gba", instruction_set(arm::a32))]
    pub fn apply_background(self, background: &Background, offset: Vec2<F32>, config: &Config) {
        unsafe {
            let scale = F32::from_int(Background::DIM as i32) / 2 / config.screen_height as i32;
            let delta_x = F32::from_int(120) / Self::W as i32;
            for row in 0..config.screen_height {
                let offset = Vec2::new(
                    (offset.x * F32::from_f32(-4.0 / TAU) * F32::from_int(Background::DIM as i32))
                        .int(),
                    (-offset.y * F32::from_f32(0.55) * Background::DIM as i32
                        + F32::from_int(row as i32 - (config.screen_height as i32 >> 1)) * scale)
                        .int()
                        + Background::DIM as i32 / 2,
                );

                let src = (background.texels.as_ptr() as *const u8)
                    .add(offset.x.rem_euclid(Background::DIM as i32) as usize)
                    .add(offset.y.clamp(0, Background::DIM as i32 - 2) as usize * Background::DIM);
                let src = src
                    .add(src.align_offset(core::mem::size_of::<u16>()))
                    .cast::<u16>();

                #[cfg(not(platform = "gba"))]
                {
                    let mut src = src;
                    let mut dst = self.ptr_at(0, row);
                    let mut col = F32::zero();
                    for i in 0..Self::W {
                        dst.write(src.add(col.int() as usize).read());
                        col += delta_x;
                        dst = dst.add(1);
                    }
                }

                #[cfg(platform = "gba")]
                {
                    DMA3_SRC.write(src as _);
                    DMA3_COUNT.write(Self::W as u16 / 2);
                    DMA3_DEST.write(self.ptr_at(0, row) as *mut _);
                    DMA3_CONTROL.write(
                        DmaControl::new()
                            .with_dest_addr_control(DestAddrControl::Increment)
                            .with_src_addr_control(SrcAddrControl::Increment)
                            .with_start_time(DmaStartTime::Immediate)
                            .with_transfer_32bit(true)
                            .with_enabled(true),
                    );
                }
            }
        }
    }

    #[inline]
    pub unsafe fn ptr_at(self, x: usize, y: usize) -> *mut u16 {
        self.ptr.add(Self::STRIDE * y + x)
    }

    #[inline]
    unsafe fn put_tri<F: Filler>(
        self,
        a: Vec2<F32>,
        b: Vec2<F32>,
        c: Vec2<F32>,
        uv_a: Vec2<F32>,
        uv_b: Vec2<F32>,
        uv_c: Vec2<F32>,
        fill: F,
        metrics: &Metrics,
    ) {
        // Prevent overflows
        const PREC_AREA: i64 = 8;

        let area = (a.y - c.y).shr(PREC_AREA / 2) * (a.x - b.x).shr(PREC_AREA / 2)
            - (a.x - c.x).shr(PREC_AREA / 2) * (a.y - b.y).shr(PREC_AREA / 2);

        // Backface culling
        if area <= F32::zero() {
            metrics.late_backface_culls.count(1);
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

        #[inline]
        unsafe fn delta(a: F32, b: F32, span: F32) -> F32 {
            const LUT_SIZE: usize = 16;
            const fn generate_lut<const M: i64>() -> [math::F<i32, M>; 1 << LUT_SIZE]
            where
                [(); { M - 8 } as usize]:,
            {
                let mut arr = [math::F::<i32, M>::from_raw::<M>(0); 1 << LUT_SIZE];
                let mut i = 0;
                while i < 1 << LUT_SIZE {
                    arr[i] = math::F::<i32, M>::from_f32((1 << 8) as f32 / i as f32);
                    // Clamp LUT values to avoid overflow during multiply
                    if arr[i].to_raw::<8>() > math::F::<i32, M>::one().to_raw::<8>() {
                        arr[i] = math::F::<i32, M>::one();
                    }
                    i += 1;
                }
                arr
            }

            let out;
            #[cfg(platform = "gba")]
            {
                let lut = const { generate_lut::<15>() };
                out = (b - a) * *lut.get_unchecked(span.to_bits() as usize);
            }
            #[cfg(not(platform = "gba"))]
            {
                out = F32::from_f32((b - a).to_f32() / span.to_f32());
            }
            out
        }
        #[inline]
        unsafe fn delta2(a: Vec2<F32>, b: Vec2<F32>, mut span: F32) -> Vec2<F32> {
            a.map2(b, |a, b| delta(a, b, span))
        }

        let b_to_a = a.y - b.y;
        let b_to_c = c.y - b.y;
        let a_to_c = c.y - a.y;
        let c_to_a = a.y - c.y;

        // Calculate scanline position deltas
        let mut dx = (delta(b.x, a.x, b_to_a), delta(b.x, c.x, b_to_c));

        let get_subpx = |y: F32| F32::one() - y.rem_euclid(F32::one());
        let b_subpx = get_subpx(b.y);
        let c_subpx = get_subpx(c.y);
        let a_subpx = get_subpx(a.y);

        // + sub-pixel offset
        let mut x = (b.x + dx.0 * b_subpx, b.x + dx.1 * b_subpx);

        // Calculate texture deltas
        let uv_row = delta2(uv_b, uv_a, b_to_a);
        let (uv_dx, _uv_dy) = {
            const PREC_DELTAS: i64 = 4;
            let (dx_c, dy_c) = ((a.y - b.y).shr(PREC_DELTAS), (b.x - a.x).shr(PREC_DELTAS));
            let (dx_a, dy_a) = ((b.y - c.y).shr(PREC_DELTAS), (c.x - b.x).shr(PREC_DELTAS));
            let (dx_b, dy_b) = ((c.y - a.y).shr(PREC_DELTAS), (a.x - c.x).shr(PREC_DELTAS));

            #[cfg(platform = "gba")]
            let div_area = |x: F32| x * area.recip_prec_unchecked::<12, 16>();
            #[cfg(not(platform = "gba"))]
            let div_area = |x: F32| F32::from_f32(x.to_f32() / area.to_f32());
            (
                (uv_a * dx_a + uv_b * dx_b + uv_c * dx_c)
                    .map(|e| div_area(e).shr(PREC_AREA - PREC_DELTAS)),
                (uv_a * dy_a + uv_b * dy_b + uv_c * dy_c)
                    .map(|e| div_area(e).shr(PREC_AREA - PREC_DELTAS)),
            )
        };

        // Select the texture mipmap
        // TODO: Actually, we don't use uv_dy to save some time. This is not good.
        let mut selection = fill.select(uv_dx, uv_dx /*uv_dy*/);

        // Flatten the texture deltas into a single register
        let uv_dx_half = to_combined_uv(uv_dx.map(|e| e >> 1));
        let uv_dx = to_combined_uv(uv_dx);
        let mut uv = to_combined_uv(uv_b + uv_row * b_subpx);
        let mut uv_row = to_combined_uv(uv_row);

        // Places a 0.0-1.0 UV in a 32x32 texture to the top bits so that adding always wraps
        #[inline]
        fn to_combined_uv(uv: Vec2<F32>) -> u32 {
            ((uv.x.to_raw::<8>() as u32) << (32 - 5 - 8)) | (uv.y.to_raw::<8>() as u32 & 0x1FFF)
        }

        #[inline(always)]
        unsafe fn incr_by(mut a: u32, b: u32) -> u32 {
            #[cfg(target(arch = "arm"))]
            {
                core::arch::asm!(
                    "add {a}, {a}, {b}",
                    a = inlateout(reg) a,
                    b = in(reg) b,
                    options(pure, nostack, nomem, preserves_flags),
                );
            }
            #[cfg(not(target(arch = "arm")))]
            {
                a = a.wrapping_add(b);
            }
            a
        }

        #[inline]
        unsafe fn fill_pixel<F: Filler>(
            ptr: *mut u16,
            selection: &mut F::Selected,
            uv: u32,
            uv_dx_half: u32,
            metrics: &Metrics,
        ) {
            let uv_idx_bytes = (uv >> (32 - 5)) | (((uv >> 8) & 0x1F) << 5);

            let uv1 = uv.wrapping_add(uv_dx_half);
            let uv_idx_bytes1 = (uv1 >> (32 - 5)) | (((uv1 >> 8) & 0x1F) << 5);

            F::write_pixel(selection, uv_idx_bytes, uv_idx_bytes1, ptr);
            // metrics.pixels_drawn.count(1);
            // metrics.pixels_tested.count(1);

            #[cfg(feature = "capture_frame")]
            for _ in 0..500 {
                black_box(());
            }
        }

        #[inline]
        unsafe fn fill_scanline<F: Filler>(
            row_ptr: *mut u16,
            x_range: (F32, F32),
            selection: &mut F::Selected,
            mut uv: u32,
            uv_dx: u32,
            uv_dx_half: u32,
            metrics: &Metrics,
        ) {
            let mut ptr = row_ptr.add(x_range.0.int() as usize);
            let ptr_end = row_ptr.add(x_range.1.int() as usize);

            loop {
                if ptr >= ptr_end {
                    break;
                }
                fill_pixel::<F>(ptr, selection, uv, uv_dx_half, metrics);
                ptr = ptr.add(1);
                uv = incr_by(uv, uv_dx); // uv += uv_dx;
            }
        }

        #[inline]
        unsafe fn fill_half<E: Env, F: Filler>(
            row_ptr: &mut *mut u16,
            x: &mut (F32, F32),
            dx: (F32, F32),
            selection: &mut F::Selected,
            uv: &mut u32,
            uv_row: u32,
            uv_dx: u32,
            uv_dx_half: u32,
            row_end: *mut u16,
            metrics: &Metrics,
        ) {
            while *row_ptr < row_end {
                fill_scanline::<F>(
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
                *row_ptr = row_ptr.add(Fb::<E>::STRIDE as usize);
            }
        }

        let raster_start = metrics.raster_timer.start();

        let mut row_ptr = self.ptr.add(b.y.int() as usize * Self::STRIDE as usize) as _;
        if a.y <= c.y {
            fill_half::<E, F>(
                &mut row_ptr,
                &mut x,
                dx,
                &mut selection,
                &mut uv,
                uv_row,
                uv_dx,
                uv_dx_half,
                self.ptr.add(a.y.int() as usize * Self::STRIDE as usize) as _,
                metrics,
            );
            dx.0 = delta(a.x, c.x, a_to_c);
            x.0 = a.x + dx.0 * a_subpx;
            let uv_row_fp = delta2(uv_a, uv_c, a_to_c);
            uv = to_combined_uv(uv_a + uv_row_fp * a_subpx);
            uv_row = to_combined_uv(uv_row_fp);
            fill_half::<E, F>(
                &mut row_ptr,
                &mut x,
                dx,
                &mut selection,
                &mut uv,
                uv_row,
                uv_dx,
                uv_dx_half,
                self.ptr.add(c.y.int() as usize * Self::STRIDE as usize) as _,
                metrics,
            );
        } else {
            fill_half::<E, F>(
                &mut row_ptr,
                &mut x,
                dx,
                &mut selection,
                &mut uv,
                uv_row,
                uv_dx,
                uv_dx_half,
                self.ptr.add(c.y.int() as usize * Self::STRIDE as usize) as _,
                metrics,
            );
            dx.1 = delta(c.x, a.x, c_to_a);
            x.1 = c.x + dx.1 * c_subpx;
            fill_half::<E, F>(
                &mut row_ptr,
                &mut x,
                dx,
                &mut selection,
                &mut uv,
                uv_row,
                uv_dx,
                uv_dx_half,
                self.ptr.add(a.y.int() as usize * Self::STRIDE as usize) as _,
                metrics,
            );
        }

        metrics.raster_timer.stop(raster_start);
    }

    #[inline]
    pub fn project_point(&self, p: Vec3<F32>, config: &Config) -> Vec2<F32> {
        const LUT_SIZE: usize = 16;
        // Custom recip LUT for projection, designed to be very quick
        #[inline(always)]
        fn recip<const M: i64>(x: F<i32, 6>) -> F<i32, M> {
            const fn generate_lut<const M: i64>() -> [F<i32, M>; 1 << LUT_SIZE] {
                let mut arr = [F::<i32, M>::from_raw::<M>(0); 1 << LUT_SIZE];
                let mut i = 0;
                while i < 1 << LUT_SIZE {
                    arr[i] = F::<i32, M>::from_f32((1 << 6) as f32 / i as f32);
                    i += 1;
                }
                arr
            }

            let lut = const { generate_lut::<M>() };
            // Don't do anything fancy. Interpret fixed-point number as u32, AND-out higher bits and use as index
            // Much, much faster
            *index(&lut, x.to_bits() as usize)
        }

        let recip = recip::<14>(p.z.max(F32::from_f32(0.5)).conv());

        let t = self
            .ndc_scale
            .map2(p.xy(), |e, p| recip.mul_raw(p).conv() * e)
            + self.ndc_offset;

        // let t = t.map2(Vec2::new(Self::W, config.screen_height), |e, sz| {
        //     e.clamp(F32::zero(), F32::from_int(sz as i32))
        // });

        t
    }

    #[inline(never)]
    #[cfg_attr(platform = "gba", link_section = ".fast_text")]
    #[cfg_attr(platform = "gba", instruction_set(arm::a32))]
    fn render_tri_subclip(
        self,
        a: Vec3<F32>,
        b: Vec3<F32>,
        c: Vec3<F32>,
        uv_a: Vec2<F32>,
        uv_b: Vec2<F32>,
        uv_c: Vec2<F32>,
        fill: FillData,
        prng: u16,
        config: &Config,
        metrics: &Metrics,
    ) {
        let _ = prng;

        let draw_start = metrics.draw_timer.start();

        metrics.polygons_subclips.count(1);

        let a = self.project_point(a, config);
        let b = self.project_point(b, config);
        let c = self.project_point(c, config);

        unsafe {
            if DEBUG_SUBDIVISION {
                self.put_tri(a, b, c, uv_a, uv_b, uv_c, FlatFill(prng), metrics);
            } else if SMALL_FLAT_SIZE.map_or(false, |sfs| {
                (a.y - c.y) * (a.x - b.x) - (a.x - c.x) * (a.y - b.y) <= F32::from_int(sfs)
            }) {
                let fill = Fill::<{ !ALPHA }, { !DOUBLE }, FLAT> { data: fill };
                self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics);
            } else if likely(config.textures) && !DEBUG_COLLISION {
                if likely(!config.double_hres) {
                    if likely(fill.color & 0x8000 == 0) {
                        let fill = Fill::<{ !ALPHA }, { !DOUBLE }, { !FLAT }> { data: fill };
                        self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics);
                    } else if likely(fill.color & 0x4000 == 0) {
                        let fill = Fill::<ALPHA, { !DOUBLE }, { !FLAT }> { data: fill };
                        in_iwram(|| self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics));
                    } else {
                        let fill = MapFill(
                            color_constants()
                                .remaps
                                .get_unchecked(fill.color as u8 as usize),
                        );
                        in_iwram(|| self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics));
                    }
                } else {
                    if likely(fill.color & 0x8000 == 0) {
                        let fill = Fill::<{ !ALPHA }, DOUBLE, { !FLAT }> { data: fill };
                        in_iwram(|| self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics));
                    } else if likely(fill.color & 0x4000 == 0) {
                        let fill = Fill::<ALPHA, DOUBLE, { !FLAT }> { data: fill };
                        in_iwram(|| self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics));
                    } else {
                        let fill = MapFill(
                            color_constants()
                                .remaps
                                .get_unchecked(fill.color as u8 as usize),
                        );
                        in_iwram(|| self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics));
                    }
                }
            } else {
                if likely(fill.color & 0x8000 == 0) {
                    let fill = Fill::<{ !ALPHA }, { !DOUBLE }, FLAT> { data: fill };
                    in_iwram(|| self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics));
                } else if likely(fill.color & 0x4000 == 0) {
                    let fill = Fill::<ALPHA, { !DOUBLE }, FLAT> { data: fill };
                    in_rom(|| self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics));
                } else {
                    let fill = MapFill(
                        color_constants()
                            .remaps
                            .get_unchecked(fill.color as u8 as usize),
                    );
                    in_iwram(|| self.put_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics));
                }
            }
        }
        metrics.draw_timer.stop(draw_start);
    }

    #[inline]
    fn render_tri_clip(
        self,
        a: Vec3<F32>,
        b: Vec3<F32>,
        c: Vec3<F32>,
        uv_a: Vec2<F32>,
        uv_b: Vec2<F32>,
        uv_c: Vec2<F32>,
        clip_mask: u8,
        fill: FillData,
        prng: u16,
        config: &Config,
        metrics: &Metrics,
    ) {
        let clip_start = metrics.clip_timer.start();

        let tri = Tri {
            a: Vertex { pos: a, attr: uv_a },
            b: Vertex { pos: b, attr: uv_b },
            c: Vertex { pos: c, attr: uv_c },
        };

        let mut prng = prng;

        let mut clip_queue = &mut [MaybeUninit::uninit(); 16];
        clip_queue[0].write(tri);
        let mut clip_len = 1;

        let mut is_clipped = false;

        macro_rules! do_clip {
            ($dir:expr, $is_clip:expr) => {
                let dir = $dir.map(F32::from_int);
                let is_clip = $is_clip;
                // Clipping triangles can sometimes produce absurd results due to imprecision. Clamping the vertices
                // to the frustum plane prevent out-of-bounds triangles.
                for idx in 0..clip_len {
                    let tri = *index(clip_queue, idx).assume_init_ref();
                    let old_is_clipped = is_clipped;
                    is_clipped = true;
                    match (is_clip(tri.a.pos), is_clip(tri.b.pos), is_clip(tri.c.pos)) {
                        // Non clipped, render as-is
                        (false, false, false) => is_clipped = old_is_clipped,
                        // All clipped, skip
                        (true, true, true) => {
                            // Insert fake, zero-size triangle. Edge case.
                            index_mut(clip_queue, idx).write(Tri::new(
                                Vertex { pos: Vec3::zero(), attr: Vec2::zero() },
                                Vertex { pos: Vec3::zero(), attr: Vec2::zero() },
                                Vertex { pos: Vec3::zero(), attr: Vec2::zero() },
                            ));
                        }
                        // Two vertices clipped, triangle dimensions get shrunk
                        (false, true, true) => {
                            index_mut(clip_queue, idx).write(Tri::new(
                                tri.a,
                                intersect(Edge::new(tri.a, tri.b), dir),
                                intersect(Edge::new(tri.a, tri.c), dir),
                            ));
                        }
                        (true, false, true) => {
                            index_mut(clip_queue, idx).write(Tri::new(
                                intersect(Edge::new(tri.b, tri.a), dir),
                                tri.b,
                                intersect(Edge::new(tri.b, tri.c), dir),
                            ));
                        }
                        (true, true, false) => {
                            index_mut(clip_queue, idx).write(Tri::new(
                                intersect(Edge::new(tri.c, tri.a), dir),
                                intersect(Edge::new(tri.c, tri.b), dir),
                                tri.c,
                            ));
                        }
                        // One vertex clipped, triangle gets turned into two
                        (true, false, false) => {
                            let ba = intersect(Edge::new(tri.b, tri.a), dir);
                            let b =
                                Tri::new(ba, tri.c, intersect(Edge::new(tri.c, tri.a), dir));
                            let a = Tri::new(ba, tri.b, tri.c);
                            index_mut(clip_queue, idx).write(b);
                            index_mut(clip_queue, clip_len).write(a);
                            clip_len += 1;
                        }
                        (false, true, false) => {
                            let cb = intersect(Edge::new(tri.c, tri.b), dir);
                            let b =
                                Tri::new(cb, tri.a, intersect(Edge::new(tri.a, tri.b), dir));
                            let a = Tri::new(cb, tri.c, tri.a);
                            index_mut(clip_queue, idx).write(b);
                            index_mut(clip_queue, clip_len).write(a);
                            clip_len += 1;
                        }
                        (false, false, true) => {
                            let ac = intersect(Edge::new(tri.a, tri.c), dir);
                            let b =
                                Tri::new(ac, tri.b, intersect(Edge::new(tri.b, tri.c), dir));
                            let a = Tri::new(ac, tri.a, tri.b);
                            index_mut(clip_queue, idx).write(b);
                            index_mut(clip_queue, clip_len).write(a);
                            clip_len += 1;
                        }
                    }
                }
            };
        }

        unsafe {
            if clip_mask & 0b00100 != 0 {
                do_clip!(Vec3::new(0, 1, 1), |p: Vec3<F32>| -p.y > p.z);
            }
            if clip_mask & 0b01000 != 0 {
                do_clip!(Vec3::new(0, -1, 1), |p: Vec3<F32>| p.y > p.z);
            }
            if clip_mask & 0b00001 != 0 {
                do_clip!(Vec3::new(-1, 0, 1), |p: Vec3<F32>| p.x > p.z);
            }
            if clip_mask & 0b00010 != 0 {
                do_clip!(Vec3::new(1, 0, 1), |p: Vec3<F32>| -p.x > p.z);
            }
        }

        if is_clipped {
            metrics.clipped_polygons.count(1);
        }

        metrics.clip_timer.stop(clip_start);

        unsafe {
            for tri in clip_queue.get_unchecked(..clip_len) {
                let tri = tri.assume_init_ref();
                prng = prng.wrapping_add(13223);

                self.render_tri_subclip(
                    tri.a.pos, tri.b.pos, tri.c.pos, tri.a.attr, tri.b.attr, tri.c.attr, fill,
                    prng, config, metrics,
                );
            }
        }
    }

    #[inline]
    pub fn render_tri(
        self,
        a: Vec3<F32>,
        b: Vec3<F32>,
        c: Vec3<F32>,
        uv_a: Vec2<F32>,
        uv_b: Vec2<F32>,
        uv_c: Vec2<F32>,
        clip_mask: u8,
        fill: FillData,
        prng: u16,
        config: &Config,
        metrics: &Metrics,
    ) {
        metrics.polygons_drawn.count(1);

        if clip_mask == 0 {
            return self.render_tri_subclip(a, b, c, uv_a, uv_b, uv_c, fill, prng, config, metrics);
        } else {
            return self.render_tri_clip(
                a, b, c, uv_a, uv_b, uv_c, clip_mask, fill, prng, config, metrics,
            );
        }
    }
}

// The edge must intersect or touch the plane
#[inline(always)]
fn intersect(edge: Edge<Vec3<F32>, Vec2<F32>>, dir: Vec3<F32>) -> Vertex<Vec3<F32>, Vec2<F32>> {
    let ba = (edge.a.pos - edge.b.pos).dot(dir).conv::<6>();
    let dot = edge
        .a
        .pos
        .map(|e| e.conv::<11>())
        .dot(dir.map(|e| e.conv::<11>()));
    let t = dot * ba.recip_prec::<12, 14>();
    Vertex {
        pos: edge.a.pos + (edge.b.pos - edge.a.pos).map(|e| e * t),
        attr: edge.a.attr + (edge.b.attr - edge.a.attr).map(|e| e * t),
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
