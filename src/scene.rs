//! Code for managing the game scene, physics, gameplay, etc.

use super::*;

/// Represents the state of a transition between two locations or scenes.
///
/// For example: going through a door, jumping into a painting, collecting a star, etc.
pub struct Transition {
    kind: TransitionKind,
    length: F32,
    timer: F32,
    enter: bool,
    goto: Option<Goto>,
    event: Option<Event>,
}

impl Default for Transition {
    fn default() -> Self {
        Self {
            kind: TransitionKind::Door,
            length: F32::zero(),
            timer: F32::zero(),
            enter: true,
            goto: None,
            event: None,
        }
    }
}

/// The target of a scene-changing transition.
#[derive(Copy, Clone, PartialEq)]
pub struct Goto {
    pub stage: StageId,
    pub pos: Option<Vec3<F32>>,
    pub cam_rpos: Option<Vec3<F32>>,
}

/// Represents the state of the current game scene.
///
/// Pretty much all gameplay state sits somewhere within this struct.
pub struct Scene {
    /// The static data of the current stage.
    pub stage: Stage<'static>,
    pub stage_id: StageId,
    /// The currently active 'segment set'.
    ///
    /// Each stage is split up into segments that may have their rendering and entities enabled or
    /// disabled. For example, the castle interior is made up of many rooms. These segments are
    /// grouped into sets that may be switched between when, for example, the player travels through
    /// a door. A segment can be a member of as many segment sets as needed. For example, when
    /// moving through a door, it might be desirable to have the rooms on either side be active at
    /// the same time to avoid gaps in the visual geometry.
    pub segment_set: u16,

    // Singletons
    /// The current gameplay time
    pub time: F32,
    /// Whether the game is currently frozen (used for debugging only).
    pub freeze: bool,
    /// The camera state.
    pub camera: &'static mut Camera,
    /// The entity that the player is controlling.
    pub player_id: Option<Id<Entity>>,
    /// The state of whatever transition is in progress, if any.
    pub transition: Option<Transition>,
    /// The z level of the water plane, if any.
    pub water_level: Option<F32>,
    /// Whether the camera is currently under the water plane.
    pub camera_underwater: bool,
    /// The state of particles in the scene.
    pub particles: ParticleMgr,

    // ECS storages. Storages are linear buffers and store entity components.
    pub entities: &'static mut ecs::Entities<Entity>,
    pub pos_store: &'static mut ecs::Store<Pos>,
    pub ori_store: ecs::Store<Ori>,
    pub vel_store: ecs::Store<Vel>,
    pub player_store: &'static mut ecs::Store<Player>,
    pub door_store: ecs::Store<Door>,
    pub star_store: ecs::Store<Star>,
    pub figure_store: ecs::Store<Figure>,
    pub collectable_store: ecs::Store<Collectable>,
    pub collider_store: ecs::Store<Collider>,
    pub enemy_store: ecs::Store<Enemy>,
    pub parent_segment_store: ecs::Store<ParentSegment>,
    pub pole_store: ecs::Store<Pole>,
}

unsafe impl Send for Scene {}
unsafe impl Sync for Scene {}

impl Scene {
    /// Instantiate the global scene singleton with the given stage.
    ///
    /// SAFETY: Must only be called once.
    #[inline(never)]
    pub unsafe fn global(stage_id: StageId) -> &'static mut Self {
        #[link_section = ".ewram"]
        static SCENE: GlobalState<Option<Scene>> = GlobalState::new(None);
        let this = SCENE.get_mut_unchecked().insert(Self {
            stage: stage::load(stage_id),
            stage_id,
            segment_set: 0,
            time: F32::zero(),
            freeze: false,
            camera: {
                #[link_section = ".ewram"]
                static CAMERA: GlobalState<Option<Camera>> = GlobalState::new(None);
                CAMERA.get_mut_unchecked().insert(Camera::new(Vec3::zero()))
            },
            player_id: None,
            transition: None,
            water_level: None,
            camera_underwater: false,
            particles: Default::default(),
            entities: {
                #[link_section = ".iwram"]
                static ENTITIES: GlobalState<Option<ecs::Entities<Entity>>> =
                    GlobalState::new(None);
                ENTITIES.get_mut_unchecked().insert(Default::default())
            },
            pos_store: {
                #[link_section = ".ewram"]
                static POS_STORE: GlobalState<Option<ecs::Store<Pos>>> = GlobalState::new(None);
                POS_STORE.get_mut_unchecked().insert(Default::default())
            },
            ori_store: Default::default(),
            vel_store: Default::default(),
            player_store: {
                #[link_section = ".iwram"]
                static PLAYER_STORE: GlobalState<Option<ecs::Store<Player>>> =
                    GlobalState::new(None);
                PLAYER_STORE.get_mut_unchecked().insert(Default::default())
            },
            door_store: Default::default(),
            star_store: Default::default(),
            figure_store: Default::default(),
            collectable_store: Default::default(),
            collider_store: Default::default(),
            enemy_store: Default::default(),
            parent_segment_store: Default::default(),
            pole_store: Default::default(),
        });

        this.change(stage_id);
        this
    }

    /// Get the current player state.
    pub fn player(&self) -> Option<&Player> {
        self.entities.join(&*self.player_store).get(self.player_id)
    }

    /// Change the scene to another stage immediately.
    #[inline(never)]
    pub fn change(&mut self, stage_id: StageId) {
        self.stage_id = stage_id;

        // Save some aspects of player state
        let player_model_id = self
            .entities
            .join(&mut self.figure_store)
            .get(self.player_id)
            .map(|f| f.model_id);

        // Clear ECS state, deleting all entities and their components
        self.entities.clear(
            &mut self.pos_store,
            &mut self.ori_store,
            &mut self.vel_store,
            &mut self.player_store,
            &mut self.door_store,
            &mut self.star_store,
            &mut self.figure_store,
            &mut self.collectable_store,
            &mut self.collider_store,
            &mut self.enemy_store,
            &mut self.parent_segment_store,
            &mut self.pole_store,
        );

        // Reset singletons
        self.stage = stage::load(stage_id);
        self.transition = None;
        self.time = F32::zero();
        self.freeze = false;
        self.water_level = None;
        *self.camera = Camera::new(Vec3::zero());
        self.camera.pos = self.stage.start_pos - self.stage.start_dir;

        // Spawn player
        let player = Player::new();
        self.player_id = Some(
            self.entities
                .create()
                .with(&mut *self.player_store, player.clone())
                .with(
                    &mut self.ori_store,
                    Ori(Vec3::new(
                        self.stage.start_dir.x.atan2(self.stage.start_dir.y),
                        F32::zero(),
                        F32::zero(),
                    )),
                )
                .with(&mut self.vel_store, Vel(Vec3::zero()))
                .with(&mut *self.pos_store, Pos(self.stage.start_pos))
                .with(
                    &mut self.figure_store,
                    Figure::new(player_model_id.unwrap_or(FigureModelId::Mario)),
                )
                .finish(),
        );

        // Switch to the stage's initial segment set. See an explanation above about how segment
        // sets work.
        self.change_segment_set(self.stage.start_segment_set as u16);

        // Set up various stage-specific things. Ideally this wouldn't exist and stage behaviours
        // would be specified in the stage manifest (see `meta/stages.ron`) and stage models, but
        // sadly not everything has been moved over yet.
        let bg_music = match stage_id {
            StageId::Castle => {
                self.water_level = Some(F32::from_f32(-0.1));
                None
            }
            StageId::CastleInterior => Some(SoundId::CastleBg),
            StageId::CastleBasement => Some(SoundId::CastleBg),
            StageId::CastleCourtyard => None,
            StageId::BobombBattlefield => {
                self.entities
                    .create()
                    .with(
                        &mut self.star_store,
                        Star {
                            goto: Some(Goto {
                                stage: StageId::CastleInterior,
                                pos: Some(Vec3::new(11.0, -2.84, 0.8).map(F32::from_f32)),
                                cam_rpos: Some(Vec3::one()),
                            }),
                            ..Default::default()
                        },
                    )
                    .with(
                        &mut *self.pos_store,
                        Pos(Vec3::new(-11.60, -18.0, 17.0).map(F32::from_f32)),
                    )
                    .with(&mut self.ori_store, Ori(Vec3::zero()))
                    .with(&mut self.figure_store, Figure::new(FigureModelId::Star))
                    .finish();
                self.entities
                    .create()
                    .with(
                        &mut *self.pos_store,
                        Pos(Vec3::new(8.6, 4.0, 2.65).map(F32::from_f32)),
                    )
                    .with(
                        &mut self.ori_store,
                        Ori(Vec3::new(F32::from_f32(0.8), F32::zero(), F32::zero())),
                    )
                    .with(
                        &mut self.figure_store,
                        Figure {
                            use_stage_rendering: true,
                            ..Figure::new(FigureModelId::BobBridge)
                        },
                    )
                    .with(&mut self.collider_store, Collider::bridge())
                    .finish();

                Some(SoundId::BobBg)
            }
            StageId::TallTallMountain => {
                self.entities
                    .create()
                    .with(
                        &mut self.star_store,
                        Star {
                            goto: Some(Goto {
                                stage: StageId::CastleInterior,
                                pos: Some(Vec3::new(11.0, -2.84, 0.8).map(F32::from_f32)),
                                cam_rpos: Some(Vec3::one()),
                            }),
                            ..Default::default()
                        },
                    )
                    .with(
                        &mut *self.pos_store,
                        Pos(Vec3::new(-11.60, -18.0, 17.0).map(F32::from_f32)),
                    )
                    .with(&mut self.ori_store, Ori(Vec3::zero()))
                    .with(&mut self.figure_store, Figure::new(FigureModelId::Star))
                    .finish();

                Some(SoundId::BobBg)
            }
            StageId::TickTockClock => Some(SoundId::PssBg),
            StageId::WhompsFortress => Some(SoundId::BobBg),
            StageId::CoolCoolMountain => Some(SoundId::SnBg),
            StageId::JollyRogerBay => {
                self.water_level = Some(F32::from_f32(4.0));
                Some(SoundId::DddBg)
            }
            StageId::BowserInTheDarkWorld => Some(SoundId::KrBg),
            StageId::PeachsSlide => {
                self.entities
                    .create()
                    .with(
                        &mut self.star_store,
                        Star {
                            goto: Some(Goto {
                                stage: StageId::CastleInterior,
                                pos: Some(Vec3::new(11.0, -2.84, 0.8).map(F32::from_f32)),
                                cam_rpos: Some(Vec3::one()),
                            }),
                            ..Default::default()
                        },
                    )
                    .with(
                        &mut *self.pos_store,
                        Pos(Vec3::new(24.10, 28.9, -17.5).map(F32::from_f32)),
                    )
                    .with(&mut self.ori_store, Ori(Vec3::zero()))
                    .with(&mut self.figure_store, Figure::new(FigureModelId::Star))
                    .finish();

                Some(SoundId::PssBg)
            }
        };

        // Start playing the background music for the stage, replacing any existing background music
        unsafe { Audio::global().set_bg(bg_music) }
    }

    /// Switch the stage segment set.
    ///
    /// This will cause only the segments in the segment set to be rendered and active.
    #[inline(never)]
    pub fn change_segment_set(&mut self, segment_set: u16) {
        self.segment_set = segment_set;

        // Determine whether the given segment is considered active in the given segment set
        let is_active_in = |segment, segment_set| {
            self.stage.segment_sets[segment_set as usize]
                .to_range()
                .any(|i| self.stage.segment_set_segments[i] == segment)
        };

        // Delete any entities that are not active in the new segment set
        let mut to_delete = ArrayVec::<_, 32>::new();
        for (entity_id, parent_segment) in self
            .entities
            .join((&*self.entities, &self.parent_segment_store))
        {
            if !is_active_in(parent_segment.0, self.segment_set) {
                to_delete.push(entity_id);
            }
        }
        if !to_delete.is_empty() {
            for entity_id in to_delete {
                self.entities.delete(entity_id);
            }
            self.maintain_entities();
        }

        // Create any entities that are present in the new segment set. These are controlled by
        // 'nodes' placed in the stage model, which has been baked into the ROM and that we now read
        // out of the stage data.
        for node in &self.stage.nodes {
            let mut entity = if let Some(parent_segment) = node.parent_segment {
                if is_active_in(parent_segment, self.segment_set) {
                    self.entities.create().with(
                        &mut self.parent_segment_store,
                        ParentSegment(parent_segment),
                    )
                } else {
                    // The node isn't for the current segment set, skip!
                    continue;
                }
            } else {
                self.entities.create()
            };

            match &node.kind {
                NodeKind::Collectable { model_id } => {
                    entity = entity
                        .with(&mut *self.pos_store, Pos(node.pos))
                        .with(&mut self.figure_store, Figure::new(*model_id))
                        .with(&mut self.collectable_store, Collectable {})
                }
                NodeKind::Goomba => {
                    entity = entity
                        .with(&mut *self.pos_store, Pos(node.pos))
                        .with(&mut self.vel_store, Vel(Vec3::zero()))
                        .with(&mut self.ori_store, Ori(Vec3::zero()))
                        .with(
                            &mut self.figure_store,
                            Figure {
                                extra_scale: Vec3::broadcast(F32::from_f32(0.08)),
                                ..Figure::new(FigureModelId::Goomba)
                            },
                        )
                        .with(
                            &mut self.enemy_store,
                            Enemy {
                                old_pos: node.pos,
                                ..Enemy::default()
                            },
                        )
                }
                NodeKind::Door { on_enter, flip } => {
                    entity = entity
                        .with(
                            &mut *self.pos_store,
                            Pos(node.pos
                                // Centre the door properly
                                + node
                                    .ori
                                    .sin_cos()
                                    .rotated_z(F32::from_f32(TAU * -0.25))
                                    .with_z(F32::zero())
                                    * (F32::from_f32(0.275) * if *flip { -1 } else { 1 })),
                        )
                        .with(
                            &mut self.door_store,
                            Door {
                                goto: None,
                                event: on_enter.clone(),
                                flip: *flip,
                                ..Default::default()
                            },
                        )
                        .with(
                            &mut self.ori_store,
                            Ori(Vec3::new(node.ori, F32::zero(), F32::zero())),
                        )
                        // .with(&mut self.collider_store, Collider::solid())
                        .with(&mut self.figure_store, Figure::new(FigureModelId::Door))
                }
                NodeKind::Tree => {
                    entity = entity
                        .with(&mut *self.pos_store, Pos(node.pos))
                        .with(&mut self.figure_store, Figure::new(FigureModelId::Tree))
                        .with(
                            &mut self.pole_store,
                            Pole {
                                height: F32::from_f32(1.5),
                            },
                        );
                }
            }

            entity.finish();
        }

        // Compute shadows for static entities
        for (pos, figure) in self
            .entities
            .join((&*self.pos_store, &mut self.figure_store))
        {
            // Find the closest stage triangle that is directly below the entity
            if let Some(shadow_z) = self
                .stage
                .tris_at(pos.xy())
                .filter_map(|tri| {
                    let get_point = |p: ModelVert| self.stage.points[p.point as usize].pos_fixed();
                    let tri_pos = [get_point(tri.a), get_point(tri.b), get_point(tri.c)];
                    phys::tri_z_at(pos.xy(), tri_pos, tri.norm_fixed())
                })
                .filter(|z| *z <= pos.z)
                .max()
            {
                figure.shadow = Some(pos.xy().with_z(shadow_z));
            }
        }
    }

    /// Handle keypad input for the current tick.
    #[inline]
    pub fn handle_input(&mut self, dt: F32, mut keys: KeyMgr) {
        // Holding SELECT and A at the same time causes time to freeze
        if keys.pressed().select() && keys.pressed.a() && DEBUG_TOOLS {
            self.freeze ^= true;
            return;
        }

        // Whether to zoom into first-person
        let fp_zoom = !keys.held().select()
            && keys
                .time
                .select()
                .map_or(false, |t| t < F32::from_f32(0.25));

        // Whether to toggle camera mode
        let cam_mode = !keys.held().select()
            && keys
                .time
                .select()
                .map_or(false, |t| t > F32::from_f32(0.75));

        // Some logic to toggle the camera mode based on the existing camera mode and other things
        self.camera.mode = match self.camera.mode {
            // Pressing SELECT and B at the same time enables freecam mode
            _ if keys.pressed().select() && keys.pressed.b() && DEBUG_TOOLS => {
                CameraMode::Independent
            }

            CameraMode::Independent if keys.pressed().select() => CameraMode::Action,
            CameraMode::Independent => CameraMode::Independent,

            CameraMode::FirstPerson(..) if fp_zoom || keys.pressed().b() => {
                unsafe { Audio::global().play_sfx(SoundId::CameraZoomOut) };
                CameraMode::Action
            }
            CameraMode::Action | CameraMode::Close | CameraMode::Far if fp_zoom => {
                unsafe { Audio::global().play_sfx(SoundId::CameraZoomIn) };
                CameraMode::FirstPerson(Vec2::zero(), F32::zero(), false)
            }
            CameraMode::Action if cam_mode => CameraMode::Close,
            CameraMode::Close if cam_mode => CameraMode::Far,
            CameraMode::Far if cam_mode => CameraMode::Action,
            mode => mode,
        };

        // Freecam mode
        if let CameraMode::Independent = &self.camera.mode {
            if keys.held().l() && keys.held().r() {
                self.camera.ori.x +=
                    F32::from_int(keys.held().left() as i32 - keys.held().right() as i32)
                        * dt
                        * F32::from_f32(2.0);
                self.camera.ori.y +=
                    F32::from_int(keys.held().down() as i32 - keys.held().up() as i32)
                        * dt
                        * F32::from_f32(2.0);
            } else {
                if !keys.pressed().l() && !keys.pressed().r() {
                    self.camera.ori.x +=
                        F32::from_int(keys.held().l() as i32 - keys.held().r() as i32)
                            * dt
                            * F32::from_f32(2.0);
                }
                self.camera.pos += ((-self.camera.ori.x)
                    .sin_cos()
                    .map(|e| e * (keys.held().up() as i32 - keys.held().down() as i32))
                    + (-self.camera.ori.x + F32::from_f32(TAU * 0.25))
                        .sin_cos()
                        .map(|e| e * (keys.held().right() as i32 - keys.held().left() as i32)))
                .with_z(F32::zero())
                    * dt
                    * F32::from_f32(2.5);
                self.camera.pos.z += F32::from_int(keys.held().a() as i32 - keys.held().b() as i32)
                    * dt
                    * F32::from_f32(2.5);
            }
            return;
        } else if let CameraMode::FirstPerson(angle, offset, zoom) = &mut self.camera.mode {
            *angle += Vec2::new(
                F32::from_int(keys.held().right() as i32 - keys.held().left() as i32)
                    * F32::from_f32(2.5),
                F32::from_int(keys.held().up() as i32 - keys.held().down() as i32)
                    * F32::from_f32(2.5),
            ) * dt;
            *angle = angle.clamped(-Vec2::one(), Vec2::one());
            *offset = (*offset - *offset * dt.shl(2)
                + F32::from_f32(0.1) * (keys.held().r() as i32 - keys.held().l() as i32))
                .clamped(-F32::from_f32(0.25), F32::from_f32(0.25));
            *zoom = keys.held().a();
            return;
        } else {
            // Spin camera
            if keys.held().b() {
                self.camera.pos += self.camera.ori.x.sin_cos().yx().with_z(F32::zero())
                    * F32::from_f32(2.5)
                    * dt
                    * F32::from_int(keys.take(Key::L) as i32 - keys.take(Key::R) as i32);
            }

            // Reorient camera
            if !keys.held().b()
                && keys.time.b().map_or(false, |t| t < F32::from_f32(0.25))
                && let Some((player_pos, player)) = self
                    .entities
                    .join((&*self.pos_store, &*self.player_store))
                    .get(self.player_id)
            {
                self.camera.pos = (player_pos.xy() + player.ori_dir * F32::from_f32(-1.0))
                    .with_z(self.camera.pos.z);
            }
        }

        // Only pass inputs to the player controller if the game isn't frozen
        if !self.freeze {
            player::handle_input(self, dt, &keys);
        }
    }

    /// Tick the scene, progressing time.
    ///
    /// The `dt` parameter is 'delta time', or the time (in seconds) that has passed since the last
    /// tick occurred. Having this value be variable means that gameplay continues to occur at the
    /// same rate even if the game is lagging.
    #[inline(never)]
    pub fn tick(&mut self, dt: F32) {
        // If the game is frozen, don't tick anything
        if self.freeze {
            return;
        }

        self.time += dt;

        self.particles.tick(dt);

        // Switch the camera's underwater mode if required
        let camera_underwater = self.water_level.map_or(false, |wl| self.camera.pos.z < wl);
        if self.camera_underwater != camera_underwater {
            self.camera_underwater = camera_underwater;
            // The palette used to render the game also changes when underwater to give everything a
            // blue tint.
            draw::set_palette(if camera_underwater {
                &color_constants().water_palette
            } else {
                &color_constants().palette
            });
        }

        player::tick(self, dt);
        enemy::tick(self, dt);
        player::animate(self, dt);

        let mut to_delete = ArrayVec::<_, 8>::new();

        // Handle interaction between the player and various game entities
        if let Some((player, player_pos, player_ori, player_vel)) = self
            .entities
            .join((
                &mut *self.player_store,
                self.pos_store.has(),
                self.ori_store.has(),
                &mut self.vel_store,
            ))
            .get(self.player_id)
        {
            // Handle interaction with doors
            if let Some((_, (door, door_pos, door_ori, door_figure))) = self
                .entities
                .join((
                    &mut self.door_store,
                    self.pos_store.has(),
                    self.ori_store.has(),
                    &self.figure_store,
                ))
                .into_iter()
                .map(|door| {
                    (
                        door.1
                            .get(&self.pos_store)
                            .distance_squared(**player_pos.get(&self.pos_store)),
                        door,
                    )
                })
                // Only look for doors that we're close to
                .filter(|(door_dist, _)| *door_dist < F32::from_f32(0.8.powi(2)))
                // Find the closest door
                .min_by_key(|(door_dist, (_, door_pos, _, _))| *door_dist)
            {
                if
                // the player is moving into the door, start a transition
                (player_pos.get(&self.pos_store).xy() - door_pos.get(&self.pos_store).xy())
                    .dot(door_ori.get(&self.ori_store).x.sin_cos())
                    < F32::from_f32(0.3)
                    && player.on_ground.is_some()
                    && player.action.is_none()
                    && player.forced.is_none()
                {
                    door.open_timer = Some(F32::zero());
                    unsafe { Audio::global().play_sfx(SoundId::DoorOpen) };
                    let flip = if door.flip { -F32::one() } else { F32::one() };
                    player.forced = Some((
                        F32::zero(),
                        player::GotoKind::Door(
                            (door_ori.get(&self.ori_store).x + F32::from_f32(TAU * 0.5)) * flip,
                        ),
                    ));
                    self.transition = Some(Transition {
                        kind: TransitionKind::Door,
                        length: F32::from_f32(2.0),
                        goto: door.goto,
                        event: door.event.clone(),
                        ..Default::default()
                    });
                    let enter_pos = door_figure.transform.transform(Vec3::new(
                        F32::from_f32(-6.0),
                        F32::from_f32(10.0),
                        F32::zero(),
                    ));
                    **player_pos.get_mut(&mut self.pos_store) = enter_pos;
                    player.old_pos = enter_pos;
                    **player_vel = Vec3::zero();
                    return;
                }
            }

            // Handle interaction with stars
            for (star, star_pos) in self.entities.join((&self.star_store, &*self.pos_store)) {
                if star_pos.distance_squared(
                    **player_pos.get(&self.pos_store) + Vec3::unit_z() * F32::from_f32(0.2),
                ) < F32::from_f32(0.35.powi(2))
                    && player.forced.is_none()
                {
                    unsafe {
                        let mut audio = Audio::global();
                        audio.set_bg(None);
                        audio.play_sfx(SoundId::CollectStar);
                    };
                    player.forced = Some((F32::zero(), player::GotoKind::Star));
                    self.transition = Some(Transition {
                        kind: TransitionKind::Star,
                        length: F32::from_f32(3.3),
                        goto: star.goto,
                        ..Default::default()
                    });
                    player.anim_time = F32::zero();
                    **player_ori.get_mut(&mut self.ori_store) = Vec3::new(
                        -self.camera.ori.x + F32::from_f32(TAU * 0.5),
                        F32::zero(),
                        F32::zero(),
                    );
                    **player_vel *= Vec2::zero().with_z(F32_12::one());
                    break;
                }
            }

            // Handle interaction with poles (which includes trees)
            for (pole_entity, pole, pole_pos) in
                self.entities
                    .join((&*self.entities, &self.pole_store, &*self.pos_store))
            {
                let player_pos = player_pos.get(&self.pos_store);
                if pole_pos
                    .xy()
                    .map2(player_pos.xy(), |pole, player| {
                        (pole - player).abs() < player::PLAYER_MID
                    })
                    .reduce_and()
                    && player_pos.z + player::PLAYER_MID > pole_pos.z
                    && player_pos.z < pole_pos.z + pole.height
                    && player_vel
                        .xy()
                        .map(F32_12::conv)
                        .dot(pole_pos.xy() - player_pos.xy())
                        > F32::zero()
                    && player.forced.is_none()
                {
                    player.action = Some(player::Action::PoleGrab(pole_entity, false));
                    break;
                }
            }

            // Allow player to collect collectables
            for (entity_id, _, collectable_pos) in self.entities.join((
                &*self.entities,
                self.collectable_store.has(),
                &*self.pos_store,
            )) {
                if collectable_pos.distance_squared(
                    **player_pos.get(&self.pos_store) + Vec3::unit_z() * F32::from_f32(0.2),
                ) < F32::from_f32(0.35.powi(2))
                {
                    unsafe { Audio::global().play_sfx(SoundId::CollectCoin) };
                    to_delete.push(entity_id);
                }
            }

            // Tilt bridges when the player stands on them
            for (collider, collider_pos, ori, collider_figure) in self.entities.join((
                &self.collider_store,
                self.pos_store.has(),
                &mut self.ori_store,
                (&mut self.figure_store).maybe(),
            )) {
                if collider.tilts {
                    ori.z = if collider.supports_player {
                        collider_figure.map(|f| f.needs_transform = true);
                        let player_pos = player_pos.get(&self.pos_store);
                        let collider_pos = collider_pos.get(&self.pos_store);
                        (ori.z
                            + ((player_pos.xy() - collider_pos.xy()) * F32::from_f32(0.15))
                                .dot(ori.x.sin_cos() * Vec2::new(F32::one(), -F32::one()))
                                * dt)
                            .clamp(F32::from_f32(-0.8), F32::from_f32(0.8))
                    } else {
                        (ori.z * 256 - ori.z * 256 * dt * F32::from_f32(0.1)) / 256
                    };
                }
            }

            // Handle player death animation/transition
            if player.health == 0 || player_pos.get(&self.pos_store).z < F32::from_f32(-20.0) {
                if player.health == 0 {
                    player.forced = Some((F32::zero(), player::GotoKind::Death));
                }
                self.transition.get_or_insert_with(|| Transition {
                    kind: TransitionKind::Death,
                    length: F32::from_f32(1.5),
                    goto: Some(Goto {
                        stage: StageId::CastleInterior,
                        pos: Some(Vec3::new(3.77, 7.35, 0.0).map(F32::from_f32)),
                        cam_rpos: Some(Vec3::one()),
                    }),
                    ..Default::default()
                });
            }
        }

        // Manage door animations
        for (door, door_figure) in self
            .entities
            .join((&mut self.door_store, &mut self.figure_store))
        {
            if let Some(open_timer) = &mut door.open_timer {
                *open_timer = *open_timer + dt;
                door_figure.needs_transform = true;
            }

            if door_figure.needs_transform {
                let flip = if door.flip { -F32::one() } else { F32::one() };
                let open_angle = if let Some(open_timer) = door.open_timer {
                    (F32::from_f32(0.75) - (open_timer - F32::from_f32(0.75)).abs())
                        .mul(F32::from_f32(2.5))
                        .clamp(F32::zero(), F32::one())
                        .sqrt()
                        .mul(F32::from_f32(TAU) / 4)
                } else {
                    F32::zero()
                };
                door_figure.extra_scale =
                    Vec3::new(flip, F32::one(), F32::one()) * F32::from_f32(0.065);
                door_figure.flip_tris = door.flip;
                door_figure.extra_ori.x = open_angle;
            }
        }

        // Handle star spinning
        for (_, star_ori, star_figure) in self.entities.join((
            self.star_store.has(),
            &mut self.ori_store,
            &mut self.figure_store,
        )) {
            star_ori.x += dt * F32::from_int(4);
            star_figure.extra_scale = Vec3::broadcast(F32::from_f32(0.065));
        }

        // Update figure transforms if their position/orientation/scale/etc. change
        for (pos, ori, figure) in self.entities.join((
            &*self.pos_store,
            self.ori_store.maybe(),
            &mut self.figure_store,
        )) {
            if figure.needs_transform {
                figure.transform = Transform::identity().with_rotation(
                    (ori.map_or(Vec3::zero(), |ori| ori.0) + figure.extra_ori)
                        * Vec3::new(-F32::one(), F32::one(), F32::one()),
                );
                let ori_offset =
                    figure
                        .ori_offset_z
                        .zip(ori)
                        .map_or(Vec3::zero(), |(ori_offset_z, ori)| {
                            let up = figure.transform.transform(Vec3::unit_z());
                            (Vec3::unit_z() - up) * ori_offset_z
                        });
                figure.transform = figure
                    .transform
                    .with_scale(figure.extra_scale)
                    .with_offset(**pos + ori_offset);
                figure.needs_transform = false;
            }
        }

        self.tick_camera(dt);

        // Perform stage transitions
        if let Some(transition) = self.transition.take_if(|t| {
            if t.timer >= t.length {
                true
            } else {
                t.timer += dt;
                false
            }
        }) {
            if let Some(goto) = transition.goto {
                self.change(goto.stage);
                if let Some((player, player_pos)) = self
                    .entities
                    .join((&mut *self.player_store, &mut *self.pos_store))
                    .get(self.player_id)
                {
                    if let Some(goto_pos) = goto.pos {
                        **player_pos = goto_pos;
                        player.old_pos = **player_pos;
                    }
                    if let Some(goto_cam_rpos) = goto.cam_rpos {
                        self.camera.pos = **player_pos + goto_cam_rpos;
                    }
                }
            }

            // Cancel forced movement of the player
            if let Some((player, player_pos, player_vel)) = self
                .entities
                .join((
                    &mut *self.player_store,
                    &mut *self.pos_store,
                    &mut self.vel_store,
                ))
                .get(self.player_id)
            {
                player.forced = None;
                **player_vel = Vec3::zero();

                if transition.goto.is_none() && transition.enter {
                    self.camera.pos = **player_pos
                        + (player_pos.xy() - self.camera.pos.xy())
                            .try_normalized()
                            .unwrap_or_default()
                            .with_z(F32::zero());
                }
            }

            // Transitions can also be tried to various events instead of just strange transitions
            if let Some(e) = transition.event {
                self.perform_event(&e);
            }

            if transition.enter {
                // After the transition, we reverse the transition
                self.transition = Some(Transition {
                    kind: transition.kind,
                    length: F32::from_f32(1.5),
                    enter: false,
                    ..Default::default()
                });

                if matches!(transition.kind, TransitionKind::Door) {
                    unsafe { Audio::global().play_sfx(SoundId::DoorClose) };
                } else if matches!(transition.kind, TransitionKind::Death) {
                    unsafe { Audio::global().play_sfx(SoundId::KickedOut) };
                }
            }
        }

        // Delete any entities that need deleting (usually, collectables)
        for entity_id in to_delete {
            self.entities.delete(entity_id);
        }

        self.maintain_entities();
    }

    #[inline(never)]
    pub fn perform_event(&mut self, e: &Event) {
        match e {
            Event::ChangeSegmentSet(ss) => self.change_segment_set(*ss),
            Event::ChangeStage(s) => {
                self.change(*s);
            }
            Event::EnterStage(stage, kind) => {
                if let Some(player) = self
                    .entities
                    .join(&mut *self.player_store)
                    .get(self.player_id)
                {
                    player.action = Some(player::Action::Inactive);
                }
                self.transition.get_or_insert_with(|| {
                    unsafe {
                        let mut audio = Audio::global();
                        audio.set_bg(None);
                        audio.play_sfx(match kind {
                            TransitionKind::Warp => SoundId::WarpPipe,
                            _ => SoundId::EnterStage,
                        });
                    };
                    Transition {
                        kind: *kind,
                        length: F32::from_f32(0.75),
                        goto: Some(Goto {
                            stage: *stage,
                            pos: None,
                            cam_rpos: None,
                        }),
                        ..Default::default()
                    }
                });
            }
        }
    }

    /// Manage the scene's entity data (clearing deleted components, etc.).
    #[inline(never)]
    fn maintain_entities(&mut self) {
        self.entities.maintain(
            &mut self.pos_store,
            &mut self.ori_store,
            &mut self.vel_store,
            &mut self.player_store,
            &mut self.door_store,
            &mut self.star_store,
            &mut self.figure_store,
            &mut self.collectable_store,
            &mut self.collider_store,
            &mut self.enemy_store,
            &mut self.parent_segment_store,
            &mut self.pole_store,
        );
    }

    #[inline]
    fn tick_camera(&mut self, dt: F32) {
        /// A factor used to balance interpolation in a manner that's *mostly* framerate-independent
        let dt_pow = F32::from_f32(1.0.powf(dt.to_f32()));

        if let Some((player, pos, ori, figure)) = self
            .entities
            .join((
                &*self.player_store,
                &*self.pos_store,
                &self.ori_store,
                &self.figure_store,
            ))
            .get(self.player_id)
        {
            // Find the eye height of each character to focus the camera on
            let eye_height = match &figure.model_id {
                FigureModelId::Mario => F32::from_f32(0.65),
                FigureModelId::Luigi => F32::from_f32(0.7),
                FigureModelId::Wario => F32::from_f32(0.6),
                FigureModelId::Yoshi => F32::from_f32(0.65),
                FigureModelId::Larry => F32::from_f32(0.4),
                _ => unimplemented!(),
            };

            // Certain player actions (like monkey bars) require the camera to be in a different
            // position relative to the player
            let (rel_z, offset, dist_range, focus_scaled) = match &player.action {
                Some(player::Action::Monkeybars) => (
                    F32::from_f32(-0.08),
                    F32::from_f32(1.0),
                    F32::from_f32(0.9)..F32::from_f32(1.5),
                    F32::from_f32(0.6),
                ),
                _ => match self.camera.mode {
                    CameraMode::FirstPerson(..) => (
                        F32::from_f32(0.0),
                        F32::from_f32(0.4),
                        F32::from_f32(0.5)..F32::from_f32(0.5),
                        F32::from_f32(1.0),
                    ),
                    CameraMode::Close => (
                        F32::from_f32(0.1),
                        F32::from_f32(0.5),
                        F32::from_f32(0.65)..F32::from_f32(1.0),
                        F32::from_f32(0.8),
                    ),
                    CameraMode::Action => (
                        F32::from_f32(0.25),
                        F32::from_f32(1.0),
                        F32::from_f32(0.9)..F32::from_f32(1.5),
                        F32::from_f32(0.7),
                    ),
                    CameraMode::Far => (
                        F32::from_f32(0.35),
                        F32::from_f32(1.5),
                        F32::from_f32(1.75)..F32::from_f32(2.0),
                        F32::from_f32(0.6),
                    ),
                    CameraMode::Independent => (
                        F32::zero(),
                        F32::zero(),
                        F32::zero()..F32::zero(),
                        F32::zero(),
                    ),
                },
            };

            // Upscale camera zoom
            let tgt_zoom = match &self.camera.mode {
                CameraMode::FirstPerson(_, _, true) => F32::from_f32(2.5),
                CameraMode::FirstPerson(_, _, false) => F32::from_f32(1.5),
                _ => F32::one(),
            };
            self.camera.zoom = Lerp::lerp(self.camera.zoom, tgt_zoom, dt_pow * F32::from_f32(0.25));

            let focus = pos.xy();
            let dist_sq = (self.camera.pos.xy() - focus)
                .magnitude_squared()
                .max(F32::zero());
            let focus_z = pos.z
                + eye_height * focus_scaled
                + (dist_sq - F32::from_f32(1.5)) * F32::from_f32(0.08);

            if let CameraMode::FirstPerson(angle, offset, zoom) = &self.camera.mode {
                let right = (ori.x + angle.x + F32::from_f32(TAU * 0.25)).sin_cos();
                let tgt_pos = **pos
                    + ((ori.x + angle.x).sin_cos() * -(eye_height + F32::from_f32(0.25))
                        + right * *offset)
                        .with_z(eye_height * (F32::one() + angle.y));
                self.camera.pos =
                    Lerp::lerp(self.camera.pos, tgt_pos, dt_pow * F32::from_f32(0.25));
                let tgt_ori = Vec2::new(
                    -ori.x - angle.x,
                    (focus_z - self.camera.pos.z).atan2(dist_sq.sqrt()),
                );
                self.camera.ori.x = spherical_lerp_toward(
                    self.camera.ori.x,
                    tgt_ori.x,
                    dt_pow * F32::from_f32(0.25),
                );
                self.camera.ori.y =
                    Lerp::lerp(self.camera.ori.y, tgt_ori.y, dt_pow * F32::from_f32(0.25));
            } else if let CameraMode::Independent = &self.camera.mode {
                // Nothing
            } else {
                // Orient camera toward player
                self.camera.ori.x =
                    (self.camera.pos.x - focus.x).atan2(focus.y - self.camera.pos.y);
                let tgt_pitch = (focus_z - self.camera.pos.z).atan2(dist_sq.sqrt());
                let pitch_lerp = if player.on_ground.is_some() {
                    0.1
                } else {
                    0.05
                };
                self.camera.ori.y = Lerp::lerp_unclamped(
                    self.camera.ori.y,
                    tgt_pitch,
                    dt_pow * F32::from_f32(pitch_lerp),
                )
                .clamp(
                    tgt_pitch - F32::from_f32(0.5),
                    tgt_pitch + F32::from_f32(0.25),
                );

                // If the player isn't undergoing forced movement (like walking through a door),
                // move with the player
                if player.forced.is_none() {
                    if dist_sq > dist_range.end.powi(2) {
                        self.camera.pos = (focus
                            + (self.camera.pos.xy() - focus).normalized_fast() * dist_range.end)
                            .with_z(self.camera.pos.z);
                    }
                    if dist_sq < dist_range.start.powi(2) {
                        self.camera.pos = (focus
                            + (self.camera.pos.xy() - focus).normalized_fast() * dist_range.start)
                            .with_z(self.camera.pos.z);
                    }
                    let tgt_z = focus_z + ((dist_sq - F32::from_f32(2.0)).abs() + offset) * rel_z; // + self.time.sin() * F32::from_f32(2.0);
                    let z_lerp = if player.on_ground.is_some() || tgt_z < self.camera.pos.z {
                        F32::from_f32(0.25)
                    } else {
                        match self.camera.mode {
                            CameraMode::FirstPerson(..) | CameraMode::Independent => unreachable!(),
                            CameraMode::Close => F32::from_f32(0.1),
                            CameraMode::Action => F32::from_f32(0.025),
                            CameraMode::Far => F32::from_f32(0.025),
                        }
                    };
                    self.camera.pos.z =
                        Lerp::lerp_unclamped(self.camera.pos.z, tgt_z, dt_pow * z_lerp);
                }
            }
        }
    }

    /// Render the scene to the framebuffer.
    #[inline(never)]
    pub fn render<E: Env>(&mut self, fb: Fb<E>, config: &Config, metrics: &Metrics) {
        stage::render(self, fb, config, metrics);

        // Draw transition effects (screen wipe, etc.)
        if let Some(trans) = &self.transition {
            match trans.kind {
                TransitionKind::Intro => {
                    let len = F32::from_f32(2.0);
                    let idx = (len - trans.timer).max(F32::zero()) * 16 / len;
                    draw::set_palette(
                        &color_constants().lighten_palettes[idx.int().clamp(0, 15) as usize],
                    );
                }
                TransitionKind::Painting => {
                    let idx = if trans.enter {
                        trans.timer
                    } else {
                        trans.length - trans.timer
                    } * 16
                        / trans.length;
                    draw::set_palette(
                        &color_constants().lighten_palettes[idx.int().clamp(0, 15) as usize],
                    );
                }
                TransitionKind::Door
                | TransitionKind::Pipe
                | TransitionKind::Warp
                | TransitionKind::Star
                | TransitionKind::Death => {
                    let time = if trans.enter {
                        trans.length - trans.timer
                    } else {
                        trans.timer
                    };
                    let y_scale = 160 / config.screen_height as i32;
                    let hole_radius = ((time - F32::zero())
                        * 3
                        * y_scale
                        * F32::from_int(config.screen_height as i32 / 2))
                    .int()
                    .max(0);
                    let hole_pos =
                        Vec2::new(Fb::<E>::W as i32 / 2, config.screen_height as i32 / 2);

                    // This logic is a bit horrible. In effect, this just works out which parts of
                    // the screen need to be painted with black pixels to make the 'porthole' effect
                    // work.
                    for row in 0..config.screen_height {
                        let w = Fb::<E>::W as i32;
                        let blackout = |x0: i32, x1: i32| {
                            let x0 = x0.max(0);
                            let x1 = x1.min(w);
                            if x1 <= x0 {
                                return;
                            }

                            #[cfg(not(platform = "gba"))]
                            unsafe {
                                for x in x0..x1 {
                                    fb.ptr_at(x as usize, row)
                                        .write(u16::from_be_bytes([color_constants().black; 2]));
                                }
                            }

                            // On the GBA, we use the GBA's DMA hardware to write the black pixels
                            // because it's slightly faster
                            #[cfg(platform = "gba")]
                            unsafe {
                                static DMA_SRC: GbaCell<u32> = GbaCell::new(0);
                                DMA_SRC.write(u32::from_le_bytes([color_constants().black; 4]));
                                DMA3_SRC.write(&DMA_SRC as *const _ as _);
                                DMA3_COUNT.write((x1 - x0) as u16);
                                DMA3_DEST.write(fb.ptr_at(x0 as usize, row) as *mut _);
                                DMA3_CONTROL.write(
                                    DmaControl::new()
                                        .with_dest_addr_control(DestAddrControl::Increment)
                                        .with_src_addr_control(SrcAddrControl::Fixed)
                                        .with_start_time(DmaStartTime::Immediate)
                                        .with_enabled(true),
                                );
                            }
                        };

                        if (row as i32 - config.screen_height as i32 / 2).abs() >= hole_radius {
                            blackout(0, w);
                        } else {
                            let y_offset = (row as i32 - hole_pos.y) * y_scale;
                            let hole_w =
                                F32::from_int(hole_radius * hole_radius - y_offset * y_offset)
                                    .max(F32::zero())
                                    .sqrt()
                                    .int()
                                    / 2;
                            blackout(0, hole_pos.x - hole_w);
                            blackout(hole_pos.x + hole_w, w);
                        }
                    }
                }
            }
        }
    }
}

/// A component attached to entities that can be rendered.
pub struct Figure {
    /// Used for bin sorting, allows figures to be sorted in a list
    pub next: Option<Id<Figure>>,

    // Applied on top of existing entity transformation
    pub ori_offset_z: Option<F32>,
    pub extra_scale: Vec3<F32>,
    pub extra_ori: Vec3<F32>,
    /// Whether the trangles need flipping (for example, because the entity has been mirrored in an
    /// axis)
    pub flip_tris: bool,

    /// A flag that signifies that the figure's `transform` needs updating due to a change in any of
    /// the entity's transform inputs (position, orientation, scale, etc.)
    pub needs_transform: bool,

    /// Controls whether the game uses the stage rendering or figure rendering pipeline for this
    /// figure. Stage rendering is generally slower but results in more accurate triangle sorting,
    /// triangle subdivision to minimise warping, etc. For some entities, like moving platforms, it
    /// is desirable to use stage rendering instead to minimise visual problems.
    pub use_stage_rendering: bool,

    /// The transform associated with this entity. Used to translate figure vertices into world
    /// space coordinates during rendering.
    pub transform: Transform,
    /// The figure model that the figure is currently rendering with.
    pub model_id: FigureModelId,
    /// The location of the figure's shadow, if any.
    pub shadow: Option<Vec3<F32>>,
    /// The vertex points associated with the figure. For most entities, these are baked into the
    /// ROM, but for the player and other entities we do vertex animation instead. This is where the
    /// per-vertex animation state is stored.
    pub points: Option<Box<[ModelPoint]>>,
}

impl Figure {
    pub fn new(model_id: FigureModelId) -> Self {
        Self {
            next: None,
            ori_offset_z: None,
            extra_scale: Vec3::one(),
            extra_ori: Vec3::zero(),
            flip_tris: false,
            needs_transform: true,
            use_stage_rendering: false,
            transform: Transform::identity(),
            model_id,
            shadow: None,
            points: None,
        }
    }
}

/// A component attached to entities that are doors.
#[derive(Default)]
pub struct Door {
    /// Whether the door is flipped horizontally (useful for double doors).
    pub flip: bool,
    /// The transition that will occur when the player interacts with the door.
    pub goto: Option<Goto>,
    /// The event, if any, that will occur when the player interacts with the door.
    pub event: Option<Event>,
    /// How long since the door started being opened?
    pub open_timer: Option<F32>,
}

/// A component attached to entities that are stars.
#[derive(Default)]
pub struct Star {
    /// The transition that will occur when the player interacts with the star.
    pub goto: Option<Goto>,
}

/// A component attached to entities that can be collected by the player.
#[derive(Default)]
pub struct Collectable {}

/// A component attached to entities that are 'owned' by a specific stage segment.
///
/// Entities that are owned by a stage segment will be deleted when the parent segment is no longer
/// active (TODO: they should probably just be deactivated instead!)
pub struct ParentSegment(u16);

/// Define the ECS, and the storage limits for all of the components that appear within it.
crate::make_ecs! {
    #[derive(Default)]
    pub struct Entity[32] {
        pos: Pos[32],
        ori: Ori[32],
        vel: Vel[24],
        player: Player[3],
        door: Door[12],
        star: Star[8],
        figure: Figure[32],
        collectable: Collectable[24],
        collider: Collider[16],
        enemy: Enemy[16],
        parent_segment: ParentSegment[32],
        pole_store: Pole[16],
    }
}

/// A component attached to entities that have a position in the scene.
#[derive(Copy, Clone)]
pub struct Pos(Vec3<F32>);

impl core::ops::Deref for Pos {
    type Target = Vec3<F32>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl core::ops::DerefMut for Pos {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// A component attached to entities that have an orientation.
#[derive(Copy, Clone)]
pub struct Ori(Vec3<F32>);
impl core::ops::Deref for Ori {
    type Target = Vec3<F32>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl core::ops::DerefMut for Ori {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// A component attached to entities that have a velocity.
#[derive(Copy, Clone)]
pub struct Vel(pub Vec3<F32_12>);
impl core::ops::Deref for Vel {
    type Target = Vec3<F32_12>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl core::ops::DerefMut for Vel {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// A component attached to entities that the player can collide with, such as moving platforms.
#[derive(Default)]
pub struct Collider {
    /// A flag indicating that the collider is currently supporting the player's weight.
    ///
    /// This is used to tell bridges when to start tilting.
    pub supports_player: bool,
    /// Whether the collider tilts when the player is on it.
    pub tilts: bool,
}

impl Collider {
    pub fn bridge() -> Self {
        Self {
            tilts: true,
            ..Self::default()
        }
    }

    pub fn solid() -> Self {
        Self::default()
    }
}

/// A component attached to entities that can be climbed by the player.
pub struct Pole {
    /// The height of the pole from its base.
    pub height: F32,
}

/// Manages the state of visual particles, like dust and sparkles.
#[derive(Default)]
pub struct ParticleMgr {
    pub particles: ArrayVec<Particle, 8>,
}

impl ParticleMgr {
    pub fn create_dust(&mut self, pos: Vec3<F32>, lifetime: F32, size: F32) {
        let sz = size.cast();
        let _ = self.particles.try_push(Particle {
            lifetime,
            initial_size: size,
            billboard: Billboard {
                origin: ModelPoint::from_fixed(pos),
                angle: F32::zero(),
                bounds_min: Vec2::new(-sz, -sz),
                bounds_max: Vec2::new(sz, sz),
                tex_id: 0,
                color: 0,
                _pad: 0,
            },
            kind: ParticleKind::Dust,
        });
    }

    pub fn create_sparkle(&mut self, pos: Vec3<F32>, lifetime: F32, size: F32) {
        let sz = size.cast();
        let _ = self.particles.try_push(Particle {
            lifetime,
            initial_size: size,
            billboard: Billboard {
                origin: ModelPoint::from_fixed(pos),
                angle: F32::zero(),
                bounds_min: Vec2::new(-sz, -sz),
                bounds_max: Vec2::new(sz, sz),
                tex_id: 0,
                color: 0,
                _pad: 0,
            },
            kind: ParticleKind::Sparkle,
        });
    }

    #[inline]
    pub fn tick(&mut self, dt: F32) {
        in_iwram(|| {
            // Update particle state for this tick
            self.particles.retain(|p| {
                p.lifetime -= dt;
                // Make particles shrink over time
                let sz = p.initial_size.min(p.lifetime).cast();
                p.billboard.bounds_min = Vec2::new(-sz, -sz);
                p.billboard.bounds_max = Vec2::new(sz, sz);
                // Remove expired particles
                p.lifetime > F32::zero()
            });
        });
    }
}

/// Represents the state of a particle.
pub struct Particle {
    pub lifetime: F32,
    pub billboard: Billboard,
    pub kind: ParticleKind,
    pub initial_size: F32,
}

pub enum ParticleKind {
    Dust,
    Sparkle,
}
