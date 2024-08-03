use super::*;

const MAX_POINTS: usize = 115;

#[derive(Copy, Clone, PartialEq)]
pub struct Goto {
    pub stage: StageId,
    pub pos: Vec3<Fp>,
    pub cam_rpos: Vec3<Fp>,
}

#[derive(Copy, Clone, PartialEq)]
pub enum GotoKind {
    Death,
    Door,
    Star,
}

#[derive(Copy, Clone, PartialEq)]
pub enum Action {
    Jump(u8),
    LongJump,
    WallJump,
    Dive,
    FlipJump,
    BackFlip,
    WallSlide,
    GroundPound(Fp),
    // Replace with `Forced`
    Goto(Fp, GotoKind, Option<Goto>),
}

const GROUND_POUND_FREEZE: Fp = Fp::from_f32(0.45);

#[derive(Copy, Clone)]
enum Barrier {
    Floor,
    Slope,
    Wall,
    Ceiling,
}

pub struct Player {
    // State
    pub pos: Vec3<Fp>,
    pub vel: Vec3<Fp>,
    pub ori: Vec3<Fp>,
    pub action: Option<Action>,
    pub anim_time: Fp,
    pub time_since_footstep: Fp,
    last_jump_timer: Option<(u8, Fp)>,
    pub health: u8,

    // Output
    pub floor_z: Option<Fp>,
    // TODO: Unify into `on_barrier: Option<Barrier>`
    pub on_ground: bool,
    pub on_wall: Option<Vec3<Fp>>,
    pub old_pos: Vec3<Fp>,
    pub move_dir: Option<Vec2<Fp>>,
    pub crouching: bool,
    pub turn_rate: Fp,

    // Animation
    pub transform: Transform,
    pub points: [ModelPoint; MAX_POINTS],
}

impl Player {
    pub fn new() -> Self {
        let pos = Vec3::new(Fp::zero(), Fp::zero(), Fp::from_i32(5));
        Self {
            pos,
            vel: Vec3::zero(),
            ori: Vec3::zero(),
            action: None,
            anim_time: Fp::zero(),
            time_since_footstep: Fp::zero(),
            last_jump_timer: None,
            health: 8,
            //currplayer: 0,
            floor_z: None,
            on_ground: false,
            on_wall: None,
            old_pos: pos,
            move_dir: None,
            crouching: false,
            turn_rate: Fp::zero(),

            transform: Transform::identity(),
            points: [ModelPoint::from_fixed(Vec3::zero()); MAX_POINTS],
        }
    }

    // #[link_section = ".fast_text"]
    // #[optimize(size)]
    #[instruction_set(arm::t32)]
    #[inline(never)]
    pub fn tick(&mut self, dt: Fp, stage: &Stage, config: &Config) {
        if !matches!(self.action, Some(Action::GroundPound(tick)) if tick < GROUND_POUND_FREEZE) {
            self.pos += self.vel * dt;
        }

        let (grav, terminal_vel) = (Fp::from_f32(12.0), Fp::from_f32(-10.0));

        let foot = Fp::from_f32(0.025);
        let mid = Fp::from_f32(0.2);

        // Collide with surfaces
        let was_on_ground = self.on_ground;
        self.on_ground = false;
        self.on_wall = None;
        let new_pos = self.pos;
        for tri in stage.tris_at(self.pos.xy()) {
            if let Some((snap_dist, old_snap_dist)) =
                tri_snap_at(self.old_pos, new_pos, foot, mid, stage, tri)
            {
                let norm = tri.norm_fixed();

                const WALL_THRESHOLD: f32 = 0.2;
                let (barrier, min_snap) = if norm.z > Fp::from_f32(0.8) {
                    // Unlike other barriers, the player can 'snap' to a floor that a little way below them, to prevent
                    // repeated falling when walking down slopes.
                    // TODO: Find a dt-independent solution to this instead
                    (
                        Barrier::Floor,
                        if was_on_ground && self.vel.z <= Fp::zero() {
                            Fp::from_f32(-0.15)
                        } else {
                            Fp::zero()
                        },
                    )
                } else if norm.z > Fp::from_f32(WALL_THRESHOLD) {
                    (Barrier::Slope, Fp::zero())
                } else if norm.z > Fp::from_f32(-WALL_THRESHOLD) {
                    (Barrier::Wall, Fp::zero())
                } else {
                    (Barrier::Ceiling, Fp::zero())
                };

                // Only push out of the triangle if we were in front of it previously and are now behind it
                if snap_dist >= min_snap && old_snap_dist <= Fp::zero()
                    // Only push out of the triangle if we are moving into it
                    && (matches!(barrier, Barrier::Floor) || (new_pos - self.old_pos).dot(norm) <= Fp::zero())
                {
                    self.pos += norm * snap_dist;
                    match barrier {
                        // Floors arrest vertical velocity but maintain horizontal velocity
                        Barrier::Floor => {
                            if self.vel.z <= Fp::zero() {
                                if self.vel.z <= terminal_vel {
                                    self.health = self.health.saturating_sub(1);
                                }
                                self.vel.z = Fp::zero();
                                self.on_ground = true;
                            }
                        }
                        // Slopes cause the player to slide
                        Barrier::Slope => {
                            // TODO: Add dedicated sliding action
                            self.action = Some(Action::Dive);
                            self.vel += norm.xy().with_z(Fp::zero()) * Fp::from_f32(20.0) * dt;
                        }
                        // Walls and ceilings simply arrest velocity in the direction of the barrier
                        Barrier::Wall => {
                            if self
                                .move_dir
                                .map_or(false, |md| md.dot(-norm.xy()) > Fp::from_f32(0.3))
                            {
                                self.on_wall = Some(norm);
                            }
                            self.vel -= norm * norm.dot(self.vel);
                        }
                        Barrier::Ceiling => {}
                    }
                }
            }
        }
        self.old_pos = self.pos;

        // Find the closest floor, for our shadow
        self.floor_z = stage
            .tris_at(self.pos.xy())
            .filter_map(|tri| tri_z_at(self.pos.xy(), stage, tri))
            .filter(|z| *z <= self.pos.z + mid)
            .max();

        // Apply friction
        let friction = match self.action {
            _ if !self.on_ground && self.on_wall.is_none() => 0.3,
            Some(Action::Dive) => 0.1,
            _ if self.crouching => 0.025f32,
            _ => 0.0005f32,
        };
        self.vel *= if self.action == Some(Action::WallSlide) {
            Vec3::broadcast(Fp::from_f32(friction.powf(dt.to_f32())))
        } else {
            Vec2::broadcast(Fp::from_f32(friction.powf(dt.to_f32()))).with_z(Fp::one())
        };
        // To avoid precision issues, snap small velocities to zero
        if self.vel.xy().magnitude_squared() < Fp::from_f32(0.025) {
            self.vel = Vec2::zero().with_z(self.vel.z);
        }

        // Apply gravity
        if !self.on_ground {
            self.vel.z = (self.vel.z - grav * dt).max(terminal_vel);
        }

        // Reset actions

        if self.on_ground {
            self.last_jump_timer = match self.action {
                Some(Action::Jump(i)) => Some((i, Fp::zero())),
                Some(_) => None,
                None => self.last_jump_timer.map(|(id, t)| (id, t + dt)),
            };
        }

        self.action = match self.action {
            Some(
                Action::Jump(_)
                | Action::FlipJump
                | Action::BackFlip
                | Action::LongJump
                | Action::WallJump,
            ) if self.on_ground => None,
            Some(Action::Dive)
                if self.on_ground && self.vel.magnitude_squared() < Fp::from_f32(0.1) =>
            {
                None
            }
            Some(Action::WallSlide)
                if self.on_ground || self.on_wall.is_none() || self.vel.z >= Fp::zero() =>
            {
                None
            }
            Some(Action::GroundPound(_)) if self.on_ground => None,
            Some(Action::GroundPound(tick)) => Some(Action::GroundPound(tick + dt)),
            Some(Action::Goto(tick, kind, goto)) => Some(Action::Goto(tick + dt, kind, goto)),
            action => action,
        };

        // Apply wall sliding
        if !self.on_ground
            && self.on_wall.is_some()
            && self.vel.z < Fp::from_f32(-0.5)
            && matches!(
                self.action,
                None | Some(
                    Action::Jump(_) | Action::BackFlip | Action::LongJump | Action::WallJump
                )
            )
        {
            self.action = Some(Action::WallSlide);
        }

        // Lerp orientation
        self.turn_rate = Lerp::lerp_unclamped(
            self.turn_rate,
            if matches!(self.action, Some(Action::Goto(_, _, _))) {
                Fp::zero()
            } else if let Some(wall_norm) = self.on_wall
                && self.action == Some(Action::WallSlide)
            {
                self.ori.x = Fp::from_f32(wall_norm.x.to_f32().atan2(wall_norm.y.to_f32()));
                Fp::zero()
            } else if self.vel.xy().magnitude_squared() > Fp::from_f32(0.1) {
                let tgt_ori = if self.action.is_none() {
                    self.move_dir.map_or(self.ori.x, |md| {
                        Fp::from_f32(md.x.to_f32().atan2(md.y.to_f32()))
                    })
                } else {
                    Fp::from_f32(self.vel.x.to_f32().atan2(self.vel.y.to_f32()))
                };
                let tgt_ori = if (tgt_ori - self.ori.x).abs() < Fp::from_f32(TAU * 0.5) {
                    tgt_ori
                } else if tgt_ori > self.ori.x {
                    tgt_ori - Fp::from_f32(TAU)
                } else {
                    tgt_ori + Fp::from_f32(TAU)
                };

                let lerp_rate = if self.action == Some(Action::BackFlip) {
                    Fp::zero()
                } else if self.on_ground {
                    (Fp::from_f32(-0.5) + (tgt_ori - self.ori.x).abs() * Fp::from_f32(1.0))
                        // (Fp::<8>::from_f32(2.0) - self.vel.xy().magnitude().shr(3))
                        .clamp(Fp::from_f32(0.25), Fp::one())
                } else {
                    Fp::<8>::from_f32(0.3)
                };

                self.ori.x = Lerp::lerp_unclamped(
                    self.ori.x,
                    tgt_ori,
                    lerp_rate / (Fp::from_f32(1.0) + (tgt_ori - self.ori.x).abs()),
                );
                if self.ori.x > Fp::from_f32(TAU) {
                    self.ori.x -= Fp::from_f32(TAU)
                }
                if self.ori.x < Fp::zero() {
                    self.ori.x += Fp::from_f32(TAU)
                }

                if self.on_ground {
                    (tgt_ori - self.ori.x) * Fp::from_f32(0.5)
                } else {
                    Fp::zero()
                }
            } else {
                Fp::zero()
            },
            Fp::<8>::from_f32(0.3),
        );

        self.animate(dt, config);
    }

    fn is_sliding(&self) -> bool {
        matches!(self.action, Some(Action::Dive))
    }

    #[link_section = ".fast_text"]
    // #[optimize(size)]
    #[inline(never)]
    pub fn animate(&mut self, dt: Fp, config: &Config) {
        // Set up model transform
        self.transform = Transform {
            mat: vek::row_major::Mat3::identity()
                .rotated_x(if self.action == Some(Action::Dive) {
                    self.vel.z * Fp::from_f32(0.1)
                } else if self.action == Some(Action::FlipJump) {
                    let half_tau = Fp::from_f32(TAU * 0.5);
                    self.vel.z.clamp(-half_tau, half_tau) + half_tau
                } else if self.action == Some(Action::BackFlip) {
                    let tau = Fp::from_f32(TAU);
                    (Fp::from_f32(2.5) - self.vel.z).clamp(-tau, tau) + tau
                } else if self.action == Some(Action::Jump(2)) {
                    let half_tau = Fp::from_f32(TAU * 0.5);
                    self.vel.z.clamp(-half_tau, half_tau) + half_tau
                } else if let Some(Action::GroundPound(tick)) = self.action {
                    let tau = Fp::from_f32(TAU);
                    -(tick * Fp::from_f32(20.0)).min(tau)
                } else if self.on_ground && self.action.is_none() {
                    // Fp::zero()
                    -self.vel.magnitude_squared() * Fp::from_f32(0.02)
                } else {
                    Fp::zero()
                })
                .rotated_y(
                    if
                    /*self.on_ground && self.action.is_none()*/
                    true {
                        self.turn_rate.clamp(Fp::from_f32(-0.3), Fp::from_f32(0.3))
                    } else {
                        Fp::zero()
                    },
                )
                .rotated_z(
                    if let Some(Action::Goto(tick, GotoKind::Star, _)) = self.action {
                        let tau = Fp::from_f32(TAU);
                        -self.ori.x + (tick * Fp::from_f32(12.0)).clamp(Fp::zero(), tau)
                    } else {
                        -self.ori.x
                    },
                )
                .scaled_3d(Vec3::new(
                    Fp::from_f32(0.065),
                    Fp::from_f32(0.065),
                    Fp::from_f32(0.065),
                )),
            offs: self.pos,
        };

        let anim_dt = match self.action {
            Some(Action::Jump(2) | Action::BackFlip) => Fp::zero(),
            Some(Action::Jump(_) | Action::FlipJump) => dt,
            _ => {
                use vek::num_traits::Float;
                dt * self.vel.xy().magnitude_squared().sqrt() * Fp::from_f32(0.55)
            }
        };
        self.anim_time += anim_dt;
        self.time_since_footstep += anim_dt;

        let figure = figure::load(config.player_figure);
        let (anim, frame) = match self.action {
            Some(Action::Jump(0)) => (figure.anims[2], 0),
            Some(Action::Jump(1)) if self.vel.z < Fp::zero() => (figure.anims[10], 0),
            Some(Action::Jump(1)) => (figure.anims[7], 0),
            Some(Action::Jump(_)) if self.vel.z > Fp::from_f32(2.5) => (figure.anims[7], 0),
            Some(Action::Jump(_)) if self.vel.z > Fp::from_f32(-2.5) => (figure.anims[6], 0),
            Some(Action::Jump(_)) => (figure.anims[8], 0),
            Some(Action::LongJump) => (figure.anims[4], 0),
            Some(Action::WallJump) => (figure.anims[10], 0),
            Some(Action::Dive) => (figure.anims[5], 0),
            Some(Action::FlipJump) => (figure.anims[6], 0),
            Some(Action::BackFlip) if self.vel.z > Fp::from_f32(2.0) => (figure.anims[6], 0),
            Some(Action::BackFlip) => (figure.anims[8], 0),
            Some(Action::WallSlide) => (figure.anims[9], 0),
            Some(Action::GroundPound(tick)) if tick < GROUND_POUND_FREEZE => (figure.anims[6], 0),
            Some(Action::GroundPound(_)) => (figure.anims[11], 0),
            Some(Action::Goto(tick, GotoKind::Door, _)) if tick < Fp::from_f32(0.3) => {
                (figure.anims[13], 0)
            }
            Some(Action::Goto(tick, GotoKind::Door, _)) if tick < Fp::from_f32(0.8) => {
                (figure.anims[13], 1)
            }
            Some(Action::Goto(tick, GotoKind::Door, _)) if tick < Fp::from_f32(1.2) => {
                (figure.anims[1], 0)
            }
            Some(Action::Goto(tick, GotoKind::Door, _)) if tick < Fp::from_f32(1.35) => {
                (figure.anims[1], 1)
            }
            Some(Action::Goto(tick, GotoKind::Door, _)) if tick < Fp::from_f32(1.5) => {
                (figure.anims[1], 2)
            }
            Some(Action::Goto(tick, GotoKind::Door, _)) => (figure.anims[1], 1),
            Some(Action::Goto(tick, GotoKind::Death, _)) => (figure.anims[14], 0),
            Some(Action::Goto(tick, GotoKind::Star, _)) => {
                (figure.anims[15], (tick * Fp::from_f32(3.5)).int().min(3))
            }
            None if self.on_ground => {
                if self.crouching {
                    (figure.anims[3], 0)
                } else if self.vel.magnitude_squared() > Fp::from_f32(0.1) {
                    if self
                        .move_dir
                        .map_or(false, |md| md.dot(self.vel.xy()) < Fp::zero())
                        && false
                    {
                        (figure.anims[12], 0)
                    } else {
                        if self.time_since_footstep > Fp::from_f32(0.27) {
                            if let Some(sound) =
                                config.player_figure.map_action_sfx(ActionSfx::Footstep)
                            {
                                unsafe {
                                    Audio::global().play_sfx(sound);
                                }
                            }
                            self.time_since_footstep = Fp::zero();
                        }

                        (
                            figure.anims[1],
                            ((self.anim_time * Fp::from_f32(7.0)).int() % 4 - 2).abs(),
                        )
                    }
                } else {
                    (figure.anims[0], 0)
                }
            }
            None => (figure.anims[10], 0),
        };
        let blend = Fp::from_f32(0.000001f32.powf(dt.to_f32()));
        let point_range = figure.keyframes[anim.0 as usize + frame as usize];
        for i in 0..figure.points.len() / (figure.keyframes.len() + 1) {
            let new_point = figure.points[point_range.0 as usize + i];
            self.points[i] = ModelPoint::from_fixed(
                new_point.pos_fixed()
                    + (self.points[i].pos_fixed() - new_point.pos_fixed()) * blend,
            );
        }
    }

    // #[link_section = ".fast_text"]
    #[optimize(size)]
    #[inline(never)]
    pub fn handle_input(
        &mut self,
        camera: &Camera,
        dt: Fp,
        keys: KeyInput,
        keys_change: KeyInput,
        config: &Config,
    ) {
        if let Some(Action::Goto(tick, GotoKind::Door, _)) = self.action {
            if tick > Fp::from_f32(0.8) {
                use vek::num_traits::Float;
                self.vel = Vec2::new(self.ori.x.sin(), self.ori.x.cos()).with_z(Fp::zero());
            }
            return;
        }

        const JUMP_FACTOR: f32 = 1.0;

        let vel_xy_sq = self.vel.xy().magnitude_squared();
        // Jumping
        if keys_change.a() && self.on_ground && self.action.is_none() {
            self.action = if self.crouching {
                if vel_xy_sq > Fp::from_f32(0.1) {
                    self.vel =
                        (self.vel.xy().normalized() * Fp::from_f32(8.0)).with_z(Fp::from_f32(2.5));
                    if let Some(sound) = config.player_figure.map_action_sfx(ActionSfx::LongJump) {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                    Some(Action::LongJump)
                } else {
                    use vek::num_traits::Float;

                    self.vel = (Vec2::new(self.ori.x.sin(), self.ori.x.cos()) * Fp::from_f32(-1.5))
                        .with_z(Fp::from_f32(6.5));
                    self.anim_time = Fp::zero();
                    if let Some(sound) = config.player_figure.map_action_sfx(ActionSfx::BackFlip) {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                    Some(Action::BackFlip)
                }
            } else {
                // Double and triple jumps
                let jump_id = if let Some((id, timer)) = self.last_jump_timer
                    && timer < Fp::from_f32(0.4)
                {
                    // Are we moving fast enough to triple jump?
                    if vel_xy_sq > Fp::from_f32(2.5) {
                        (id + 1) % 3
                    } else {
                        (id + 1) % 2
                    }
                } else {
                    self.last_jump_timer = None;
                    0
                };
                let z_vel = match jump_id {
                    0 => 3.5,
                    1 => 4.0,
                    _ => 5.5,
                };
                self.vel.z = Fp::from_f32(z_vel);
                self.anim_time = Fp::zero();

                if let Some(sound) = config
                    .player_figure
                    .map_action_sfx(ActionSfx::Jump(jump_id))
                {
                    unsafe {
                        Audio::global().play_sfx(sound);
                    }
                }

                Some(Action::Jump(jump_id))
            };
        } else if keys.a()
            && matches!(self.action, Some(Action::Jump(_)))
            && self.vel.z > Fp::zero()
        {
            self.vel.z += Fp::from_f32(4.5) * dt;
        }

        // Wall jumping
        if let Some(wall_norm) = self.on_wall
            && keys_change.a()
            && self.action == Some(Action::WallSlide)
        {
            self.vel += wall_norm.normalized() * Fp::from_f32(5.0);
            self.vel.z = Fp::from_f32(5.0);
            if let Some(sound) = config.player_figure.map_action_sfx(ActionSfx::WallJump) {
                unsafe {
                    Audio::global().play_sfx(sound);
                }
            }
            self.action = Some(Action::WallJump);
        }

        if (keys_change.l() || keys_change.a())
            && self.on_ground
            && matches!(self.action, Some(Action::Dive))
        {
            // Cancel dive
            self.action = Some(Action::FlipJump);
            self.anim_time = Fp::zero();
            self.vel.z = Fp::from_f32(3.0);
        } else if keys_change.l()
            && matches!(self.action, None | Some(Action::Jump(_) | Action::WallJump))
            && vel_xy_sq > Fp::from_f32(0.5)
        {
            // Diving
            self.action = Some(Action::Dive);
            self.vel = (self.vel.xy().normalized() * Fp::from_f32(6.5)).with_z(Fp::from_f32(3.25));

            if let Some(sound) = config.player_figure.map_action_sfx(ActionSfx::Dive) {
                unsafe {
                    Audio::global().play_sfx(sound);
                }
            }
        }

        if keys_change.r()
            && !self.on_ground
            && matches!(
                self.action,
                None | Some(Action::Jump(_) | Action::BackFlip | Action::WallJump)
            )
        {
            self.vel = Vec3::zero();
            self.action = Some(Action::GroundPound(Fp::zero()));
        }

        self.crouching = self.on_ground && keys.r();

        let old_move_dir = self.move_dir;
        self.move_dir = None;
        if (keys.up() || keys.down() || keys.left() || keys.right()) && !self.crouching {
            let dir_x = (
                (camera.ori.x.to_f32() - TAU * 0.25).sin(),
                -(camera.ori.x.to_f32() - TAU * 0.25).cos(),
            );
            let dir_y = (camera.ori.x.to_f32().sin(), -camera.ori.x.to_f32().cos());

            let force = match self.action {
                Some(Action::Jump(_) | Action::FlipJump | Action::BackFlip) => Fp::from_f32(3.5),
                Some(Action::LongJump) => Fp::from_f32(6.0),
                Some(Action::WallJump) => Fp::from_f32(2.0),
                Some(Action::Dive) if self.on_ground => Fp::from_f32(1.0),
                Some(Action::Dive) => Fp::from_f32(4.0),
                Some(Action::WallSlide) => Fp::from_f32(10.0),
                Some(Action::GroundPound(_)) => Fp::zero(),
                Some(Action::Goto(_, _, _)) => Fp::zero(),
                None if self.on_ground => Fp::from_f32(20.0),
                None => Fp::from_f32(10.0),
            };
            let amount_x = Fp::from_f32(keys.left() as i32 as f32 - keys.right() as i32 as f32);
            let amount_y = Fp::from_f32(keys.down() as i32 as f32 - keys.up() as i32 as f32);

            let move_dir = Vec2::new(
                Fp::from_f32(dir_y.0) * amount_y + Fp::from_f32(dir_x.0) * amount_x,
                Fp::from_f32(dir_y.1) * amount_y + Fp::from_f32(dir_x.1) * amount_x,
            )
            .normalized();
            self.move_dir = Some(move_dir);
            self.vel += (move_dir * force * dt).with_z(Fp::zero());
        }
    }
}

#[link_section = ".fast_text"]
fn tri_z_at(p: Vec2<Fp>, stage: &Stage, tri: &ModelTri) -> Option<Fp> {
    let tri_min = tri.min.map(|e| Fp::from_i32(e as i32) / Fp::from_i32(256));
    let tri_max = tri.max.map(|e| Fp::from_i32(e as i32) / Fp::from_i32(256));

    if p.x < tri_min.x || p.x > tri_max.x || p.y < tri_min.y || p.y > tri_max.y {
        return None;
    }

    fn edge(a: Vec2<Fp>, b: Vec2<Fp>, c: Vec2<Fp>) -> Fp {
        (c.y - b.y) * (a.x - b.x) - (c.x - b.x) * (a.y - b.y)
    }

    let (a, b, c) = (
        stage.points[tri.a.point as usize].pos_fixed(),
        stage.points[tri.b.point as usize].pos_fixed(),
        stage.points[tri.c.point as usize].pos_fixed(),
    );

    let area = edge(a.xy(), b.xy(), c.xy());

    if area <= Fp::zero() {
        return None;
    }

    let edge_a = edge(b.xy(), c.xy(), p);
    let edge_b = edge(c.xy(), a.xy(), p);
    let edge_c = edge(a.xy(), b.xy(), p);

    if edge_a <= Fp::zero() || edge_b <= Fp::zero() || edge_c <= Fp::zero() {
        return None;
    }
    let div = Fp::from_i32(256) / area.max(Fp::from_f32(0.01)); //unsafe { recip::<256>(area.to_raw() / 64) };
    let wa = edge_a * div / Fp::from_i32(256);
    let wb = edge_b * div / Fp::from_i32(256);
    let wc = edge_c * div / Fp::from_i32(256);

    Some(a.z * wa + b.z * wb + c.z * wc)
}

#[link_section = ".fast_text"]
fn tri_snap_at(
    p0: Vec3<Fp>,
    p1: Vec3<Fp>,
    foot: Fp,
    mid: Fp,
    stage: &Stage,
    tri: &ModelTri,
) -> Option<(Fp, Fp)> {
    let tri_min = tri.min.map(|e| Fp::from_i32(e as i32) / Fp::from_i32(256));
    let tri_max = tri.max.map(|e| Fp::from_i32(e as i32) / Fp::from_i32(256));

    if p0.x.max(p1.x) < tri_min.x - mid
        || p0.x.min(p1.x) > tri_max.x + mid
        || p0.y.max(p1.y) < tri_min.y - mid
        || p0.y.min(p1.y) > tri_max.y + mid
        || p0.z.max(p1.z) + mid < tri_min.z - mid
        || p0.z.min(p1.z) + mid > tri_max.z + mid
    {
        return None;
    }

    let (a, b, c) = (
        stage.points[tri.a.point as usize].pos_fixed(),
        stage.points[tri.b.point as usize].pos_fixed(),
        stage.points[tri.c.point as usize].pos_fixed(),
    );

    let clip = (a - (p1 + Vec3::unit_z() * mid)).dot(tri.norm_fixed()) + mid;
    let old_clip = (a - (p0 + Vec3::unit_z() * mid)).dot(tri.norm_fixed());

    // A collision can be triggered if either our current or previous position lies in the triangle frustum
    if inside_tri(p0 + Vec3::unit_z() * foot, a, b, c, tri.norm_fixed())
        || inside_tri(p1 + Vec3::unit_z() * foot, a, b, c, tri.norm_fixed())
    {
        Some((clip, old_clip))
    } else {
        None
    }
}

#[link_section = ".fast_text"]
pub fn inside_tri(p: Vec3<Fp>, a: Vec3<Fp>, b: Vec3<Fp>, c: Vec3<Fp>, norm: Vec3<Fp>) -> bool {
    norm.cross(a - c).dot(p - a) <= Fp::zero()
        && norm.cross(b - a).dot(p - b) <= Fp::zero()
        && norm.cross(c - b).dot(p - c) <= Fp::zero()
}
