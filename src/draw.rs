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
    fn select(
        &self,
        uv_dx: Vec2<Fp<UV_BITS>>,
        uv_dy: Vec2<Fp<UV_BITS>>,
        usage: u32,
    ) -> Self::Selected;
    fn sample(selection: &mut Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> Option<u16>;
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
    fn sample(selection: &mut Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> Option<u16> {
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
    fn sample(selection: &mut Self::Selected, uv: Vec2<Fp<UV_BITS>>) -> Option<u16> {
        Some(*selection)
    }
}

const PERSPECTIVE_TEXTURING: bool = false;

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
    #[inline(always)]
    #[instruction_set(arm::a32)]
    pub unsafe fn put_small_tri<F: Filler>(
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
        let min = Vec2::<i32>::max(Vec2::min(Vec2::min(a, b), c), Vec2::zero());
        let max = Vec2::<i32>::min(
            Vec2::max(Vec2::max(a, b), c),
            Vec2::new(Fb::W as i32, Fb::H as i32),
        );
        let sz = max - min;

        if sz.x <= 0 || sz.y <= 0 {
            return;
        }

        // Order polygons so that the top is in the middle
        let (a, b, c, uv_a, uv_b, uv_c) = if min.y == a.y {
            (c, a, b, uv_c, uv_a, uv_b)
        } else if min.y == b.y {
            (a, b, c, uv_a, uv_b, uv_c)
        } else {
            (b, c, a, uv_b, uv_c, uv_a)
        };

        #[inline(always)]
        fn edge(a: Vec2<i32>, b: Vec2<i32>, p: Vec2<i32>) -> i32 {
            (p.x - b.x) * (a.y - b.y) - (p.y - b.y) * (a.x - b.x)
        }
        #[inline(always)]
        fn dx(a: Vec2<i32>, b: Vec2<i32>) -> i32 {
            a.y - b.y
        }
        #[inline(always)]
        fn dy(a: Vec2<i32>, b: Vec2<i32>) -> i32 {
            b.x - a.x
        }

        let area = edge(a, b, c);
        if area <= 0 {
            return;
        }

        let mut edge_a = edge(b, c, min);
        let mut edge_b = edge(c, a, min);
        let mut edge_c = edge(a, b, min);

        let dx_a = dx(b, c);
        let dx_b = dx(c, a);
        let dx_c = dx(a, b);

        let dy_a = dy(b, c);
        let dy_b = dy(c, a);
        let dy_c = dy(a, b);

        let dn_a = dy_a - dx_a * sz.x;
        let dn_b = dy_b - dx_b * sz.x;
        let dn_c = dy_c - dx_c * sz.x;

        #[inline(always)]
        fn uv_at(
            p: Vec2<i32>,
            a: Vec2<i32>,
            b: Vec2<i32>,
            c: Vec2<i32>,
            uv_a: Vec2<Fp<UV_BITS>>,
            uv_b: Vec2<Fp<UV_BITS>>,
            uv_c: Vec2<Fp<UV_BITS>>,
        ) -> Vec2<Fp<UV_BITS>> {
            let edge_a = edge(b, c, p);
            let edge_b = edge(c, a, p);
            let edge_c = edge(a, b, p);
            (uv_a * Fp::from_i32(edge_a)
                + uv_b * Fp::from_i32(edge_b)
                + uv_c * Fp::from_i32(edge_c))
        }

        #[inline(always)]
        fn uv_diff(
            diff: Vec2<i32>,
            a: Vec2<i32>,
            b: Vec2<i32>,
            c: Vec2<i32>,
            uv_a: Vec2<Fp<UV_BITS>>,
            uv_b: Vec2<Fp<UV_BITS>>,
            uv_c: Vec2<Fp<UV_BITS>>,
        ) -> Vec2<Fp<UV_BITS>> {
            #[inline(always)]
            fn edge_diff(a: Vec2<i32>, b: Vec2<i32>, diff: Vec2<i32>) -> i32 {
                diff.x * (a.y - b.y) - diff.y * (a.x - b.x)
            }

            let edge_diff_a = edge_diff(b, c, diff);
            let edge_diff_b = edge_diff(c, a, diff);
            let edge_diff_c = edge_diff(a, b, diff);
            (uv_a * Fp::from_i32(edge_diff_a)
                + uv_b * Fp::from_i32(edge_diff_b)
                + uv_c * Fp::from_i32(edge_diff_c))
        }

        #[inline(always)]
        fn uv_diff_x(
            diff_x: i32,
            a: Vec2<i32>,
            b: Vec2<i32>,
            c: Vec2<i32>,
            uv_a: Vec2<Fp<UV_BITS>>,
            uv_b: Vec2<Fp<UV_BITS>>,
            uv_c: Vec2<Fp<UV_BITS>>,
        ) -> Vec2<Fp<UV_BITS>> {
            #[inline(always)]
            fn edge_diff(a: Vec2<i32>, b: Vec2<i32>, diff_x: i32) -> i32 {
                diff_x * (a.y - b.y)
            }

            let edge_diff_a = edge_diff(b, c, diff_x);
            let edge_diff_b = edge_diff(c, a, diff_x);
            let edge_diff_c = edge_diff(a, b, diff_x);
            (uv_a * Fp::from_i32(edge_diff_a)
                + uv_b * Fp::from_i32(edge_diff_b)
                + uv_c * Fp::from_i32(edge_diff_c))
        }

        #[inline(always)]
        fn uv_diff_y(
            diff_y: i32,
            a: Vec2<i32>,
            b: Vec2<i32>,
            c: Vec2<i32>,
            uv_a: Vec2<Fp<UV_BITS>>,
            uv_b: Vec2<Fp<UV_BITS>>,
            uv_c: Vec2<Fp<UV_BITS>>,
        ) -> Vec2<Fp<UV_BITS>> {
            #[inline(always)]
            fn edge_diff(a: Vec2<i32>, b: Vec2<i32>, diff_y: i32) -> i32 {
                diff_y * (b.x - a.x)
            }

            let edge_diff_a = edge_diff(b, c, diff_y);
            let edge_diff_b = edge_diff(c, a, diff_y);
            let edge_diff_c = edge_diff(a, b, diff_y);
            (uv_a * Fp::from_i32(edge_diff_a)
                + uv_b * Fp::from_i32(edge_diff_b)
                + uv_c * Fp::from_i32(edge_diff_c))
        }

        let uv_min = uv_at(min, a, b, c, uv_a, uv_b, uv_c);
        let uv_r = uv_diff_x(sz.x, a, b, c, uv_a, uv_b, uv_c);
        let uv_d = uv_diff_y(sz.y, a, b, c, uv_a, uv_b, uv_c);
        let mut uv = uv_min / Fp::from_i32(area);
        let uv_dx = uv_r / (Fp::from_i32(area) * Fp::from_i32(sz.x));
        let uv_dy = uv_d / (Fp::from_i32(area) * Fp::from_i32(sz.y));
        let uv_dn = uv_dy - uv_dx * Fp::from_i32(sz.x);

        let mut selection = fill.select(uv_dx, uv_dy, area as u32);

        let raster_start = metrics.raster_timer.start();

        let mut y = min.y;
        let mut ptr = self.ptr_at(min.x as usize, min.y as usize);
        while y < max.y {
            let ptr_end = ptr.add(sz.x as usize);
            while ptr != ptr_end {
                if (edge_a | edge_b | edge_c) >= 0 {
                    if ptr.cast::<i16>().read() >= 0 {
                        if let Some(sample) = F::sample(&mut selection, uv) {
                            ptr.cast::<u16>().write(sample);
                        }
                        metrics.pixels_drawn.count(1);
                    }
                    metrics.pixels_tested.count(1);
                }
                edge_a += dx_a;
                edge_b += dx_b;
                edge_c += dx_c;
                uv += uv_dx;
                ptr = ptr.add(1);
            }

            edge_a += dn_a;
            edge_b += dn_b;
            edge_c += dn_c;
            uv += uv_dn;
            ptr = ptr.add(Fb::STRIDE - sz.x as usize);
            y += 1;
        }

        metrics.raster_timer.stop(raster_start);
    }

    #[link_section = ".iwram"]
    #[inline(never)]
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
        // return self.put_small_tri(a, b, c, uv_a, uv_b, uv_c, fill, metrics);

        let min = Vec2::<i32>::min(Vec2::min(a, b), c);
        let max = Vec2::<i32>::max(Vec2::max(a, b), c);

        // Don't do extra work if the polygon is OOB
        // if min.x >= Fb::W as i32 || max.x <= 0 {
        //     return;
        // }

        // Order polygons so that the top is in the middle
        // Required for future steps
        let (a, b, c, uv_a, uv_b, uv_c) = if min.y == a.y {
            (c, a, b, uv_c, uv_a, uv_b)
        } else if min.y == b.y {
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
            (end - start) * recip::<1>(span.max(1))
        }

        let mut x = (Fp::from_i32(b.x), Fp::from_i32(b.x));
        let mut y = b.y;
        let mut dx = (
            delta(Fp::from_i32(b.x), Fp::from_i32(a.x), a.y - b.y),
            delta(Fp::from_i32(b.x), Fp::from_i32(c.x), c.y - b.y),
        );

        let mut uv = (uv_b, uv_b);
        let mut uv_row = (
            (uv_a - uv_b).map(|e| e * recip::<1>(a.y - b.y).conv()),
            (uv_c - uv_b).map(|e| e * recip::<1>(c.y - b.y).conv()),
        );
        let uv_dx = if a.y < c.y {
            let x_r = x.1 + dx.1 * (a.y - b.y);
            let uv_r = uv_b + uv_row.1 * Fp::from_i32(a.y - b.y);
            (uv_r - uv_a) * recip::<1>(x_r.int() - a.x).conv()
        } else {
            let x_l = x.0 + dx.0 * (c.y - b.y);
            let uv_l = uv_b + uv_row.0 * Fp::from_i32(c.y - b.y);
            (uv_c - uv_l) * recip::<1>(c.x - x_l.int()).conv()
        };
        let mut z = (b_z, b_z);
        let mut z_row = (
            (a_z - b_z) * recip::<1>(a.y - b.y).conv(),
            (c_z - b_z) * recip::<1>(c.y - b.y).conv(),
        );
        let z_dx = if a.y < c.y {
            let x_r = x.1 + dx.1 * (a.y - b.y);
            let z_r = b_z + z_row.1 * Fp::from_i32(a.y - b.y);
            (z_r - a_z) * recip::<1>(x_r.int() - a.x).conv()
        } else {
            let x_l = x.0 + dx.0 * (c.y - b.y);
            let z_l = b_z + z_row.0 * Fp::from_i32(c.y - b.y);
            (c_z - z_l) * recip::<1>(c.x - x_l.int()).conv()
        };

        let mut selection = fill.select(uv_dx, uv_dx /*uv_dy*/, area as u32);

        #[inline(always)]
        unsafe fn fill_scanline<F: Filler>(
            row_ptr: *mut u16,
            x_range: (Fp, Fp),
            selection: &mut F::Selected,
            mut uv: Vec2<Fp<UV_BITS>>,
            uv_dx: Vec2<Fp<UV_BITS>>,
            mut z: Fp,
            z_dx: Fp,
            metrics: &Metrics,
        ) {
            let mut ptr = row_ptr.add(x_range.0.int().max(0) as usize);
            let ptr_end = row_ptr.add(x_range.1.int().min(Fb::W as i32 - 1) as usize);

            while ptr <= ptr_end {
                let old_px = ptr.cast::<i16>().read();
                if old_px >= 0 {
                    let uv = if PERSPECTIVE_TEXTURING {
                        (uv * recip::<256>(z.int().clamp(-2047, 2047))).map(|e| e.shr(8))
                    } else {
                        uv
                    };
                    if let Some(sample) = F::sample(selection, uv) {
                        ptr.write(sample);
                    }
                    // ptr.write(Color::new()
                    //     .with_red(uv.x.shl(5).int() as u16)
                    //     .with_green(uv.y.shl(5).int() as u16)
                    //     // .with_blue((z * 3).int().clamp(0, 31) as u16)
                    //     .0 | 0x8000);
                    metrics.pixels_drawn.count(1);
                }
                metrics.pixels_tested.count(1);

                uv += uv_dx;
                z += z_dx;
                ptr = ptr.add(1);

                #[cfg(feature = "capture_frame")]
                for _ in 0..20000 {
                    black_box(());
                }
            }
        }

        #[inline(always)]
        unsafe fn fill_half<F: Filler>(
            mut row_ptr: *mut u16,
            x: &mut (Fp, Fp),
            dx: (Fp, Fp),
            selection: &mut F::Selected,
            uv: &mut Vec2<Fp<UV_BITS>>,
            uv_row: Vec2<Fp<UV_BITS>>,
            uv_dx: Vec2<Fp<UV_BITS>>,
            z: &mut Fp,
            z_row: Fp,
            z_dx: Fp,
            y: &mut i32,
            end: i32,
            metrics: &Metrics,
        ) {
            while *y < end {
                if *y > 0 && *y < Fb::H as i32 {
                    fill_scanline::<F>(
                        row_ptr,
                        x.clone(),
                        selection,
                        *uv,
                        uv_dx,
                        *z,
                        z_dx,
                        metrics,
                    );
                }
                x.0 += dx.0;
                x.1 += dx.1;
                *uv += uv_row;
                *z += z_row;
                *y += 1;
                row_ptr = row_ptr.add(Fb::STRIDE as usize);
            }
        }

        if a.y < c.y {
            fill_half::<F>(
                self.ptr_at(0, y as usize) as _,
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
            uv_row.0 = (uv_c - uv_a).map(|e| e / (c.y - a.y).max(1));
            uv.0 = uv_a;
            fill_half::<F>(
                self.ptr_at(0, y as usize) as _,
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
            fill_half::<F>(
                self.ptr_at(0, y as usize) as _,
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
            uv.1 = uv_c;
            fill_half::<F>(
                self.ptr_at(0, y as usize) as _,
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
    #[inline]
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
        let to_px = |p: Vec3<Fp>| {
            // SAFETY: We already clipped anything in front of the near plane
            // The shifts give us extra precision
            let stretch_x = unsafe { recip::<{ Self::HALF_W << 3 }>(p.z.shl(3).int().min(2047)) };
            let stretch_y = unsafe { recip::<{ Self::HALF_H << 3 }>(p.z.shl(3).int().min(2047)) };

            Vec2::new(
                (p.x * stretch_x).int() + Fb::HALF_W,
                (p.y * stretch_y).int() + Fb::HALF_H,
            )
        };

        let a_z = a.z; //unsafe { recip::<256>(a.z.int()) };
        let b_z = b.z; //unsafe { recip::<256>(b.z.int()) };
        let c_z = c.z; //unsafe { recip::<256>(c.z.int()) };

        if PERSPECTIVE_TEXTURING {
            uv_a = uv_a * a_z; // * unsafe { recip::<1>(a_z.int()) };
            uv_b = uv_b * b_z; // * unsafe { recip::<1>(b_z.int()) };
            uv_c = uv_c * c_z; // * unsafe { recip::<1>(c_z.int()) };
        }

        let mut a = to_px(a);
        let mut b = to_px(b);
        let mut c = to_px(c);

        let draw_start = metrics.draw_timer.start();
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
        prng: u16,
        metrics: &Metrics,
    ) {
        let clip_start = metrics.clip_timer.start();

        let is_inside = |p: Vec3<Fp>| p.z > Fp::one() && p.y.abs() < p.z;

        let inside_a = is_inside(a);
        let inside_b = is_inside(b);
        let inside_c = is_inside(c);

        if inside_a && inside_b && inside_c {
            metrics.clip_timer.stop(clip_start);
            self.render_tri_clipped(a, b, c, uv_a, uv_b, uv_c, fill, prng, metrics);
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
        let pl = Plane {
            pos: Vec3::zero(),
            dir: -Vec3::unit_x() + Vec3::unit_z(),
        };
        let pr = Plane {
            pos: Vec3::zero(),
            dir: Vec3::unit_x() + Vec3::unit_z(),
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
                                                metrics.clip_timer.stop(clip_start);
                                                self.render_tri_clipped(
                                                    tri.a.pos, tri.b.pos, tri.c.pos, tri.a.attr,
                                                    tri.b.attr, tri.c.attr, fill, prng, metrics,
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
