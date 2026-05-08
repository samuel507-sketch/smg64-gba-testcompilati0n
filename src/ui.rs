//! Code for rendering UI elements.
//!
//! UI elements are rendered using the GBA's PPU-accelerated sprites.

use super::*;

fn palette() -> &'static [Color; 256] {
    unsafe { &*asset!("ui_palette.data" => [u16; 256]).as_ptr().cast() }
}

const MAX_ELEMENTS: usize = 128;
const OBJ_TILE_START: usize = 512;

#[derive(Default, Copy, Clone)]
pub enum ElementSize {
    #[default]
    _8x8,
    _16x16,
    _64x64,
}

#[derive(Default, Copy, Clone)]
pub struct UiElement {
    pub pos: Vec2<i16>,
    pub tile: u8,
    pub size: ElementSize,
}

impl UiElement {
    pub fn healthbar(health: u8, pos: Vec2<i16>) -> [Self; 2] {
        let base = 146;

        [
            UiElement {
                pos: pos + Vec2::new(8, 13),
                tile: (base + (8 - health as i16) * 2 + if health <= 1 { 16 } else { 0 }) as u8,
                size: ElementSize::_16x16,
            },
            UiElement {
                pos,
                tile: 204,
                size: ElementSize::_64x64,
            },
        ]
    }
}

pub struct Ui {
    elements: [UiElement; MAX_ELEMENTS],
    element_count: usize,
    last_element_count: usize,
}

#[unsafe(link_section = ".ewram")]
static UI: GlobalState<Option<Ui>> = GlobalState::new(None);

unsafe impl Send for Ui {}
unsafe impl Sync for Ui {}
impl Ui {
    /// SAFETY: Must only be called once.
    #[inline(never)]
    #[cfg(not(platform = "gba"))]
    pub unsafe fn global() -> &'static mut Self {
        UI.get_mut_unchecked().insert(Self {
            elements: [UiElement::default(); MAX_ELEMENTS],
            element_count: 0,
            last_element_count: 0,
        })
    }

    /// SAFETY: Must only be called once.
    #[inline(never)]
    #[cfg_attr(platform = "gba", instruction_set(arm::t32))]
    #[cfg(platform = "gba")]
    pub unsafe fn global() -> &'static mut Self {
        // Set up palette
        unsafe {
            (*OBJ_PALETTE.as_slice_mut_ptr()).copy_from_slice(&palette()[..]);
        }

        // Set up tiles
        unsafe {
            (&mut (*OBJ_TILES.as_slice_mut_ptr()))[OBJ_TILE_START..]
                .copy_from_slice(asset!("ui_tiles.data" => [[u32; 8]; 512]));
        }

        // Set up affine parameters for scaling
        AFFINE_PARAM_A
            .get(0)
            .unwrap()
            .write(Fixed::<i16, 8>::wrapping_from(1).shr(0));
        AFFINE_PARAM_B
            .get(0)
            .unwrap()
            .write(Fixed::<i16, 8>::wrapping_from(0));
        AFFINE_PARAM_C
            .get(0)
            .unwrap()
            .write(Fixed::<i16, 8>::wrapping_from(0));
        AFFINE_PARAM_D
            .get(0)
            .unwrap()
            .write(Fixed::<i16, 8>::wrapping_from(1).shr(0));

        UI.get_mut_unchecked().insert(Self {
            elements: [UiElement::default(); MAX_ELEMENTS],
            element_count: 0,
            last_element_count: 0,
        })
    }

    pub fn add_element(&mut self, element: UiElement) {
        if self.element_count < MAX_ELEMENTS {
            self.elements[self.element_count] = element;
            self.element_count += 1;
        }
    }

    #[cfg(not(platform = "gba"))]
    pub fn update(&mut self) {
        // TODO
    }

    #[cfg(platform = "gba")]
    pub fn update(&mut self) {
        let mut obj_idx = 0;

        for i in 0..self.element_count {
            let elem = &self.elements[i];
            let obj = ObjAttr(
                ObjAttr0::new()
                    .with_bpp8(true)
                    .with_y(elem.pos.y as u16)
                    .with_style(ObjDisplayStyle::Affine)
                    .with_mode(ObjEffectMode::SemiTransparent)
                    .with_shape(ObjShape::Square),
                ObjAttr1::new()
                    .with_x(elem.pos.x as u16)
                    .with_affine_index(0)
                    .with_size(match elem.size {
                        ElementSize::_8x8 => 0,
                        ElementSize::_16x16 => 1,
                        ElementSize::_64x64 => 2,
                    }),
                ObjAttr2::new()
                    .with_tile_id(OBJ_TILE_START as u16 + elem.tile as u16 * 2)
                    .with_priority(0),
            );

            OBJ_ATTR_ALL.get(obj_idx).unwrap().write(obj);
            obj_idx += 1;
        }

        for i in obj_idx..self.last_element_count {
            OBJ_ATTR_ALL.get(i).unwrap().write(ObjAttr(
                ObjAttr0::new().with_style(ObjDisplayStyle::NotDisplayed),
                ObjAttr1::new(),
                ObjAttr2::new(),
            ));
        }

        self.last_element_count = self.element_count;
        self.element_count = 0;
    }
}

#[derive(Copy, Clone)]
pub struct Text<const N: usize = 64>(usize, [u8; N]);

impl<const N: usize> Text<N> {
    pub fn new() -> Self {
        Self(0, [0; N])
    }

    pub fn len(&self) -> usize {
        self.0
    }

    pub fn from_args(args: fmt::Arguments) -> Self {
        let mut this = Self::new();
        write!(&mut this, "{}", args).unwrap();
        this
    }

    #[track_caller]
    #[inline]
    pub fn as_elements(&self, pos: Vec2<i16>) -> impl Iterator<Item = UiElement> + '_ {
        (0..self.0).filter_map(move |i| {
            let tile = self.1[i];
            // Don't need to draw whitespace!
            if tile != b' ' {
                Some(UiElement {
                    pos: pos + Vec2::new(i as i16 * 7, 0),
                    tile,
                    size: ElementSize::_8x8,
                })
            } else {
                None
            }
        })
    }

    #[track_caller]
    #[inline]
    fn write_byte(&mut self, c: u8) {
        self.1.get_mut(self.0).map(|b| *b = c);
        self.0 += 1;
    }
}

impl<const N: usize> fmt::Write for Text<N> {
    #[track_caller]
    #[inline]
    fn write_char(&mut self, c: char) -> Result<(), fmt::Error> {
        self.write_byte(c as u8);
        Ok(())
    }
    #[track_caller]
    #[inline]
    fn write_str(&mut self, s: &str) -> Result<(), fmt::Error> {
        for c in s.chars() {
            self.write_char(c)?;
        }
        Ok(())
    }
}
