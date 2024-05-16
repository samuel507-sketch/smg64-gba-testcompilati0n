use super::*;

pub static GRAPHICS: GlobalState<Graphics> = GlobalState::new(Graphics {
    flip: GbaCell::new(false),
});

pub struct Graphics {
    flip: GbaCell<bool>,
}

impl Graphics {
    pub const STRIDE: usize = 240;
    pub const ROWS: usize = 160;

    pub fn draw_frame<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut Frame) -> R,
    {
        let flip = self.flip.read();
        let start = VIDEO3_VRAM.into_block::<{ Self::STRIDE * Self::ROWS }>();
        let mut frame = if flip {
            Frame { base: start.as_mut_ptr() }
        } else {
            Frame { base: start.index(Self::STRIDE * Frame::H).as_mut_ptr() }
        };
        let r = f(&mut frame);
        self.flip.write(!flip);

        // Update display state
        DISPCNT.write(DisplayControl::new()
            .with_video_mode(VideoMode::_3)
            .with_show_bg2(true));
        BG2PA.write(const { Fixed::<i16, 8>::from_raw((256.0 * (Frame::W - 1) as f32 / Graphics::STRIDE as f32) as i16) });
        BG2PD.write(const { Fixed::<i16, 8>::from_raw((256.0 * Frame::H as f32 / Graphics::ROWS as f32) as i16) });
        BG2X.write(Fixed::<i32, 8>::from_raw((flip as i32) << 8));
        BG2Y.write(Fixed::<i32, 8>::from_raw((Frame::H as i32 * flip as i32) << 8));

        r
    }
}

pub struct Frame { base: *mut Color }

impl Frame {
    pub const W: usize = 240;
    pub const H: usize = 80;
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

    #[link_section = ".iwram"]
    #[inline(never)]
    #[instruction_set(arm::a32)]
    pub unsafe fn put_tri(
        &mut self,
        a: Vec2<Fp>,
        b: Vec2<Fp>,
        c: Vec2<Fp>,
        color: Color,
    ) {
        let min = Vec2::<Fp>::max(Vec2::min(Vec2::min(a, b), c), Vec2::zero());
        let max = Vec2::<Fp>::min(
            Vec2::max(Vec2::max(a, b), c),
            Vec2::new(Fb::W as i32, Fb::H as i32).map(Fp::from_i32),
        );
        let sz = max - min;

        if sz.x <= 0 || sz.y <= 0 {
            return;
        }

        // Order polygons so that the top is in the middle
        let (a, b, c) = if min.y == a.y {
            (c, a, b)
        } else if min.y == b.y {
            (a, b, c)
        } else {
            (b, c, a)
        };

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

        let mut y = min.y;
        let mut ptr = self.base.add(min.y as usize * Self::STRIDE + min.x as usize);
        while y < max.y {
            let ptr_end = ptr.add(sz.x as usize);
            while ptr != ptr_end {
                if (edge_a | edge_b | edge_c) >= 0 {
                    ptr.write(color);
                }
                edge_a += dx_a;
                edge_b += dx_b;
                edge_c += dx_c;
                ptr = ptr.add(1);
            }

            edge_a += dn_a;
            edge_b += dn_b;
            edge_c += dn_c;
            ptr = ptr.add(Self::STRIDE - sz.x as usize);
            y += 1;
        }
    }
}
