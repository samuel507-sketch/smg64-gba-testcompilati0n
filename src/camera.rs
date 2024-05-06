use super::*;

#[derive(Default)]
pub struct Camera {
    pub pos: Vec3<Fp>,
    pub ori: Vec3<Fp>, // Yaw, pitch, roll
}

impl Camera {
    pub fn new(pos: Vec3<Fp>) -> Self {
        Self {
            pos,
            ori: Vec3::zero(),
        }
    }

    pub fn to_output(&self) -> CameraOutput<'_> {
        let scale = Fp::from_f32(4.0);
        let z_scale = Fp::from_f32(4.0);

        // TODO: Remove f32 ops
        use core::f32::consts::TAU;
        use micromath::F32Ext;

        let right_angle = self.ori.x.to_f32() + TAU * 0.25;
        let fwd_angle = self.ori.x.to_f32();

        let to_screen = Transform {
            offs: -self.pos,
            dx: Vec3::new(
                Fp::from_f32(right_angle.sin()) * scale,
                Fp::zero(),
                Fp::from_f32(right_angle.cos()) * z_scale,
            ),
            dy: Vec3::new(
                Fp::from_f32(fwd_angle.sin()) * scale,
                Fp::zero(),
                Fp::from_f32(fwd_angle.cos()) * z_scale,
            ),
            dz: Vec3::new(Fp::zero(), Fp::from_f32(6.0), Fp::zero()),
        };

        CameraOutput {
            camera: self,
            to_screen,
            dir: Vec3::new(
                Fp::from_f32(-fwd_angle.sin()),
                Fp::from_f32(fwd_angle.cos()),
                Fp::zero(),
            ),
        }
    }
}

pub struct CameraOutput<'a> {
    pub camera: &'a Camera,
    pub to_screen: Transform,
    pub dir: Vec3<Fp>,
}
