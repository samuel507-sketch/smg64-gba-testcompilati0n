#![feature(generic_const_exprs)]
#![allow(incomplete_features)]
#![no_std]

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
}

#[derive(Copy, Clone, Debug, bytemuck::Zeroable, bytemuck::Pod)]
#[repr(C)]
// TODO: Make this an enum to allow for non-polygons like billboards?
pub struct AxisElem {
    pub tri_idx: u16,
}

#[derive(Copy, Clone, Debug)]
#[repr(C)]
pub struct Castle {
    pub tris: [ModelTri; 871],
    pub axis_pos_x: [AxisElem; 871],
    pub axis_neg_x: [AxisElem; 871],
    pub axis_pos_y: [AxisElem; 871],
    pub axis_neg_y: [AxisElem; 871],
    pub axis_pos_z: [AxisElem; 871],
    pub axis_neg_z: [AxisElem; 871],
}

unsafe impl bytemuck::Zeroable for Castle {}
unsafe impl bytemuck::Pod for Castle {}
