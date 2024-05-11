#![feature(generic_const_exprs, inline_const, const_fn_floating_point_arithmetic)]
#![allow(incomplete_features)]
#![no_std]

pub mod math;

use crate::math::Fp;
use vek::*;

pub type Idx = u16;

// IMPORTANT: Do not use `usize` here for data, it's not portable between the host architecture and the GBA

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct ModelPoint {
    pub pos: Vec3<i16>,
}

impl ModelPoint {
    #[inline]
    pub fn pos_fixed(&self) -> Vec3<Fp> {
        self.pos.map(|e| Fp::from_i32(e as i32) / Fp::from_i32(256))
    }
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct ModelVert {
    pub point: Idx,
    pub uv: Vec2<i16>,
}

pub const UV_BITS: u32 = 12;

impl ModelVert {
    #[inline]
    pub fn uv_fixed(&self) -> Vec2<Fp<UV_BITS>> {
        self.uv.map(|e| Fp::from_i32(e as i32).shr(8))
    }
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct ModelTri {
    pub a: ModelVert,
    pub b: ModelVert,
    pub c: ModelVert,
    pub color: u16,
    pub norm: Vec3<Fp>,
    pub min: Vec3<i16>,
    pub max: Vec3<i16>,
    pub tex_m0: u16,
    pub tex_m1: u16,
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
// TODO: Make this an enum to allow for non-polygons like billboards?
pub struct AxisElem {
    pub tri_idx: Idx,
    pub axis_test: i16,
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct Texture {
    pub texels: [u16; Texture::DIM * Texture::DIM],
}

impl Texture {
    pub const DIM_L2: usize = 5;
    pub const DIM: usize = 1 << Self::DIM_L2;
}

pub mod stages {
    use super::*;

    macro_rules! stage {
        ($name:ident, $points:expr, $tris:expr, $texs:expr) => {
            #[derive(Copy, Clone, Debug)]
            #[repr(C)]
            pub struct $name {
                pub points: [ModelPoint; $points],
                pub tris: [ModelTri; $tris],
                pub axis_pos_x: [AxisElem; $tris],
                pub axis_neg_x: [AxisElem; $tris],
                pub axis_pos_y: [AxisElem; $tris],
                pub axis_neg_y: [AxisElem; $tris],
                pub axis_pos_z: [AxisElem; $tris],
                pub axis_neg_z: [AxisElem; $tris],
                pub textures: [Texture; $texs],
            }

            unsafe impl bytemuck::Zeroable for $name {}
            unsafe impl bytemuck::Pod for $name {}

            impl $name {
                pub fn as_stage(&self) -> Stage<'_> {
                    Stage {
                        points: &self.points[..],
                        tris: &self.tris[..],
                        axis_pos_x: &self.axis_pos_x[..],
                        axis_neg_x: &self.axis_neg_x[..],
                        axis_pos_y: &self.axis_pos_y[..],
                        axis_neg_y: &self.axis_neg_y[..],
                        axis_pos_z: &self.axis_pos_z[..],
                        axis_neg_z: &self.axis_neg_z[..],
                        textures: &self.textures[..],
                    }
                }
            }
        };
    }

    stage!(Castle, 2613, 871, 368);
    stage!(BobombBattlefield, 2886, 962, 212);
}

pub struct Stage<'a> {
    pub points: &'a [ModelPoint],
    pub tris: &'a [ModelTri],
    pub axis_pos_x: &'a [AxisElem],
    pub axis_neg_x: &'a [AxisElem],
    pub axis_pos_y: &'a [AxisElem],
    pub axis_neg_y: &'a [AxisElem],
    pub axis_pos_z: &'a [AxisElem],
    pub axis_neg_z: &'a [AxisElem],
    pub textures: &'a [Texture],
}

pub mod figures {
    use super::*;

    macro_rules! figure {
        ($name:ident, $points:expr, $tris:expr, $texs:expr) => {
            #[derive(Copy, Clone, Debug)]
            #[repr(C)]
            pub struct $name {
                pub points: [ModelPoint; $points],
                pub tris: [ModelTri; $tris],
                pub textures: [Texture; $texs],
            }

            unsafe impl bytemuck::Zeroable for $name {}
            unsafe impl bytemuck::Pod for $name {}

            impl $name {
                pub fn as_figure(&self) -> Figure<'_> {
                    Figure {
                        points: &self.points[..],
                        tris: &self.tris[..],
                        textures: &self.textures[..],
                    }
                }
            }
        };
    }

    figure!(Mario, 2613, 871, 368);
}

pub struct Figure<'a> {
    pub points: &'a [ModelPoint],
    pub tris: &'a [ModelTri],
    pub textures: &'a [Texture],
}
