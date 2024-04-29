use super::*;

#[derive(Default)]
pub struct Camera {
    pub pos: Vec3,
    pub ori: Vec3, // Yaw, pitch, roll
}

impl Camera {
    pub fn new(pos: Vec3) -> Self {
        Self {
            pos,
            ori: Vec3::default(),
        }
    }

    pub fn to_transform(&self) -> Transform {
        let scale = Fp::from_f32(1.0);
        let z_scale = Fp::from_f32(1.0);

        // TODO: Remove f32 ops
        use core::f32::consts::TAU;
        use micromath::F32Ext;

        let x = self.ori.x.to_f32() + TAU * 0.25;
        let y = self.ori.x.to_f32();

        Transform {
            offs: -self.pos,
            dx: Vec3::new(
                Fp::from_f32(x.sin()) * scale,
                Fp::zero(),
                Fp::from_f32(x.cos()) * z_scale,
            ),
            dy: Vec3::new(
                Fp::from_f32(y.sin()) * scale,
                Fp::zero(),
                Fp::from_f32(y.cos()) * z_scale,
            ),
            dz: Vec3::new(Fp::zero(), scale, Fp::zero()),
            // dx: Vec3::new(scale, Fp::zero(), Fp::zero()),
            // dy: Vec3::new(Fp::zero(), Fp::zero(), scale),
            // dz: Vec3::new(Fp::zero(), scale, Fp::zero()),
        }
    }
}
