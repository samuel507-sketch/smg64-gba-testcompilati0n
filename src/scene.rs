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

    pub fn tick(&mut self, dt: Fp) {
        self.player.tick(dt, &self.stage.data);

        // Orient camera toward player
        self.camera.ori.x = Fp::from_f32(
            (self.camera.pos.x - self.player.pos.x)
                .to_f32()
                .atan2((self.player.pos.y - self.camera.pos.y).to_f32()),
        );
        let focus = self.player.pos.xy();
        let dist_sq = (self.camera.pos.xy() - focus).magnitude_squared();
        if dist_sq > Fp::from_f32(1.8.powi(2)) {
            self.camera.pos = (focus
                + (self.camera.pos.xy() - focus).normalized() * Fp::from_f32(1.8))
            .with_z(self.camera.pos.z);
        }
        if dist_sq < Fp::from_f32(1.0.powi(2)) {
            self.camera.pos = (focus
                + (self.camera.pos.xy() - focus).normalized() * Fp::from_f32(1.0))
            .with_z(self.camera.pos.z);
        }
        self.camera.pos.z = self.player.pos.z + Fp::from_f32(0.75) + dist_sq * Fp::from_f32(0.1);
    }
}
