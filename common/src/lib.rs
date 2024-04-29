#![no_std]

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
