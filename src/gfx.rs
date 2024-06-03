use super::*;

pub static FLIP: GbaCell<bool> = GbaCell::new(false);
pub static GRAPHICS: GlobalState<Graphics> = GlobalState::new(Graphics);

pub struct Graphics;

unsafe extern "C" fn irq_handler(irq: IrqBits) {
    if irq.vblank() {
        let flip = FLIP.read();
        let detail = KEYINPUT.read().up();
        let offset = ((flip && detail) as i32 as f32) * 0.5;
        BG2Y.write(Fixed::<i32, 8>::from_raw(
            (256.0 * ((Frame::H - 1) as f32 + offset)) as i32,
        ));
        BG2PA.write(const { Fixed::<i16, 8>::from_raw(0) });
        BG2PB.write(const { Fixed::<i16, 8>::from_raw((256.0 * 1.0) as i16) });
        BG2PC.write(
            const { Fixed::<i16, 8>::from_raw((-256.0 * (Frame::H - 1) as f32 / 240.0) as i16) },
        );
        BG2PD.write(const { Fixed::<i16, 8>::from_raw(0) });
    }
}

impl Graphics {
    pub const STRIDE: usize = 160;
    pub const ROWS: usize = 128;

    pub fn draw_frame<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut Frame) -> R,
    {
        RUST_IRQ_HANDLER.write(Some(irq_handler));

        let detail = KEYINPUT.read().up();
        let flip = !FLIP.read();
        let start = VIDEO5_VRAM
            .get_frame(flip as usize)
            .unwrap()
            .into_block::<{ Self::STRIDE * Self::ROWS }>();
        let subpixel_offset = if !detail {
            Fp::zero()
        } else if flip {
            Fp::from_f32(-0.25)
        } else {
            Fp::from_f32(0.25)
        };
        let r = f(&mut Frame {
            base: start.as_mut_ptr(),
            subpixel_offset,
        });

        DISPCNT.write(
            DisplayControl::new()
                .with_video_mode(VideoMode::_5)
                .with_show_frame1(flip)
                .with_show_bg2(true),
        );

        FLIP.write(flip);
        r
    }
}

pub struct Frame {
    base: *mut Color,
    subpixel_offset: Fp,
}

impl Frame {
    pub const W: usize = 160;
    pub const H: usize = 120;
    pub const STRIDE: usize = Graphics::STRIDE;

    pub fn clear(&mut self, px: Color) {
        unsafe {
            static mut DMA_SRC: GbaCell<u32> = GbaCell::new(0);
            DMA_SRC.write(((px.0 as u32) << 16) | px.0 as u32);

            DMA3_SRC.write(core::ptr::addr_of!(DMA_SRC) as *const _);
            DMA3_DEST.write(self.base as *mut _);
            DMA3_COUNT.write((Self::STRIDE * Self::H) as u16 / 2);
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

    pub unsafe fn put(&mut self, x: i32, y: i32, px: Color) {
        self.base
            .add(y as usize * Self::STRIDE + x as usize)
            .write(px);
    }

    // #[link_section = ".iwram"]
    #[inline(never)]
    #[instruction_set(arm::a32)]
    pub unsafe fn put_tri_scanline(
        &mut self,
        mut a: Vec2<Fp>,
        mut b: Vec2<Fp>,
        mut c: Vec2<Fp>,
        color: Color,
    ) {
        // Order polygons so that the top is in the middle
        let min_y = a.y.min(b.y).min(c.y);
        let (a, b, c) = if min_y == a.y {
            (c, a, b)
        } else if min_y == b.y {
            (a, b, c)
        } else {
            (b, c, a)
        };

        #[inline(always)]
        unsafe fn scanline(mut ptr: *mut Color, end: *mut Color, color: Color) {
            while ptr < end {
                let old = ptr.read();
                ptr.write(Color(old.0 ^ color.0));

                ptr = ptr.add(1);
            }
        }

        #[inline(always)]
        unsafe fn half(
            mut span: (&mut Fp, &mut Fp),
            span_dx: (Fp, Fp),
            mut y: i32,
            end: i32,
            screen: *mut Color,
            color: Color,
        ) {
            while y < end {
                let row = screen.add(Frame::STRIDE * y as usize);
                scanline(
                    row.add(span.0.int() as usize),
                    row.add(span.1.int() as usize),
                    color,
                );
                *span.0 += span_dx.0;
                *span.1 += span_dx.1;
                y += 1;
            }
        }

        // TODO: Offset span according to y rounding

        #[inline(always)]
        fn dx_of(start: Vec2<Fp>, end: Vec2<Fp>) -> Fp {
            (end.x - start.x) / (end.y - start.y).max(Fp::one())
        }

        if a.y < c.y {
            let dx_ba = dx_of(b, a);
            let dx_bc = dx_of(b, c);
            let mut side = b.x;
            half(
                (&mut { b.x }, &mut side),
                (dx_ba, dx_bc),
                b.y.int(),
                a.y.int(),
                self.base,
                color,
            );
            let dx_ac = dx_of(a, c);
            half(
                (&mut { a.x }, &mut side),
                (dx_ac, dx_bc),
                a.y.int(),
                c.y.int(),
                self.base,
                color,
            );
        } else {
            let dx_ba = dx_of(b, a);
            let dx_bc = dx_of(b, c);
            let mut side = b.x;
            half(
                (&mut side, &mut { b.x }),
                (dx_ba, dx_bc),
                b.y.int(),
                c.y.int(),
                self.base,
                color,
            );
            let dx_ca = dx_of(c, a);
            half(
                (&mut side, &mut { c.x }),
                (dx_ba, dx_ca),
                c.y.int(),
                a.y.int(),
                self.base,
                color,
            );
        }
    }

    // #[link_section = ".iwram"]
    #[inline(never)]
    #[instruction_set(arm::a32)]
    pub unsafe fn put_tri(
        &mut self,
        mut a: Vec2<Fp>,
        mut b: Vec2<Fp>,
        mut c: Vec2<Fp>,
        color: Color,
    ) {
        // a.x -= self.subpixel_offset;
        // b.x -= self.subpixel_offset;
        // c.x -= self.subpixel_offset;
        a.y += self.subpixel_offset;
        b.y += self.subpixel_offset;
        c.y += self.subpixel_offset;

        if KEYINPUT.read().a() {
            a = a.map(|e| Fp::from_i32(e.int()));
            b = b.map(|e| Fp::from_i32(e.int()));
            c = c.map(|e| Fp::from_i32(e.int()));
        }

        if !KEYINPUT.read().b() {
            return self.put_tri_scanline(a, b, c, color);
        }

        let min = Vec2::<i32>::max(
            Vec2::min(Vec2::min(a.map(Fp::int), b.map(Fp::int)), c.map(Fp::int)),
            Vec2::zero(),
        );
        let max = Vec2::<i32>::min(
            Vec2::max(Vec2::max(a.map(Fp::int), b.map(Fp::int)), c.map(Fp::int)),
            Vec2::new(Self::W as i32, Self::H as i32),
        );
        let sz = max - min;

        #[inline(always)]
        fn edge(a: Vec2<Fp>, b: Vec2<Fp>, p: Vec2<Fp>) -> Fp {
            (p.x - b.x) * (a.y - b.y) - (p.y - b.y) * (a.x - b.x)
        }
        #[inline(always)]
        fn dx(a: Vec2<Fp>, b: Vec2<Fp>) -> Fp {
            a.y - b.y
        }
        #[inline(always)]
        fn dy(a: Vec2<Fp>, b: Vec2<Fp>) -> Fp {
            b.x - a.x
        }

        let area = edge(a, b, c);
        if area <= Fp::zero() {
            return;
        }

        let mut edge_a = edge(b, c, min.map(Fp::from_i32));
        let mut edge_b = edge(c, a, min.map(Fp::from_i32));
        let mut edge_c = edge(a, b, min.map(Fp::from_i32));

        let dx_a = dx(b, c);
        let dx_b = dx(c, a);
        let dx_c = dx(a, b);

        let dy_a = dy(b, c);
        let dy_b = dy(c, a);
        let dy_c = dy(a, b);

        let dn_a = dy_a - dx_a * sz.x;
        let dn_b = dy_b - dx_b * sz.x;
        let dn_c = dy_c - dx_c * sz.x;

        let mut y = min.y;
        while y <= max.y {
            let mut ptr = self.base.add(y as usize * Self::STRIDE + min.x as usize);
            let ptr_end = self.base.add(y as usize * Self::STRIDE + max.x as usize);
            while ptr < ptr_end {
                if (edge_a | edge_b | edge_c) >= Fp::zero() {
                    let old = ptr.read();
                    ptr.write(Color(old.0 ^ color.0));
                }
                edge_a += dx_a;
                edge_b += dx_b;
                edge_c += dx_c;
                ptr = ptr.add(1);
            }

            edge_a += dy_a - dx_a * sz.x;
            edge_b += dy_b - dx_b * sz.x;
            edge_c += dy_c - dx_c * sz.x;
            y += 1;
        }
    }
}
