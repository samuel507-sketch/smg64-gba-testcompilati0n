use super::*;

pub struct Scene {
    pub camera: Camera,
    pub player: Player,
    pub stage: StageState,
}

unsafe impl Send for Scene {}
unsafe impl Sync for Scene {}

impl Scene {
    /// SAFETY: Must only be called once.
    pub unsafe fn global(stage_id: StageId) -> &'static mut Self {
        #[link_section = ".iwram"]
        static SCENE: GlobalState<Option<Scene>> = GlobalState::new(None);

        let mut this = SCENE.get_mut_unchecked().insert(Self {
            camera: Camera::new(Vec3::new(
                Fp::zero(),
                Fp::from_f32(-10.0),
                Fp::from_f32(4.0),
            )),
            player: Player::new(),
            stage: stage::load(stage_id),
        });
        this.change(stage_id);
        this
    }

    pub fn change(&mut self, stage_id: StageId) {
        self.player = Player::new();
        self.stage = stage::load(stage_id);
        self.player.pos = self.stage.data.start_pos;
        self.player.ori.x = Fp::from_f32(
            self.stage
                .data
                .start_dir
                .x
                .to_f32()
                .atan2(self.stage.data.start_dir.y.to_f32()),
        );
        self.camera.pos = self.player.pos - self.stage.data.start_dir;
    }

    #[link_section = ".fast_text"]
    #[inline(never)]
    pub fn tick(&mut self, dt: Fp) {
        self.player.tick(dt, &self.stage.data);

        let focus = self.player.pos.xy(); // + self.player.vel.xy() * Fp::from_f32(0.1);
        let focus_z = self.player.pos.z + Fp::from_f32(0.5);

        // Orient camera toward player
        self.camera.ori.x = Fp::from_f32(
            (self.camera.pos.x - focus.x)
                .to_f32()
                .atan2((focus.y - self.camera.pos.y).to_f32()),
        );
        let dist_sq = (self.camera.pos.xy() - focus).magnitude_squared();

        let tgt_pitch = Fp::from_f32(
            (focus_z - self.camera.pos.z)
                .to_f32()
                .atan2(dist_sq.to_f32().sqrt()),
        );
        self.camera.ori.y =
            Lerp::lerp_unclamped(self.camera.ori.y, tgt_pitch, Fp::<8>::from_f32(0.05)); //.clamp(tgt_pitch - Fp::from_f32(0.5), tgt_pitch + Fp::from_f32(0.1));

        let dist_range = 1.0..1.5;
        if dist_sq > Fp::from_f32(dist_range.end.powi(2)) {
            self.camera.pos = (focus
                + (self.camera.pos.xy() - focus).normalized() * Fp::from_f32(dist_range.end))
            .with_z(self.camera.pos.z);
        }
        if dist_sq < Fp::from_f32(dist_range.start.powi(2)) {
            self.camera.pos = (focus
                + (self.camera.pos.xy() - focus).normalized() * Fp::from_f32(dist_range.start))
            .with_z(self.camera.pos.z);
        }
        let tgt_z = self.player.pos.z + Fp::from_f32(0.75) + dist_sq * Fp::from_f32(0.05);
        let z_lerp = if self.player.on_ground || self.camera.pos.z > tgt_z {
            0.1
        } else {
            0.0
        };
        self.camera.pos.z = tgt_z; /*{
                                       Lerp::lerp_unclamped(
                                           self.camera.pos.z,
                                           tgt_z,
                                           Fp::<8>::from_f32(1.0.powf(dt.to_f32()) * z_lerp),
                                       )
                                   };*/
    }
}
