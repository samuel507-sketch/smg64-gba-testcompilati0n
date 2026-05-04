#![feature(
    generic_const_exprs,
    inline_const,
    const_fn_floating_point_arithmetic,
    cfg_target_compact
)]
#![allow(incomplete_features)]
#![no_std]

extern crate alloc;

pub mod util;

use alloc::{boxed::Box, vec::Vec};
use core::num::NonZeroU16;
use math::{F, F16, F32};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use vek::*;

pub type Idx = u16;

// IMPORTANT: Do not use `usize` here for data, it's not portable between the host architecture and the GBA

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct ModelPoint {
    pub pos: Vec3<F16>,
}

impl ModelPoint {
    #[inline]
    pub fn pos_fixed(&self) -> Vec3<F32> {
        self.pos.map(F16::cast)
    }

    #[inline]
    pub fn from_fixed(p: Vec3<F32>) -> Self {
        Self {
            pos: p.map(F32::cast),
        }
    }
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct ModelVert {
    pub point: Idx,
    pub uv: Vec2<F<i16, 4>>,
}

impl ModelVert {
    #[inline]
    pub const fn zero() -> Self {
        Self {
            point: 0,
            uv: Vec2::new(F::<i16, 4>::zero(), F::<i16, 4>::zero()),
        }
    }

    // Returns UV positions in range 0-32
    #[inline]
    pub fn uv_fixed(&self) -> Vec2<F32> {
        self.uv.map(|e| e.cast().conv())
    }

    #[inline]
    pub fn offset_uv(&mut self, offset: Vec2<F32>) {
        self.uv += offset.map(|e| e.conv().cast())
    }
}

pub trait ModelTri {
    fn new(
        a: ModelVert,
        b: ModelVert,
        c: ModelVert,
        norm: Vec3<F16>,
        min: Vec3<F16>,
        max: Vec3<F16>,
        tex: u16,
        tex_water: u16,
        color: u16,
        surface: Surface,
        face: Option<NonZeroU16>,
        uv_anim: Vec2<F16>,
        is_ledge: [bool; 3],
    ) -> Self;
    fn verts(&self) -> [ModelVert; 3];
}

#[repr(u16)]
pub enum SurfaceKind {
    Slide = 1 << 0,
    Slippery = 1 << 1,
    Unsolid = 1 << 2,
    Floor = 1 << 3,
    AnimateUV = 1 << 4,
    Monkeybars = 1 << 5,
    Doorway = 1 << 6,
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(transparent)]
pub struct Surface(pub u16);

impl Surface {
    #[inline]
    pub fn is(&self, kind: SurfaceKind) -> bool {
        self.0 & kind as u16 != 0
    }
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct StageTri {
    pub a: ModelVert,
    pub b: ModelVert,
    pub c: ModelVert,
    pub norm: Vec3<F16>,
    pub min: Vec3<F16>,
    pub max: Vec3<F16>,
    pub tex_id: u16,
    pub tex_water: u16,
    pub color: u16,
    pub surface: Surface,
    pub face: Option<NonZeroU16>,
    pub uv_anim: Vec2<F16>,
    pub ledges: u8,
    pub _padding: u8,
}

impl StageTri {
    #[inline]
    pub fn norm_fixed(&self) -> Vec3<F32> {
        self.norm.map(F16::cast)
    }
    #[inline]
    pub fn uv_anim_fixed(&self) -> Vec2<F32> {
        self.uv_anim.map(F16::cast)
    }
    #[inline]
    pub fn face(&self) -> Option<usize> {
        self.face.map(|f| f.get() as usize - 1)
    }

    // Return an iterator of the point indices in this triangle that form ledges
    #[inline]
    pub fn ledges(&self) -> impl Iterator<Item = [u16; 2]> + '_ {
        (0..3)
            .filter(move |i| (self.ledges >> i) & 1 != 0)
            .map(move |i| {
                [
                    [self.a.point, self.b.point, self.c.point][i],
                    [self.c.point, self.a.point, self.b.point][i],
                ]
            })
    }

    #[inline]
    pub fn ledge_flags(&self) -> [bool; 3] {
        [
            self.ledges & 1 != 0,
            self.ledges & 2 != 0,
            self.ledges & 4 != 0,
        ]
    }
}

impl ModelTri for StageTri {
    #[inline]
    fn new(
        a: ModelVert,
        b: ModelVert,
        c: ModelVert,
        norm: Vec3<F16>,
        min: Vec3<F16>,
        max: Vec3<F16>,
        tex_id: u16,
        tex_water: u16,
        color: u16,
        surface: Surface,
        face: Option<NonZeroU16>,
        uv_anim: Vec2<F16>,
        ledges: [bool; 3],
    ) -> Self {
        Self {
            a,
            b,
            c,
            norm,
            min,
            max,
            tex_id,
            tex_water,
            color,
            surface,
            face,
            uv_anim,
            ledges: ((ledges[0] as u8) << 0) | ((ledges[1] as u8) << 1) | ((ledges[2] as u8) << 2),
            _padding: 0,
        }
    }
    #[inline]
    fn verts(&self) -> [ModelVert; 3] {
        [self.a, self.b, self.c]
    }
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct FigureTri {
    pub a: ModelVert,
    pub b: ModelVert,
    pub c: ModelVert,
    pub norm: Vec3<F16>,
    pub tex_id: u16,
    pub tex_water: u16,
    pub color: u16,
}

impl FigureTri {
    #[inline]
    pub fn norm_fixed(&self) -> Vec3<F32> {
        self.norm.map(F16::cast)
    }
}

impl ModelTri for FigureTri {
    #[inline]
    fn new(
        a: ModelVert,
        b: ModelVert,
        c: ModelVert,
        norm: Vec3<F16>,
        _min: Vec3<F16>,
        _max: Vec3<F16>,
        tex_id: u16,
        tex_water: u16,
        color: u16,
        _surface: Surface,
        _face: Option<NonZeroU16>,
        _uv_anim: Vec2<F16>,
        _ledges: [bool; 3],
    ) -> Self {
        Self {
            a,
            b,
            c,
            norm,
            tex_id,
            tex_water,
            color,
        }
    }
    #[inline]
    fn verts(&self) -> [ModelVert; 3] {
        [self.a, self.b, self.c]
    }
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct AxisElem {
    pub tri_idx: Idx,
    pub axis_test: F16,
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct Billboard {
    // Relative to horizontal
    pub angle: F32,
    pub origin: ModelPoint,
    // Relative to origin point, in view space
    pub bounds_min: Vec2<F16>,
    pub bounds_max: Vec2<F16>,
    pub tex_id: u16,
    pub color: u16,
    pub _pad: u16,
}

#[derive(Copy, Clone, Debug)]
#[repr(C)]
pub struct Background {
    pub texels: [u8; Background::DIM * Background::DIM],
}

unsafe impl bytemuck::Zeroable for Background {
    #[inline]
    fn zeroed() -> Self {
        Self {
            texels: [0; Background::DIM * Background::DIM],
        }
    }
}
unsafe impl bytemuck::Pod for Background {}

impl Background {
    pub const DIM_L2: usize = 8;
    pub const DIM: usize = 1 << Self::DIM_L2;
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct Texture {
    pub texels: [[u8; Texture::DIM * Texture::DIM]; Texture::MIPMAPS],
}

impl Texture {
    pub const DIM_L2: usize = 5;
    pub const DIM: usize = 1 << Self::DIM_L2;
    pub const MIPMAPS: usize = 2;
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct ColorConstants {
    pub sky: u8,
    pub black: u8,
    pub palette: [u16; 256],
    pub gba_palette: [u16; 256],
    pub water_palette: [u16; 256],
    pub paused_palette: [u16; 256],
    pub lighten_palettes: [[u16; 256]; 16],
    pub remaps: [[u8; 256]; 4],
}

#[derive(Copy, Clone, Debug)]
#[repr(C)]
pub struct OrderedAxes<T> {
    pub pos_x: T,
    pub neg_x: T,
    pub pos_y: T,
    pub neg_y: T,
    pub pos_z: T,
    pub neg_z: T,
}

unsafe impl<T: bytemuck::Zeroable> bytemuck::Zeroable for OrderedAxes<T> {}
unsafe impl<T: bytemuck::Pod> bytemuck::Pod for OrderedAxes<T> {}

impl<T> OrderedAxes<T> {
    #[inline]
    pub const fn all(x: T) -> Self
    where
        T: Copy,
    {
        Self {
            pos_x: x,
            neg_x: x,
            pos_y: x,
            neg_y: x,
            pos_z: x,
            neg_z: x,
        }
    }

    #[inline]
    pub fn map<'a, R>(&'a self, mut f: impl FnMut(&'a T) -> R) -> OrderedAxes<R> {
        OrderedAxes {
            pos_x: f(&self.pos_x),
            neg_x: f(&self.neg_x),
            pos_y: f(&self.pos_y),
            neg_y: f(&self.neg_y),
            pos_z: f(&self.pos_z),
            neg_z: f(&self.neg_z),
        }
    }
}

#[derive(Copy, Clone, PartialEq, Serialize, Deserialize)]
pub enum StageId {
    Castle,
    BobombBattlefield,
    WhompsFortress,
    CastleInterior,
    CastleBasement,
    CastleCourtyard,
    CoolCoolMountain,
    JollyRogerBay,
    BowserInTheDarkWorld,
    PeachsSlide,
    TallTallMountain,
    TickTockClock,
}

#[derive(Copy, Clone, Debug, PartialEq, strum::EnumIter, Serialize, Deserialize)]
#[repr(u8)]
pub enum FigureModelId {
    Mario,
    Goomba,
    Toad,
    Koopa,
    Larry,
    Door,
    Star,
    Yoshi,
    Wario,
    Luigi,
    Coin,
    BobBridge,
    Sign,
    Tree,
}

pub struct Stage<'a> {
    pub points: &'a [ModelPoint],
    pub tris: &'a [StageTri],
    pub billboards: &'a [Billboard],
    pub textures: &'a [Texture],
    pub tri_axes: &'a [OrderedTri],
    pub grid_tris: &'a [u16],
    pub grid: &'a [[Range<u16>; 64]; 64],
    // indexes into `tris`
    pub segment_tris: &'a [OrderedAxes<Range<u16>>],
    // indexes into `tris`
    pub segment_set_segments: &'a [u16],
    // indexes into `segment_set_segments`
    pub segment_sets: &'a [Range<u16>],
    pub start_segment_set: u16,
    pub start_pos: Vec3<F32>,
    pub start_dir: Vec3<F32>,
    pub background: &'a Background,
    pub nodes: Vec<Node<BakedNodeMode>>,
    pub faces: Vec<Face<BakedNodeMode>>,
}

impl<'a> Stage<'a> {
    pub const GRID_SCALE: i32 = 3;

    #[inline]
    pub fn tris_indices_at(&self, pos: Vec2<F32>) -> impl ExactSizeIterator<Item = u16> + '_ {
        // TODO: Don't use a border. Instead, have this method accept an AABR
        let pos = pos.map(|e| (e.int().div_euclid(Self::GRID_SCALE as i32) + 32) as usize);
        // TODO: Debug safety?
        unsafe {
            let range = self.grid.get_unchecked(pos.y).get_unchecked(pos.x);
            self.grid_tris
                .get_unchecked(range.to_range())
                .iter()
                .copied()
        }
    }

    #[inline]
    pub fn tris_at(&self, pos: Vec2<F32>) -> impl ExactSizeIterator<Item = &StageTri> {
        self.tris_indices_at(pos)
            .map(|idx| &self.tris[idx as usize])
    }
}

pub trait NodeMode {
    type Segment: Serialize + DeserializeOwned;
    type SegmentSet: Serialize + DeserializeOwned;
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BakedNodeMode;

impl NodeMode for BakedNodeMode {
    type Segment = u16;
    type SegmentSet = u16;
}

// TODO: Rename to `Surface`
#[derive(Serialize, Deserialize)]
pub struct Face<M: NodeMode = BakedNodeMode> {
    pub on_touch: Option<Event<M>>,
}

#[derive(Serialize, Deserialize)]
#[serde(bound(serialize = "M: Serialize"))]
#[serde(bound(deserialize = "M: DeserializeOwned"))]
pub struct Node<M: NodeMode = BakedNodeMode> {
    pub kind: NodeKind<M>,
    #[serde(default)]
    pub pos: Vec3<F32>,
    #[serde(default)]
    pub ori: F32,
    // /// Whether the node's load state is *not* bound to the segment it appears in.
    // #[serde(default)]
    // pub always_loaded: bool,
    #[serde(default)]
    pub parent_segment: Option<M::Segment>,
}

#[derive(Serialize, Deserialize)]
pub enum NodeKind<M: NodeMode = BakedNodeMode> {
    Collectable {
        model_id: FigureModelId,
    },
    Goomba,
    Door {
        on_enter: Option<Event<M>>,
        #[serde(default)]
        flip: bool,
    },
    Tree,
}

#[derive(Copy, Clone, Serialize, Deserialize)]
pub enum TransitionKind {
    Door,
    Warp,
    Pipe,
    Painting,
    Star,
    Death,
    Intro,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum Event<M: NodeMode = BakedNodeMode> {
    ChangeSegmentSet(M::SegmentSet),
    ChangeStage(StageId),
    EnterStage(StageId, TransitionKind),
}

// Represents an event that occurs over multiple frames. For example:
//
// - The transition upon opening a door
// - The game's intro sequence
// - The animation shown when entering a cannon, activating a switch, etc.
//
// Multiple stories can be running in parallel.
#[derive(Clone, Serialize, Deserialize)]
pub struct Story {
    length: F32,
    cam: CamStory,
}

#[derive(Clone, Serialize, Deserialize)]
pub enum CamStory {
    // Continue with existing camera movement
    Default,
}

#[derive(Copy, Clone, Debug)]
#[repr(C)]
pub struct Range<T> {
    start: T,
    end: T,
}

impl<T> From<core::ops::Range<T>> for Range<T> {
    fn from(r: core::ops::Range<T>) -> Self {
        Self {
            start: r.start,
            end: r.end,
        }
    }
}

impl Range<u32> {
    #[inline]
    pub fn to_range(&self) -> core::ops::Range<usize> {
        self.start as usize..self.end as usize
    }
}

impl Range<u16> {
    #[inline]
    pub fn to_range(&self) -> core::ops::Range<usize> {
        self.start as usize..self.end as usize
    }
}

unsafe impl<T: bytemuck::Zeroable> bytemuck::Zeroable for Range<T> {}
unsafe impl<T: bytemuck::Pod> bytemuck::Pod for Range<T> {}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct OrderedTri {
    pub axis_offset: F16,
    pub tri_idx: u16,
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct AreaHeader {
    pub points: Range<u32>,
    pub tris: Range<u32>,
    pub billboards: Range<u32>,
    pub textures: Range<u32>,
    pub tri_axes: Range<u32>,
    pub grid_tris: Range<u32>,
    pub grid: [[Range<u16>; 64]; 64],
    pub segment_tris: Range<u32>,
    pub segment_set_segments: Range<u32>,
    pub segment_sets: Range<u32>,
    pub start_segment_set: u32,
    pub start_pos: Vec3<F32>,
    pub start_dir: Vec3<F32>,
    pub background: Background,
    pub nodes: Range<u32>,
    pub faces: Range<u32>,
}

impl AreaHeader {
    #[inline]
    pub fn from_bytes_to_stage(bytes: &[u8]) -> Stage<'_> {
        let hdr_len = core::mem::size_of::<AreaHeader>();
        let hdr = bytemuck::from_bytes::<Self>(&bytes[..hdr_len]);

        Stage {
            points: bytemuck::cast_slice(&bytes[hdr_len..][hdr.points.to_range()]),
            tris: bytemuck::cast_slice(&bytes[hdr_len..][hdr.tris.to_range()]),
            billboards: bytemuck::cast_slice(&bytes[hdr_len..][hdr.billboards.to_range()]),
            textures: bytemuck::cast_slice(&bytes[hdr_len..][hdr.textures.to_range()]),
            tri_axes: bytemuck::cast_slice(&bytes[hdr_len..][hdr.tri_axes.to_range()]),
            grid_tris: bytemuck::cast_slice(&bytes[hdr_len..][hdr.grid_tris.to_range()]),
            grid: &hdr.grid,
            segment_tris: bytemuck::cast_slice(&bytes[hdr_len..][hdr.segment_tris.to_range()]),
            segment_set_segments: bytemuck::cast_slice(
                &bytes[hdr_len..][hdr.segment_set_segments.to_range()],
            ),
            segment_sets: bytemuck::cast_slice(&bytes[hdr_len..][hdr.segment_sets.to_range()]),
            start_segment_set: hdr.start_segment_set as u16,
            start_pos: hdr.start_pos,
            start_dir: hdr.start_dir,
            background: &hdr.background,
            nodes: bincode::serde::decode_from_slice(
                &bytes[hdr_len..][hdr.nodes.to_range()],
                bincode::config::standard(),
            )
            .unwrap()
            .0,
            faces: bincode::serde::decode_from_slice(
                &bytes[hdr_len..][hdr.faces.to_range()],
                bincode::config::standard(),
            )
            .unwrap()
            .0,
        }
    }
}

pub mod figures {
    use super::*;

    macro_rules! figure {
        (
            $name:ident,
            points = $points:expr,
            tris = $tris:expr,
            billboards = $billboards:expr,
            texs = $texs:expr,
            anims = $anims:expr,
            keyframes = $keyframes:expr,
            $(,)?
        ) => {
            #[derive(Copy, Clone, Debug)]
            #[repr(C)]
            pub struct $name {
                pub points: [ModelPoint; $points * (1 + $keyframes)],
                pub anims: [(u32, u32); $anims],
                pub keyframes: [(u32, u32); $keyframes],
                pub tris: [FigureTri; $tris],
                pub billboards: [Billboard; $billboards],
                // TODO: Per-axis length so we can cull triangles not facing the axis
                pub axes: OrderedAxes<[AxisElem; $tris]>,
                pub textures: [Texture; $texs],
            }

            unsafe impl bytemuck::Zeroable for $name {}
            unsafe impl bytemuck::Pod for $name {}

            impl $name {
                pub const KEYFRAMES: usize = $keyframes;

                #[inline]
                pub fn as_figure_model(&self) -> FigureModel<'_> {
                    FigureModel {
                        points: &self.points[..],
                        keyframes: &self.keyframes[..],
                        anims: &self.anims[..],
                        tris: &self.tris[..],
                        billboards: &self.billboards[..],
                        axes: self.axes.map(|a| &a[..]),
                        textures: &self.textures[..],
                    }
                }
            }
        };
    }

    figure!(
        Mario,
        points = 73,
        tris = 135,
        billboards = 0,
        texs = 31,
        anims = 35,
        keyframes = 63,
    );
    figure!(
        Larry,
        points = 88,
        tris = 158,
        billboards = 0,
        texs = 10,
        anims = 33,
        keyframes = 60,
    );
    figure!(
        Yoshi,
        points = 95,
        tris = 154,
        billboards = 0,
        texs = 9,
        anims = 33,
        keyframes = 60,
    );
    figure!(
        Wario,
        points = 72,
        tris = 133,
        billboards = 0,
        texs = 32,
        anims = 26,
        keyframes = 45,
    );
    figure!(
        Luigi,
        points = 73,
        tris = 135,
        billboards = 0,
        texs = 31,
        anims = 33,
        keyframes = 60,
    );
    figure!(
        Goomba,
        points = 23,
        tris = 24,
        billboards = 0,
        texs = 5,
        anims = 0,
        keyframes = 0,
    );
    figure!(
        Toad,
        points = 49,
        tris = 66,
        billboards = 0,
        texs = 7,
        anims = 0,
        keyframes = 0,
    );
    figure!(
        Koopa,
        points = 62,
        tris = 80,
        billboards = 0,
        texs = 14,
        anims = 0,
        keyframes = 0,
    );
    figure!(
        Door,
        points = 11,
        tris = 12,
        billboards = 0,
        texs = 5,
        anims = 0,
        keyframes = 0,
    );
    figure!(
        Star,
        points = 12,
        tris = 20,
        billboards = 0,
        texs = 2,
        anims = 0,
        keyframes = 0,
    );
    figure!(
        Coin,
        points = 4,
        tris = 0,
        billboards = 1,
        texs = 1,
        anims = 0,
        keyframes = 0,
    );
    figure!(
        BobBridge,
        points = 8,
        tris = 12,
        billboards = 0,
        texs = 1,
        anims = 0,
        keyframes = 0,
    );
    figure!(
        Sign,
        points = 14,
        tris = 19,
        billboards = 0,
        texs = 2,
        anims = 0,
        keyframes = 0,
    );
    figure!(
        Tree,
        points = 4,
        tris = 0,
        billboards = 1,
        texs = 1,
        anims = 0,
        keyframes = 0,
    );
}

#[derive(Copy, Clone)]
pub struct FigureModel<'a> {
    pub points: &'a [ModelPoint],
    // Indexes into `points`
    pub keyframes: &'a [(u32, u32)],
    // Indexes into `keyframes`
    pub anims: &'a [(u32, u32)],
    pub tris: &'a [FigureTri],
    pub billboards: &'a [Billboard],
    pub axes: OrderedAxes<&'a [AxisElem]>,
    pub textures: &'a [Texture],
}

impl<'a> FigureModel<'a> {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            points: &[],
            keyframes: &[],
            anims: &[],
            tris: &[],
            billboards: &[],
            axes: OrderedAxes::all(&[]),
            textures: &[],
        }
    }

    #[inline]
    pub fn points_per_keyframe(&self) -> usize {
        self.keyframes
            .get(0)
            .map_or(self.points.len(), |kf| (kf.1 - kf.0) as usize)
    }
}

pub mod sounds {
    use super::*;

    macro_rules! sounds {
        ($name:ident, $samples:expr) => {
            #[derive(Copy, Clone, Debug)]
            #[repr(C)]
            pub struct $name {
                pub samples: [i8; $samples],
                pub freq: F32,
            }

            unsafe impl bytemuck::Zeroable for $name {}
            unsafe impl bytemuck::Pod for $name {}

            impl $name {
                #[inline]
                pub fn empty() -> Self {
                    Self {
                        samples: [0; $samples],
                        freq: F32::zero(),
                    }
                }

                #[inline]
                pub fn as_sound(&self) -> Sound<'_> {
                    Sound {
                        samples: &self.samples[..],
                        freq: self.freq,
                    }
                }
            }
        };
    }

    sounds!(BobBg, 544274);
    sounds!(CastleBg, 474309);
    sounds!(DddBg, 695496);
    sounds!(SnBg, 672526);
    sounds!(KrBg, 427809);
    sounds!(PssBg, 567880);
    sounds!(MarioYah, 1960);
    sounds!(MarioWah, 2392);
    sounds!(MarioYahoo, 7576);
    sounds!(MarioHooHoo, 4976);
    sounds!(MarioOoph, 4928);
    sounds!(MarioHurt, 5016);
    sounds!(LarryHuh, 4016);
    sounds!(LarryHooHoo, 4576);
    sounds!(LarryHahaa, 7898);
    sounds!(LarryYahahaha, 9429);
    sounds!(MarioStepGrass, 608);
    sounds!(JoshHuh, 2320);
    sounds!(JoshDum, 2088);
    sounds!(JoshHippo, 6272);
    sounds!(JoshHahn, 2552);
    sounds!(JoshBonk, 5824);
    sounds!(WaggyYah, 1800);
    sounds!(WaggyHey, 3048);
    sounds!(WaggyHahawl, 5176);
    sounds!(WaggyHwaah, 3544);
    sounds!(WarloHau, 2152);
    sounds!(WarloHuh, 3664);
    sounds!(WarloWahaa, 6992);
    sounds!(WarloWuaa, 6664);
    sounds!(CameraZoomIn, 4291);
    sounds!(CameraZoomOut, 4126);
    sounds!(CollectCoin, 4272);
    sounds!(CollectStar, 34294);
    sounds!(EnterStage, 20256);
    sounds!(KickedOut, 10016);
    sounds!(WarpPipe, 4968);
    sounds!(MenuPause, 5377);
    sounds!(MenuChange, 2287);
    sounds!(DoorOpen, 5788);
    sounds!(DoorClose, 5951);
    sounds!(GroundPound, 6220);
    sounds!(GoombaFlatten, 6163);
    sounds!(GoombaDeath, 7128);
    sounds!(Sliding, 7627);
    sounds!(BigSplash, 12632);
}

pub struct Sound<'a> {
    pub samples: &'a [i8],
    pub freq: F32,
}
