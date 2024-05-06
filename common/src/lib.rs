#![feature(generic_const_exprs, inline_const, const_fn_floating_point_arithmetic)]
#![allow(incomplete_features)]
#![no_std]

pub mod math;

use crate::math::Fp;
use vek::*;

// IMPORTANT: Do not use `usize` here for data, it's not portable between the host architecture and the GBA

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct ModelPos {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
pub struct ModelTri {
    pub a: ModelPos,
    pub b: ModelPos,
    pub c: ModelPos,
    pub color: u16,
    pub norm: Vec3<Fp>,
    pub min: Vec3<i16>,
    pub max: Vec3<i16>,
}

pub type Idx = u16;

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
// TODO: Make this an enum to allow for non-polygons like billboards?
pub struct AxisElem {
    pub tri_idx: Idx,
    pub axis_test: i16,
}

pub mod stages {
    use super::*;

    macro_rules! stage {
        ($name:ident, $tris:expr) => {
            #[derive(Copy, Clone, Debug)]
            #[repr(C)]
            pub struct $name {
                pub tris: [ModelTri; $tris],
                pub axis_pos_x: [AxisElem; $tris],
                pub axis_neg_x: [AxisElem; $tris],
                pub axis_pos_y: [AxisElem; $tris],
                pub axis_neg_y: [AxisElem; $tris],
                pub axis_pos_z: [AxisElem; $tris],
                pub axis_neg_z: [AxisElem; $tris],
            }

            unsafe impl bytemuck::Zeroable for $name {}
            unsafe impl bytemuck::Pod for $name {}

            impl $name {
                pub fn as_stage(&self) -> Stage<'_> {
                    Stage {
                        tris: &self.tris[..],
                        axis_pos_x: &self.axis_pos_x[..],
                        axis_neg_x: &self.axis_neg_x[..],
                        axis_pos_y: &self.axis_pos_y[..],
                        axis_neg_y: &self.axis_neg_y[..],
                        axis_pos_z: &self.axis_pos_z[..],
                        axis_neg_z: &self.axis_neg_z[..],
                    }
                }
            }
        };
    }

    stage!(Castle, 871);
    stage!(BobombBattlefield, 960);
}

pub struct Stage<'a> {
    pub tris: &'a [ModelTri],
    pub axis_pos_x: &'a [AxisElem],
    pub axis_neg_x: &'a [AxisElem],
    pub axis_pos_y: &'a [AxisElem],
    pub axis_neg_y: &'a [AxisElem],
    pub axis_pos_z: &'a [AxisElem],
    pub axis_neg_z: &'a [AxisElem],
}
