use super::*;

const MAX_ENTITIES: usize = 64;

pub struct Scene {
    pub camera: &'static mut Camera,
    pub player: &'static mut Player,
    pub stage: StageState,
    pub entities: [EntityKind; MAX_ENTITIES],
}

unsafe impl Send for Scene {}
unsafe impl Sync for Scene {}

impl Scene {
    /// SAFETY: Must only be called once.
    #[inline(never)]
    #[instruction_set(arm::t32)]
    pub unsafe fn global(stage_id: StageId) -> &'static mut Self {
        #[link_section = ".ewram"]
        static SCENE: GlobalState<Option<Scene>> = GlobalState::new(None);

        #[link_section = ".iwram"]
        static CAMERA: GlobalState<Option<Camera>> = GlobalState::new(None);
        let camera = CAMERA.get_mut_unchecked().insert(Camera::new(Vec3::new(
            Fp::zero(),
            Fp::from_f32(-10.0),
            Fp::from_f32(4.0),
        )));

        #[link_section = ".iwram"]
        static PLAYER: GlobalState<Option<Player>> = GlobalState::new(None);
        let player = PLAYER.get_mut_unchecked().insert(Player::new());

        let mut this = SCENE.get_mut_unchecked().insert(Self {
            camera,
            player,
            stage: stage::load(stage_id),
            entities: [EntityKind::None; MAX_ENTITIES],
        });
        this.change(stage_id);
        this
    }

    #[inline(never)]
    #[instruction_set(arm::t32)]
    pub fn change(&mut self, stage_id: StageId) {
        *self.player = Player::new();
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
    pub fn tick(&mut self, dt: Fp, config: &Config) {
        self.player.tick(dt, &self.stage.data, config);

        let focus = self.player.pos.xy(); // + self.player.vel.xy() * Fp::from_f32(0.1);
        let focus_z = self.player.pos.z + Fp::from_f32(0.4);

        self.camera.pos += self.player.vel.xy().with_z(Fp::zero()) * dt * Fp::from_f32(0.5);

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
        let pitch_lerp = if self.player.on_ground { 0.1 } else { 0.05 };
        self.camera.ori.y =
            Lerp::lerp_unclamped(self.camera.ori.y, tgt_pitch, Fp::<8>::from_f32(pitch_lerp))
                .clamp(
                    tgt_pitch - Fp::from_f32(0.5),
                    tgt_pitch + Fp::from_f32(0.25),
                );

        let dist_range = 0.8..1.3;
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
        let tgt_z = self.player.pos.z + Fp::from_f32(0.6) + dist_sq * Fp::from_f32(0.2);
        let z_lerp = if self.player.on_ground || tgt_z < self.camera.pos.z {
            0.25
        } else {
            0.025
        };
        self.camera.pos.z = {
            Lerp::lerp_unclamped(
                self.camera.pos.z,
                tgt_z,
                Fp::<8>::from_f32(1.0.powf(dt.to_f32()) * z_lerp),
            )
        };
        // self.camera.pos.z = tgt_z;
    }
}

#[derive(Copy, Clone)]
pub enum EntityKind {
    None,
    Coin(Coin),
}

#[derive(Copy, Clone)]
pub struct Coin {
    pos: Vec3<Fp>,
}
