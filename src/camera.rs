use super::*;

#[derive(Copy, Clone)]
pub enum CameraMode {
    // (angle, offset, zoom)
    FirstPerson(Vec2<F32>, F32, bool),
    Close,
    Action,
    Far,
}

pub struct Camera {
    pub pos: Vec3<F32>,
    pub ori: Vec3<F32>, // Yaw, pitch, roll
    pub mode: CameraMode,
    pub z_scale: F32,
}

impl Camera {
    pub fn new(pos: Vec3<F32>) -> Self {
        Self {
            pos,
            ori: Vec3::new(F32::zero(), F32::from_f32(-0.3), F32::zero()),
            mode: CameraMode::Action,
            z_scale: F32::one(),
        }
    }

    pub fn to_output(&self) -> CameraOutput<'_> {
        // Scaling factor that places everything nicely within clip space
        let scale = F32::from_f32(4.0);

        let to_view = vek::row_major::Mat3::<F32>::identity()
            // Handle camera orientation
            .rotated_z(F32::from_f32(TAU * 0.5) - self.ori.x)
            .rotated_x(self.ori.y)
            .rotated_y(self.ori.z)
            // Account for z = up
            .rotated_x(F32::from_f32(TAU * -0.25))
            .scaled_3d(Vec3::new(F32::one(), F32::one(), self.z_scale));

        let view_to_screen = vek::row_major::Mat3::<F32>::identity()
            // Translate to clip space
            .scaled_3d(scale)
            // Account for aspect ratio and framebuffer orientation
            .scaled_3d(Vec3::new(
                -F32::one(),
                -F32::from_f32(/*Fb::W as f32*/ 120.0 / 80.0 /*Fb::H as f32*/),
                F32::one(),
            ));
        let to_screen = view_to_screen * to_view;

        let make_transform = |mat: vek::row_major::Mat3<_>| {
            let mat_inv = mat.transposed();
            Transform {
                mat,
                // We pre-multiply the offset so that matrix transforms can take full advantage of fused mul-adds
                offs: -self.pos * mat_inv,
            }
        };

        CameraOutput {
            camera: self,
            view_to_screen,
            to_view: make_transform(to_view),
            to_screen: make_transform(to_screen),
            dir: to_view.transposed() * Vec3::unit_z(),
        }
    }
}

pub struct CameraOutput<'a> {
    pub camera: &'a Camera,
    pub view_to_screen: vek::row_major::Mat3<F32>,
    pub to_view: Transform,
    pub to_screen: Transform,
    pub dir: Vec3<F32>,
}
