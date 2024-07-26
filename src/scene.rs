use super::*;
use phys::Goto;

const MAX_ENTITIES: usize = 64;

pub struct Scene {
    pub camera: &'static mut Camera,
    pub player: &'static mut Player,
    pub stage: StageState,
    pub stage_id: StageId,
    pub entities: [EntityKind; MAX_ENTITIES],
    pub doors: ArrayVec<Door, 16>,
    pub stars: ArrayVec<Star, 8>,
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
            Fp::zero(),
            Fp::zero(),
        )));

        #[link_section = ".iwram"]
        static PLAYER: GlobalState<Option<Player>> = GlobalState::new(None);
        let player = PLAYER.get_mut_unchecked().insert(Player::new());

        let mut this = SCENE.get_mut_unchecked().insert(Self {
            camera,
            player,
            stage: stage::load(stage_id),
            stage_id,
            entities: [EntityKind::None; MAX_ENTITIES],
            doors: ArrayVec::new(),
            stars: ArrayVec::new(),
        });
        this.change(stage_id);
        this
    }

    #[inline(never)]
    #[instruction_set(arm::t32)]
    pub fn change(&mut self, stage_id: StageId) {
        self.stage_id = stage_id;

        *self.player = Player::new();
        *self.camera = Camera::new(Vec3::new(Fp::zero(), Fp::zero(), Fp::zero()));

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

        // Reset data structures
        self.doors.clear();
        self.stars.clear();

        let bg_music = match stage_id {
            StageId::Castle => {
                let goto = Goto {
                    stage: StageId::CastleInterior,
                    pos: Vec3::new(3.77, 7.35, 0.0).map(Fp::from_f32),
                    cam_rpos: Vec3::one(),
                };
                let pos = Vec3::new(0.58, -4.1, 3.06).map(Fp::from_f32);
                self.doors.push(Door {
                    pos,
                    regen_transform: true,
                    goto: Some(goto),
                    ..Default::default()
                });
                let pos = Vec3::new(-0.57, -4.1, 3.06).map(Fp::from_f32);
                self.doors.push(Door {
                    pos,
                    flip: true,
                    regen_transform: true,
                    goto: Some(goto),
                    ..Default::default()
                });

                None
            }
            StageId::CastleInterior => {
                let goto = Goto {
                    stage: StageId::Castle,
                    pos: Vec3::new(0.0, -3.41, 3.1).map(Fp::from_f32),
                    cam_rpos: Vec3::one(),
                };
                let pos = Vec3::new(4.44, 8.2, 0.0).map(Fp::from_f32);
                self.doors.push(Door {
                    pos,
                    flip: true,
                    regen_transform: true,
                    ori: Fp::from_f32(TAU * 0.5),
                    goto: Some(goto),
                    ..Default::default()
                });
                let pos = Vec3::new(3.32, 8.2, 0.0).map(Fp::from_f32);
                self.doors.push(Door {
                    pos,
                    regen_transform: true,
                    ori: Fp::from_f32(TAU * 0.5),
                    goto: Some(goto),
                    ..Default::default()
                });

                let goto = Goto {
                    stage: StageId::BobombBattlefield,
                    pos: Vec3::new(18.92, 21.13, 0.24).map(Fp::from_f32),
                    cam_rpos: Vec3::one(),
                };
                self.doors.push(Door {
                    pos: Vec3::new(11.68, -3.27, 0.78).map(Fp::from_f32),
                    flip: true,
                    regen_transform: true,
                    ori: Fp::from_f32(TAU * 0.25),
                    goto: Some(goto),
                    ..Default::default()
                });

                let goto = Goto {
                    stage: StageId::CoolCoolMountain,
                    pos: Vec3::new(6.74, -8.17, 9.77).map(Fp::from_f32),
                    cam_rpos: Vec3::one(),
                };
                self.doors.push(Door {
                    pos: Vec3::new(8.48, -3.9, 0.0).map(Fp::from_f32),
                    flip: true,
                    regen_transform: true,
                    ori: Fp::from_f32(TAU * 0.0),
                    goto: Some(goto),
                    ..Default::default()
                });

                let goto = Goto {
                    stage: StageId::JollyRogerBay,
                    pos: Vec3::new(23.35, 2.0, 4.35).map(Fp::from_f32),
                    cam_rpos: Vec3::one(),
                };
                self.doors.push(Door {
                    pos: Vec3::new(-3.9, -0.6, 0.78).map(Fp::from_f32),
                    flip: true,
                    regen_transform: true,
                    ori: Fp::from_f32(TAU * -0.25),
                    goto: Some(goto),
                    ..Default::default()
                });

                self.stars.push(Star {
                    pos: Vec3::new(Fp::from_f32(0.60), Fp::from_f32(0.0), Fp::from_f32(0.65)),
                    goto: Some(Goto {
                        stage: StageId::CastleInterior,
                        pos: Vec3::new(Fp::from_f32(11.0), Fp::from_f32(-2.84), Fp::from_f32(0.8)),
                        cam_rpos: Vec3::one(),
                    }),
                    ..Default::default()
                });

                Some(SoundId::CastleBg)
            }
            StageId::BobombBattlefield => {
                self.stars.push(Star {
                    pos: Vec3::new(
                        Fp::from_f32(-11.60),
                        Fp::from_f32(-18.0),
                        Fp::from_f32(17.0),
                    ),
                    goto: Some(Goto {
                        stage: StageId::CastleInterior,
                        pos: Vec3::new(Fp::from_f32(11.0), Fp::from_f32(-2.84), Fp::from_f32(0.8)),
                        cam_rpos: Vec3::one(),
                    }),
                    ..Default::default()
                });

                Some(SoundId::BobBg)
            }
            StageId::CoolCoolMountain => {
                Some(SoundId::SnBg)
            }
            StageId::JollyRogerBay => {
                Some(SoundId::DddBg)
            }
            StageId::BowserInTheDarkWorld => {
                Some(SoundId::KrBg)
            }
            _ => None,
        };

        unsafe { Audio::global().set_bg(bg_music) }
    }

    pub fn handle_input(&mut self, dt: Fp, keys: KeyInput, keys_change: KeyInput) {
        use vek::num_traits::Float;
        if keys_change.b() {
            self.camera.pos = (self.player.pos.xy()
                + Vec2::new(self.player.ori.x.sin(), self.player.ori.x.cos()) * Fp::from_f32(-1.0))
            .with_z(self.camera.pos.z);
        }

        self.player
            .handle_input(&self.camera, dt, keys, keys_change);
    }

    pub fn tick(&mut self, dt: Fp, config: &Config) {
        self.player.tick(dt, &self.stage.data, config);

        self.tick_camera(dt, config);

        for door in &mut self.doors {
            if door.pos.distance_squared(self.player.pos) < Fp::from_f32(0.75.powi(2))
                && self.player.on_ground
                && self.player.action.is_none()
            {
                door.open_timer = Some(Fp::zero());
                self.player.action = Some(phys::Action::Goto(
                    Fp::zero(),
                    phys::GotoKind::Door,
                    door.goto,
                ));
                let flip = if door.flip { -Fp::one() } else { Fp::one() };
                self.player.ori = Vec3::new(
                    (door.ori + Fp::from_f32(TAU * 0.5)) * flip,
                    Fp::zero(),
                    Fp::zero(),
                );
                self.player.pos = door.transform.transform(Vec3::new(
                    Fp::from_f32(-5.0),
                    Fp::from_f32(10.0),
                    Fp::zero(),
                ));
                break;
            }
        }

        for star in &mut self.stars {
            if star
                .pos
                .distance_squared(self.player.pos + Vec3::unit_z() * Fp::from_f32(0.75))
                < Fp::from_f32(0.6.powi(2))
                && !matches!(self.player.action, Some(phys::Action::Goto(_, _, _)))
            {
                self.player.action = Some(phys::Action::Goto(
                    Fp::zero(),
                    phys::GotoKind::Star,
                    star.goto,
                ));
                self.player.anim_time = Fp::zero();
                self.player.ori = Vec3::new(
                    -self.camera.ori.x + Fp::from_f32(TAU * 0.5),
                    Fp::zero(),
                    Fp::zero(),
                );
                self.player.vel *= Vec2::zero().with_z(Fp::one());
                break;
            }
        }

        for door in &mut self.doors {
            if let Some(open_timer) = &mut door.open_timer {
                *open_timer = *open_timer + dt;
                door.regen_transform = true;
            }

            if door.regen_transform {
                let flip = if door.flip { Fp::one() } else { -Fp::one() };
                let open_angle = if let Some(open_timer) = door.open_timer {
                    flip * vek::num_traits::Float::sqrt(open_timer * Fp::from_f32(3.5))
                        .min(Fp::from_f32(TAU) / 4)
                } else {
                    Fp::zero()
                };
                door.transform = Transform::identity()
                    .with_offset(door.pos)
                    .with_scale(Vec3::new(
                        if door.flip { -Fp::one() } else { Fp::one() },
                        Fp::one(),
                        Fp::one(),
                    ))
                    .with_rotation_z(door.ori + open_angle)
                    .with_scale(Vec3::broadcast(Fp::from_f32(0.065)));
                door.regen_transform = false;
            }
        }

        for star in &mut self.stars {
            star.ori += dt * Fp::from_i32(4);

            star.transform = Transform::identity()
                .with_offset(star.pos)
                .with_rotation_z(star.ori)
                .with_scale(Vec3::broadcast(Fp::from_f32(0.065)));
        }

        if let Some(phys::Action::Goto(tick, _, goto)) = self.player.action {
            if tick > Fp::from_f32(1.8) {
                if let Some(goto) = goto {
                    self.change(goto.stage);
                    self.player.pos = goto.pos;
                    self.player.old_pos = self.player.pos;
                    self.camera.pos = goto.pos + goto.cam_rpos;
                } else {
                    self.player.action = None;
                }
            }
        }

        if (self.player.health == 0 || self.player.pos.z < Fp::from_f32(-20.0))
            && !matches!(self.player.action, Some(phys::Action::Goto(_, _, _)))
        {
            self.player.action = Some(phys::Action::Goto(
                Fp::zero(),
                phys::GotoKind::Death,
                Some(Goto {
                    stage: StageId::CastleInterior,
                    pos: Vec3::new(3.77, 7.35, 0.0).map(Fp::from_f32),
                    cam_rpos: Vec3::one(),
                }),
            ));
        }
    }

    fn tick_camera(&mut self, dt: Fp, config: &Config) {
        let dt_pow = 1.0.powf(dt.to_f32());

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
        self.camera.ori.y = Lerp::lerp_unclamped(
            self.camera.ori.y,
            tgt_pitch,
            Fp::<8>::from_f32(dt_pow * pitch_lerp),
        )
        .clamp(
            tgt_pitch - Fp::from_f32(0.5),
            tgt_pitch + Fp::from_f32(0.25),
        );

        let dist_range = 0.8..1.25;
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
        self.camera.pos.z =
            { Lerp::lerp_unclamped(self.camera.pos.z, tgt_z, Fp::<8>::from_f32(dt_pow * z_lerp)) };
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

#[derive(Default)]
pub struct Door {
    pub pos: Vec3<Fp>,
    pub ori: Fp,
    pub regen_transform: bool,
    pub transform: Transform,
    pub flip: bool,
    pub goto: Option<Goto>,
    pub open_timer: Option<Fp>,
}

#[derive(Default)]
pub struct Star {
    pub pos: Vec3<Fp>,
    pub ori: Fp,
    pub transform: Transform,
    pub goto: Option<Goto>,
}
