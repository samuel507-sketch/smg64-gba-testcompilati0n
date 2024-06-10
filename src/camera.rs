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
            ori: Vec3::new(Fp::zero(), Fp::from_f32(-0.3), Fp::zero()),
        }
    }

    pub fn to_output(&self) -> CameraOutput<'_> {
        use vek::num_traits::Float;

        // Scaling factor that places everything nicely within clip space
        let scale = Fp::from_f32(4.0);

        // TODO: Remove f32 ops
        let mat = vek::row_major::Mat3::<Fp>::identity()
            // Handle camera orientation
            .rotated_z(Fp::from_f32(TAU * 0.5) - self.ori.x)
            .rotated_x(self.ori.y)
            .rotated_y(self.ori.z)
            // Account for z = up
            .rotated_x(Fp::from_f32(TAU * -0.25))
            // Translate to clip space
            .scaled_3d(scale)
            // Account for aspect ratio and framebuffer orientation
            .scaled_3d(Vec3::new(
                -Fp::one(),
                -Fp::from_f32(Fb::W as f32 / Fb::H as f32),
                Fp::one(),
            ));
        let mat_inv = mat.transposed();

        CameraOutput {
            camera: self,
            to_screen: Transform {
                mat,
                // We pre-multiply the offset so that matrix transforms can take full advantage of fused mul-adds
                offs: -self.pos * mat_inv,
            },
            dir: mat_inv * Vec3::unit_z(),
            frustum: [
                mat_inv * Vec3::new(-Fp::one(), Fp::zero(), Fp::one()), // Left
                mat_inv * Vec3::new(Fp::one(), Fp::zero(), Fp::one()),  // Right
                mat_inv * Vec3::new(Fp::zero(), -Fp::one(), Fp::one()), // Top
                mat_inv * Vec3::new(Fp::zero(), Fp::one(), Fp::one()),  // Bottom
            ],
        }
    }
}

pub struct CameraOutput<'a> {
    pub camera: &'a Camera,
    pub to_screen: Transform,
    pub dir: Vec3<Fp>,
    pub frustum: [Vec3<Fp>; 4],
}
