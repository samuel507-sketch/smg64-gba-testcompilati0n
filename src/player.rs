use super::*;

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
    Slide,
    FlipJump,
    BackFlip,
    WallSlide,
    GroundPound(Fp),
    // Replace with `Forced`
    Goto(Fp, GotoKind),
    PowerSwim(Fp),
}

pub const GROUND_POUND_FREEZE: Fp = Fp::from_f32(0.45);

#[derive(Copy, Clone)]
pub enum Barrier {
    Floor,
    Slope,
    Wall,
    Ceiling,
}

#[derive(Clone)]
pub struct Player {
    // State
    pub vel: Vec3<Fp>,
    pub ori: Vec3<Fp>,
    pub action: Option<Action>,
    pub anim_time: Fp,
    pub time_since_footstep: Fp,
    pub last_jump_timer: Option<(u8, Fp)>,
    pub health: u8,

    // Output
    pub floor_z: Option<Fp>,
    // Some(surface)
    pub on_ground: Option<Surface>,
    pub on_slope: Option<Surface>,
    pub on_wall: Option<Vec3<Fp>>,
    pub old_pos: Vec3<Fp>,
    pub move_dir: Option<Vec2<Fp>>,
    pub ori_dir: Vec2<Fp>,
    pub crouching: bool,
    // Some(on_surface)
    pub swimming: Option<bool>,
    pub turn_rate: Fp,
}

impl Player {
    pub fn new() -> Self {
        // let pos = Vec3::new(Fp::zero(), Fp::zero(), Fp::from_i32(5));
        Self {
            // pos,
            vel: Vec3::zero(),
            ori: Vec3::zero(),
            action: None,
            anim_time: Fp::zero(),
            time_since_footstep: Fp::zero(),
            last_jump_timer: None,
            health: 8,
            //currplayer: 0,
            floor_z: None,
            on_ground: None,
            on_slope: None,
            on_wall: None,
            old_pos: Vec3::zero(),
            move_dir: None,
            ori_dir: Vec2::unit_y(),
            crouching: false,
            swimming: None,
            turn_rate: Fp::zero(),
        }
    }

    pub fn is_sliding(&self) -> bool {
        matches!(self.action, Some(Action::Dive | Action::Slide))
    }
}

#[instruction_set(arm::t32)]
#[inline(never)]
pub fn tick(scene: &mut Scene, dt: Fp) {
    let join = scene
        .entities
        .join((&mut *scene.player_store, &mut *scene.pos_store));

    for (player, pos) in join {
        // Player body size
        let mid = Fp::from_f32(0.2);
        let mid_offset = Vec3::unit_z() * mid;
        let waist_depth = scene.water_level.map(|wl| wl - mid);

        if !matches!(player.action, Some(Action::GroundPound(tick)) if tick < GROUND_POUND_FREEZE) {
            let mut vel_offset = player.vel * dt;

            // When swimming, clamp position due to velocity change to below the water
            // TODO: This feels like a huge hack
            if let Some(wd) = waist_depth
                && player.swimming.is_some()
                && !matches!(player.action, Some(Action::Jump(_)))
            {
                vel_offset.z = vel_offset.z.min((wd - pos.z).max(Fp::zero()));
            }

            player.old_pos = **pos;
            **pos += vel_offset;
        }

        // Set swimming state
        player.swimming = waist_depth.and_then(|wd| {
            if pos.z == wd {
                Some(true)
            } else if pos.z < wd {
                Some(false)
            } else {
                None
            }
        });

        let (grav, terminal_vel) = if player.swimming.is_some() {
            (Fp::from_f32(0.0), None)
        } else {
            (Fp::from_f32(12.0), Some(Fp::from_f32(-10.0)))
        };

        // Apply gravity
        player.vel.z = player.vel.z - grav * dt;
        if let Some(terminal_vel) = terminal_vel
            && player.vel.z < terminal_vel
        {
            player.vel.z = terminal_vel;
        }

        // Collide with surfaces
        let was_on_ground = player.on_ground.is_some();
        player.on_ground = None;
        player.on_slope = None;
        player.on_wall = None;
        in_default(|| {
            let new_pos = **pos;
            for tri in scene.stage.tris_at(pos.xy()) {
                let p0 = player.old_pos + mid_offset;
                let p1 = **pos + mid_offset;
                if let Some((snap_new, snap_old)) =
                    phys::tri_collision_on(p0, p1, &scene.stage, tri)
                {
                    let norm = tri.norm_fixed();

                    // Offset the new snap position by the collider width
                    let snap_new = snap_new + mid;

                    // Unlike other barriers, the player can 'snap' to a floor that a little way below them, to prevent
                    // repeated falling when walking down slopes.
                    // TODO: Find a dt-independent solution to this instead
                    let floor_min_snap = if was_on_ground && player.vel.z <= Fp::zero() {
                        Fp::from_f32(-0.25)
                    } else {
                        Fp::zero()
                    };

                    const FLOOR_THRESHOLD: f32 = 0.8;
                    const WALL_THRESHOLD: f32 = 0.2;
                    let (barrier, min_snap) = if norm.z < Fp::from_f32(-WALL_THRESHOLD) {
                        (Barrier::Ceiling, Fp::zero())
                    } else if norm.z < Fp::from_f32(WALL_THRESHOLD) {
                        (Barrier::Wall, Fp::zero())
                    } else if (tri.surface.is(SurfaceKind::Slide)
                        || norm.z < Fp::from_f32(FLOOR_THRESHOLD))
                        && !tri.surface.is(SurfaceKind::Floor)
                    {
                        (Barrier::Slope, Fp::zero())
                    } else {
                        (Barrier::Floor, floor_min_snap)
                    };

                    // Only push out of the triangle if we were in front of it previously and are now behind it
                    if snap_new >= min_snap && snap_old <= Fp::zero() {
                        **pos += norm * snap_new;
                        match barrier {
                            // Swimming is special-cased: all barriers behave like ceilings
                            _ if player.swimming.is_some() => {
                                // Arrest velocity relative to barrier
                                player.vel -= norm * norm.dot(player.vel);
                            }
                            // Floors arrest vertical velocity but maintain horizontal velocity
                            Barrier::Floor => {
                                // Fall damage
                                if let Some(terminal_vel) = terminal_vel
                                    && player.vel.z <= terminal_vel
                                {
                                    player.health = player.health.saturating_sub(1);
                                }

                                if !was_on_ground && player.vel.z < Fp::zero() {
                                    let _ = scene.particles.create_dust(
                                        **pos,
                                        scene.time,
                                        Fp::from_f32(0.5),
                                        Fp::from_f32(0.2),
                                    );
                                }
                                if player.vel.z <= Fp::zero() {
                                    if player.is_sliding() {
                                        // Arrest velocity relative to barrier (ignoring z component to prevent breaking floor snapping)
                                        player.vel -=
                                            (norm * norm.dot(player.vel)).xy().with_z(Fp::zero());
                                    }
                                    player.vel.z = Fp::zero();

                                    player.on_ground = Some(tri.surface);
                                }
                            }
                            // Slopes cause the player to slide
                            Barrier::Slope => {
                                use vek::num_traits::Float;
                                player.action = match player.action {
                                    Some(Action::Dive) => Some(Action::Dive),
                                    Some(Action::Slide) => Some(Action::Slide),
                                    _ => {
                                        if player.ori_dir.dot(norm.xy()) > Fp::zero() {
                                            Some(Action::Slide)
                                        } else {
                                            Some(Action::Dive)
                                        }
                                    }
                                };
                                // Arrest velocity relative to barrier
                                player.vel -= norm * norm.dot(player.vel);
                                player.on_slope = Some(tri.surface);
                            }
                            // Walls and ceilings simply arrest velocity in the direction of the barrier
                            Barrier::Wall => {
                                if player.move_dir.map_or(false, |md| {
                                    md.dot(-norm.xy()) > Fp::from_f32(/*0.3*/ 0.0)
                                }) {
                                    player.on_wall = Some(norm);
                                }
                                // Arrest velocity relative to barrier
                                player.vel -= norm * norm.dot(player.vel);
                            }
                            Barrier::Ceiling => {
                                // Bonk!
                                player.vel.z = player.vel.z.min(Fp::zero());
                            }
                        }
                    }
                }
            }

            // Find the closest floor, for our shadow
            player.floor_z = scene
                .stage
                .tris_at(pos.xy())
                .filter_map(|tri| phys::tri_z_at(pos.xy(), &scene.stage, tri))
                .filter(|z| *z <= pos.z + mid)
                .max();
        });

        // Apply friction

        // Find friction due to surface/medium
        let (surf_fric, air_fric): (Fp<12>, Fp<12>) = if player.swimming.is_some() {
            (Fp::zero(), Fp::from_f32(3.0))
        } else if let Some(surf) = player.on_ground {
            if surf.is(SurfaceKind::Slippery) {
                (Fp::from_f32(1.0), Fp::zero())
            } else {
                (Fp::from_f32(6.0), Fp::zero())
            }
        } else if let Some(surf) = player.on_slope {
            if surf.is(SurfaceKind::Slippery) {
                (Fp::from_f32(1.0), Fp::zero())
            } else {
                (Fp::from_f32(3.0), Fp::zero())
            }
        } else if matches!(player.action, Some(Action::WallSlide)) {
            (Fp::zero(), Fp::from_f32(6.0))
        } else {
            (Fp::from_f32(1.5), Fp::zero())
        };
        // Combine with friction due to player action
        let surf_fric = match player.action {
            // Wall shimmy
            _ if player.on_wall.is_some() && player.on_ground.is_some() => {
                Fp::from_f32(6.0) * surf_fric
            }
            _ if player.is_sliding() => Fp::from_f32(0.5) * surf_fric,
            _ if player.crouching => Fp::from_f32(0.5) * surf_fric,
            _ => surf_fric,
        };
        // To avoid precision issues, snap small velocities to zero
        if player.vel.xy().magnitude_squared() < Fp::from_f32(0.1) && player.move_dir.is_none() {
            player.vel = Vec2::zero().with_z(player.vel.z);
        } else if surf_fric > Fp::zero() {
            let scale = Fp::one() / (Fp::one() + dt * surf_fric.conv());
            player.vel *= Vec2::broadcast(scale).with_z(Fp::one());
        }
        if air_fric > Fp::zero() {
            let scale = Fp::one() / (Fp::one() + dt * air_fric.conv());
            player.vel *= scale;
        }

        // Reset actions

        if player.on_ground.is_some() {
            player.last_jump_timer = match player.action {
                Some(Action::Jump(i)) => Some((i, Fp::zero())),
                Some(_) => None,
                None => player.last_jump_timer.map(|(id, t)| (id, t + dt)),
            };
        }

        player.action = match player.action {
            // Goto actions override everything
            Some(Action::Goto(tick, kind)) => Some(Action::Goto(tick + dt, kind)),

            // Special-case swimming actions
            Some(Action::PowerSwim(tick))
                if player.swimming.is_some() && tick < Fp::from_f32(0.7) =>
            {
                Some(Action::PowerSwim(tick + dt))
            }
            Some(Action::PowerSwim(_)) => None,
            // Exit any non-swimming actions when in the water
            Some(_) if player.swimming.is_some() => None,

            Some(
                Action::Jump(_)
                | Action::FlipJump
                | Action::BackFlip
                | Action::LongJump
                | Action::WallJump,
            ) if player.on_ground.is_some() => None,
            Some(Action::Dive | Action::Slide)
                if player.on_ground.is_some()
                    && player.vel.magnitude_squared() < Fp::from_f32(0.3.powi(2)) =>
            {
                None
            }
            Some(Action::WallSlide)
                if player.on_ground.is_some()
                    || player.on_wall.is_none()
                    || player.vel.z >= Fp::zero() =>
            {
                None
            }
            Some(Action::GroundPound(_)) if player.on_ground.is_some() => None,
            Some(Action::GroundPound(tick)) => Some(Action::GroundPound(tick + dt)),
            action => action,
        };

        // Apply wall sliding
        if player.on_ground.is_none()
            && player.on_wall.is_some()
            && player.vel.z < Fp::from_f32(-0.5)
            && matches!(
                player.action,
                None | Some(
                    Action::Jump(_) | Action::BackFlip | Action::LongJump | Action::WallJump
                )
            )
        {
            player.action = Some(Action::WallSlide);
        }

        // Lerp orientation
        player.turn_rate = Lerp::lerp_unclamped(
            player.turn_rate,
            if matches!(player.action, Some(Action::Goto(_, _))) {
                Fp::zero()
            } else {
                let tgt_ori = if let Some(wall_norm) = player.on_wall
                    && (matches!(player.action, Some(Action::WallSlide))
                        || player.on_ground.is_some())
                {
                    Fp::from_f32(wall_norm.x.to_f32().atan2(wall_norm.y.to_f32()))
                } else if player.vel.xy().magnitude_squared() > Fp::from_f32(0.1)
                    && player.swimming.is_none()
                {
                    if player.action.is_none() {
                        player.move_dir.map_or(player.ori.x, |md| {
                            Fp::from_f32(md.x.to_f32().atan2(md.y.to_f32()))
                        })
                    } else {
                        Fp::from_f32(player.vel.x.to_f32().atan2(player.vel.y.to_f32()))
                    }
                } else {
                    player.ori.x
                };
                let tgt_ori = if (tgt_ori - player.ori.x).abs() < Fp::from_f32(TAU * 0.5) {
                    tgt_ori
                } else if tgt_ori > player.ori.x {
                    tgt_ori - Fp::from_f32(TAU)
                } else {
                    tgt_ori + Fp::from_f32(TAU)
                };

                let lerp_rate = if player.action == Some(Action::BackFlip) {
                    Fp::zero()
                } else if player.on_ground.is_some() {
                    (Fp::from_f32(-0.5) + (tgt_ori - player.ori.x).abs() * Fp::from_f32(1.0))
                        // (Fp::<8>::from_f32(2.0) - player.vel.xy().magnitude().shr(3))
                        .clamp(Fp::from_f32(0.25), Fp::one())
                } else {
                    Fp::<8>::from_f32(1.5)
                };

                player.ori.x = Lerp::lerp_unclamped(
                    player.ori.x,
                    tgt_ori,
                    lerp_rate / (Fp::from_f32(1.0) + (tgt_ori - player.ori.x).abs()),
                );
                if player.ori.x > Fp::from_f32(TAU) {
                    player.ori.x -= Fp::from_f32(TAU)
                }
                if player.ori.x < Fp::zero() {
                    player.ori.x += Fp::from_f32(TAU)
                }

                if player.on_ground.is_some() {
                    (tgt_ori - player.ori.x) * Fp::from_f32(0.5)
                } else {
                    Fp::zero()
                }
            },
            Fp::<8>::from_f32(0.3),
        );

        {
            use vek::num_traits::Float;
            player.ori_dir = Vec2::new(player.ori.x.sin(), player.ori.x.cos());
        }
    }
}

#[instruction_set(arm::t32)]
pub fn animate(scene: &mut Scene, dt: Fp) {
    let join = scene.entities.join((
        &mut *scene.player_store,
        &*scene.pos_store,
        &mut scene.figure_store,
    ));

    for (player, pos, figure) in join {
        figure.shadow = player.floor_z.map(|z| pos.xy().with_z(z));

        // Set up model transform
        figure.transform = Transform {
            mat: vek::row_major::Mat3::identity()
                .rotated_x(if player.swimming.is_some() {
                    player.ori.y
                } else if player.is_sliding() {
                    player.vel.z * Fp::from_f32(0.1)
                } else if player.action == Some(Action::FlipJump) {
                    let half_tau = Fp::from_f32(TAU * 0.5);
                    player.vel.z.clamp(-half_tau, half_tau) + half_tau
                } else if player.action == Some(Action::BackFlip) {
                    let tau = Fp::from_f32(TAU);
                    (Fp::from_f32(2.5) - player.vel.z).clamp(-tau, tau) + tau
                } else if player.action == Some(Action::Jump(2)) {
                    let half_tau = Fp::from_f32(TAU * 0.5);
                    player.vel.z.clamp(-half_tau, half_tau) + half_tau
                } else if let Some(Action::GroundPound(tick)) = player.action {
                    let tau = Fp::from_f32(TAU);
                    -(tick * Fp::from_f32(20.0)).min(tau)
                } else if player.on_ground.is_some() && player.action.is_none() {
                    // Fp::zero()
                    -player.vel.magnitude_squared() * Fp::from_f32(0.02)
                } else {
                    Fp::zero()
                })
                .rotated_y(
                    player
                        .turn_rate
                        .clamp(Fp::from_f32(-0.3), Fp::from_f32(0.3)),
                )
                .rotated_z(
                    if let Some(Action::Goto(tick, GotoKind::Star)) = player.action {
                        let tau = Fp::from_f32(TAU);
                        -player.ori.x + (tick * Fp::from_f32(12.0)).clamp(Fp::zero(), tau)
                    } else {
                        -player.ori.x
                    },
                ),
            offs: **pos,
        };
        // Magic!
        figure.rescale = Fp::from_f32(0.065);

        let anim_dt = match player.action {
            Some(Action::Jump(2) | Action::BackFlip) => Fp::zero(),
            Some(Action::Jump(_) | Action::FlipJump) => dt,
            _ => {
                use vek::num_traits::Float;
                dt * Ord::max(
                    player.vel.xy().magnitude_squared().sqrt() * Fp::from_f32(0.55),
                    Fp::from_f32(1.0),
                )
            }
        };
        player.anim_time += anim_dt;
        player.time_since_footstep += anim_dt;

        let is_moving = player.vel.magnitude_squared() > Fp::from_f32(0.01);
        let is_standing = player.on_ground.is_some() && !player.crouching && !is_moving;

        if player.is_sliding() && player.on_slope.or(player.on_ground).is_some() {
            let dust_pos = player.old_pos + (**pos - player.old_pos) * rand()
                - player.ori_dir.with_z(Fp::zero()) * Fp::from_f32(0.25);
            let _ = scene.particles.create_dust(
                dust_pos,
                scene.time,
                Fp::from_f32(0.2),
                Fp::from_f32(0.15),
            );
        }

        let model = figure::load(figure.model_id);
        let (anim, frame) = match player.action {
            Some(Action::Jump(0)) => (model.anims[2], 0),
            Some(Action::Jump(1)) if player.vel.z < Fp::zero() => (model.anims[10], 0),
            Some(Action::Jump(1)) => (model.anims[7], 0),
            Some(Action::Jump(_)) if player.vel.z > Fp::from_f32(2.5) => (model.anims[7], 0),
            Some(Action::Jump(_)) if player.vel.z > Fp::from_f32(-2.5) => (model.anims[6], 0),
            Some(Action::Jump(_)) => (model.anims[8], 0),
            Some(Action::LongJump) => (model.anims[4], 0),
            Some(Action::WallJump) => (model.anims[10], 0),
            Some(Action::Dive) => (model.anims[5], 0),
            Some(Action::Slide) => (model.anims[11], 0),
            Some(Action::FlipJump) => (model.anims[6], 0),
            Some(Action::BackFlip) if player.vel.z > Fp::from_f32(2.0) => (model.anims[6], 0),
            Some(Action::BackFlip) => (model.anims[8], 0),
            Some(Action::WallSlide) => {
                if false {
                    let dust_offset = (-player.ori_dir * Fp::from_f32(0.15)).with_z(Fp::zero());
                    let _ = scene.particles.create_dust(
                        **pos + dust_offset,
                        scene.time,
                        Fp::from_f32(0.5),
                        Fp::from_f32(0.15),
                    );
                }
                (model.anims[9], 0)
            }
            Some(Action::GroundPound(tick)) if tick < GROUND_POUND_FREEZE => (model.anims[6], 0),
            Some(Action::GroundPound(_)) => (model.anims[11], 0),
            Some(Action::Goto(tick, GotoKind::Door)) if tick < Fp::from_f32(0.3) => {
                (model.anims[13], 0)
            }
            Some(Action::Goto(tick, GotoKind::Door)) if tick < Fp::from_f32(0.8) => {
                (model.anims[13], 1)
            }
            Some(Action::Goto(tick, GotoKind::Door)) if tick < Fp::from_f32(1.2) => {
                (model.anims[1], 0)
            }
            Some(Action::Goto(tick, GotoKind::Door)) if tick < Fp::from_f32(1.35) => {
                (model.anims[1], 1)
            }
            Some(Action::Goto(tick, GotoKind::Door)) if tick < Fp::from_f32(1.5) => {
                (model.anims[1], 2)
            }
            Some(Action::Goto(tick, GotoKind::Door)) => (model.anims[1], 1),
            Some(Action::Goto(tick, GotoKind::Death)) => (model.anims[14], 0),
            Some(Action::Goto(tick, GotoKind::Star)) => {
                (model.anims[15], (tick * Fp::from_f32(3.5)).int().min(3))
            }
            None if player.on_ground.is_some() => {
                if player.crouching {
                    if is_moving {
                        let _ = scene.particles.create_dust(
                            **pos - player.ori_dir.with_z(Fp::zero()) * Fp::from_f32(0.15),
                            scene.time,
                            Fp::from_f32(0.2),
                            Fp::from_f32(0.15),
                        );
                    }
                    (model.anims[3], 0)
                } else if is_standing {
                    if player.on_wall.is_some() {
                        (model.anims[19], 0)
                    } else {
                        (
                            model.anims[0],
                            (player.anim_time * Fp::from_f32(1.5)).int() % 4,
                        )
                    }
                } else {
                    if player
                        .move_dir
                        .map_or(false, |md| md.dot(player.vel.xy()) < Fp::zero())
                        && false
                    {
                        (model.anims[12], 0)
                    } else {
                        // Wall shimmy
                        if let Some(wall_dir) = player.on_wall {
                            (
                                if wall_dir.cross(Vec3::unit_z()).dot(player.vel) > Fp::zero() {
                                    model.anims[20]
                                } else {
                                    model.anims[21]
                                },
                                (player.anim_time * Fp::from_f32(4.5)).int() % 2,
                            )
                        } else {
                            let frame =
                                ((player.anim_time * Fp::from_f32(7.0)).int() % 4 - 2).abs();
                            if player.time_since_footstep > Fp::from_f32(0.27) {
                                if let Some(sound) =
                                    figure.model_id.map_action_sfx(ActionSfx::Footstep)
                                {
                                    unsafe {
                                        Audio::global().play_sfx(sound);
                                    }
                                }
                                player.time_since_footstep = Fp::zero();
                            }
                            if false && player.time_since_footstep < Fp::from_f32(0.1) {
                                let dust_offset = (player.ori_dir.yx()
                                    * Vec2::new(0.07, -0.07).map(Fp::from_f32))
                                .with_z(Fp::zero());
                                let dust_offset = if (1..=2).contains(&frame) {
                                    dust_offset
                                } else {
                                    -dust_offset
                                };
                                let _ = scene.particles.create_dust(
                                    **pos + dust_offset,
                                    scene.time,
                                    Fp::from_f32(0.5),
                                    Fp::from_f32(0.1),
                                );
                            }

                            (model.anims[1], frame)
                        }
                    }
                }
            }
            Some(Action::PowerSwim(tick)) => {
                (model.anims[17], (tick * Fp::from_f32(3.0)).int().min(1))
            }
            None if player.swimming.is_some() => {
                if player.vel.magnitude_squared() < Fp::from_f32(0.1.powi(2)) {
                    (model.anims[16], 0)
                } else {
                    (
                        model.anims[18],
                        (player.anim_time * Fp::from_f32(2.5)).int() % 2,
                    )
                }
            }
            None => (model.anims[10], 0),
        };
        let blend = match player.action {
            None if is_standing => Fp::from_f32(0.01f32.powf(dt.to_f32())),
            None if player.swimming.is_some() => Fp::from_f32(0.05f32.powf(dt.to_f32())),
            _ => Fp::from_f32(0.000001f32.powf(dt.to_f32())),
        };
        let point_range = model.keyframes[anim.0 as usize + frame as usize];
        let points_to_animate = model.points.len() / (model.keyframes.len() + 1);

        // Make sure we have space for animating points
        let points = if let Some(points) = &mut figure.points
            && points.len() == points_to_animate
        {
            points
        } else {
            figure.points.insert(
                model.points[point_range.0 as usize..][..points_to_animate]
                    .to_vec()
                    .into_boxed_slice(),
            )
        };

        in_iwram(|| {
            for i in 0..points_to_animate {
                let new_point = model.points[point_range.0 as usize + i];
                points[i] = ModelPoint::from_fixed(
                    new_point.pos_fixed() + (points[i].pos_fixed() - new_point.pos_fixed()) * blend,
                );
            }
        });
    }
}

#[inline(never)]
#[instruction_set(arm::t32)]
pub fn handle_input(scene: &mut Scene, dt: Fp, keys: KeyInput, keys_change: KeyInput) {
    let join = scene.entities.join((
        &mut *scene.player_store,
        &mut *scene.pos_store,
        &scene.figure_store,
    ));

    for (player, pos, figure) in join {
        // Reorient camera
        if keys_change.b() {
            use vek::num_traits::Float;
            scene.camera.pos =
                (pos.xy() + player.ori_dir * Fp::from_f32(-1.0)).with_z(scene.camera.pos.z);
        }

        // If going through a door, forced movement
        if let Some(Action::Goto(tick, GotoKind::Door)) = player.action {
            if tick > Fp::from_f32(0.8) {
                use vek::num_traits::Float;
                player.vel = player.ori_dir.with_z(Fp::zero());
            }
            return;
        }

        let vel_xy_sq = player.vel.xy().magnitude_squared();
        // Jumping
        if keys_change.a() && player.on_ground.is_some() && player.action.is_none() {
            player.action = if player.crouching {
                if vel_xy_sq > Fp::from_f32(0.1) {
                    player.vel = (player.vel.xy().normalized() * Fp::from_f32(8.0))
                        .with_z(Fp::from_f32(2.5));
                    if let Some(sound) = figure.model_id.map_action_sfx(ActionSfx::LongJump) {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                    Some(Action::LongJump)
                } else {
                    use vek::num_traits::Float;

                    player.vel = (player.ori_dir * Fp::from_f32(-1.5)).with_z(Fp::from_f32(6.5));
                    player.anim_time = Fp::zero();
                    if let Some(sound) = figure.model_id.map_action_sfx(ActionSfx::BackFlip) {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                    Some(Action::BackFlip)
                }
            } else {
                // Double and triple jumps
                let jump_id = if let Some((id, timer)) = player.last_jump_timer
                    && timer < Fp::from_f32(0.4)
                {
                    // Are we moving fast enough to triple jump?
                    if vel_xy_sq > Fp::from_f32(2.5) {
                        (id + 1) % 3
                    } else {
                        (id + 1) % 2
                    }
                } else {
                    player.last_jump_timer = None;
                    0
                };
                let z_vel = match jump_id {
                    0 => Fp::from_f32(3.5),
                    1 => Fp::from_f32(4.0),
                    _ => Fp::from_f32(5.5),
                };
                player.vel.z = z_vel;
                player.anim_time = Fp::zero();

                if let Some(sound) = figure.model_id.map_action_sfx(ActionSfx::Jump(jump_id)) {
                    unsafe {
                        Audio::global().play_sfx(sound);
                    }
                }

                Some(Action::Jump(jump_id))
            };
        } else if keys.a()
            && matches!(player.action, Some(Action::Jump(_)))
            && player.vel.z > Fp::zero()
        {
            player.vel.z += Fp::from_f32(4.5) * dt;
        }

        // Jump out of slide
        if keys_change.a()
            && player.on_ground.or(player.on_slope).is_some()
            && matches!(player.action, Some(Action::Slide))
        {
            player.vel.z = Fp::from_f32(3.5);
            player.anim_time = Fp::zero();

            if let Some(sound) = figure.model_id.map_action_sfx(ActionSfx::Jump(0)) {
                unsafe {
                    Audio::global().play_sfx(sound);
                }
            }
            player.action = Some(Action::Jump(0));
        }

        // Wall jumping
        if let Some(wall_norm) = player.on_wall
            && keys_change.a()
            && player.action == Some(Action::WallSlide)
        {
            let wall_dir = wall_norm.xy().normalized();
            player.vel += player.move_dir.map_or(wall_dir, |md| {
                (md.reflected(wall_dir) + wall_dir).map(|e| e / 2)
            }) * Fp::from_f32(5.0);
            player.vel.z = Fp::from_f32(5.0);
            if let Some(sound) = figure.model_id.map_action_sfx(ActionSfx::WallJump) {
                unsafe {
                    Audio::global().play_sfx(sound);
                }
            }
            player.action = Some(Action::WallJump);
        }

        if (keys_change.l() || keys_change.a())
            && matches!(player.on_ground, Some(surf) if !surf.is(SurfaceKind::Slide))
            && matches!(player.action, Some(Action::Dive))
        {
            // Cancel dive
            player.action = Some(Action::FlipJump);
            player.anim_time = Fp::zero();
            player.vel.z = Fp::from_f32(3.0);
        } else if keys_change.l()
            && matches!(
                player.action,
                None | Some(Action::Jump(_) | Action::WallJump)
            )
            && player.swimming.is_none()
            && vel_xy_sq > Fp::from_f32(0.5)
        {
            // Diving
            player.action = Some(Action::Dive);
            player.vel = (player.vel.xy().normalized() * Fp::from_f32(6.5))
                .with_z(player.vel.z.max(Fp::from_f32(3.25)));

            if let Some(sound) = figure.model_id.map_action_sfx(ActionSfx::Dive) {
                unsafe {
                    Audio::global().play_sfx(sound);
                }
            }
        }

        if keys_change.r()
            && player.on_ground.is_none()
            && matches!(
                player.action,
                None | Some(Action::Jump(_) | Action::BackFlip | Action::WallJump)
            )
        {
            player.vel = Vec3::zero();
            player.action = Some(Action::GroundPound(Fp::zero()));
        }

        player.crouching = player.on_ground.is_some() && keys.r();

        let old_move_dir = player.move_dir;
        player.move_dir = None;

        let any_direction = keys.up() || keys.down() || keys.left() || keys.right();
        if any_direction && !player.crouching && player.swimming.is_none() {
            let dir_x = (
                (scene.camera.ori.x.to_f32() - TAU * 0.25).sin(),
                -(scene.camera.ori.x.to_f32() - TAU * 0.25).cos(),
            );
            let dir_y = (
                scene.camera.ori.x.to_f32().sin(),
                -scene.camera.ori.x.to_f32().cos(),
            );
            let amount_x = Fp::from_f32(keys.left() as i32 as f32 - keys.right() as i32 as f32);
            let amount_y = Fp::from_f32(keys.down() as i32 as f32 - keys.up() as i32 as f32);

            let move_dir = Vec2::new(
                Fp::from_f32(dir_y.0) * amount_y + Fp::from_f32(dir_x.0) * amount_x,
                Fp::from_f32(dir_y.1) * amount_y + Fp::from_f32(dir_x.1) * amount_x,
            );
            let move_dir = if move_dir.magnitude_squared() == Fp::zero() {
                Vec2::zero()
            } else {
                move_dir.normalized()
            };
            player.move_dir = Some(move_dir);

            let is_slippery =
                matches!(player.on_ground, Some(surface) if surface.is(SurfaceKind::Slippery));
            let force = match player.action {
                // Swimming handled elsewhere
                Some(Action::PowerSwim(_)) => Fp::zero(),

                Some(Action::Jump(_) | Action::FlipJump | Action::BackFlip) => Fp::from_f32(3.5),
                Some(Action::LongJump) => Fp::from_f32(6.0),
                Some(Action::WallJump) => Fp::from_f32(2.0),
                Some(Action::Dive | Action::Slide)
                    if player.on_ground.or(player.on_slope).is_some() =>
                {
                    // Only allow movement side to side
                    let side = move_dir.yx() * Vec2::new(-Fp::one(), Fp::one());
                    Fp::from_f32(0.5)
                        + (side.dot(player.vel.xy()).abs() * Fp::from_f32(1.5))
                            .min(Fp::from_f32(4.0))
                }
                Some(Action::Dive | Action::Slide) => Fp::from_f32(4.0),
                Some(Action::WallSlide) => Fp::from_f32(10.0),
                Some(Action::GroundPound(_)) => Fp::zero(),
                Some(Action::Goto(_, _)) => Fp::zero(),
                None => {
                    if is_slippery {
                        Fp::from_f32(3.5)
                    } else {
                        Fp::from_f32(14.0)
                    }
                }
                None => Fp::from_f32(10.0),
            };

            player.vel += (move_dir * force * dt).with_z(Fp::zero());
        }

        if let Some(on_surface) = player.swimming {
            if keys.left() {
                player.ori.x -= Fp::from_f32(2.0) * dt;
            }
            if keys.right() {
                player.ori.x += Fp::from_f32(2.0) * dt;
            }
            if keys.up() {
                player.ori.y -= Fp::from_f32(1.0) * dt;
            }
            if keys.down() {
                player.ori.y += Fp::from_f32(1.0) * dt;
            }
            player.ori.y = (player.ori.y * Fp::from_f32(0.8.powf(dt.to_f32())))
                .clamp(Fp::from_f32(TAU * -0.25), Fp::from_f32(TAU * 0.25));

            let dir_hor = Vec2::new(
                -(-player.ori.x).to_f32().sin(),
                (-player.ori.x).to_f32().cos(),
            )
            .map(Fp::from_f32);
            let dir = (dir_hor * Fp::from_f32(player.ori.y.to_f32().cos()))
                .with_z(Fp::from_f32(player.ori.y.to_f32().sin()));

            // If the player kicks within a specific interval, they get an early boost
            const BOOST_RANGE: core::ops::Range<Fp> = Fp::from_f32(0.6)..Fp::from_f32(0.7);

            // Jump out of water
            if keys_change.a() && on_surface && keys.down() {
                player.vel.z = Fp::from_f32(3.0);
                player.anim_time = Fp::zero();
                if let Some(sound) = figure.model_id.map_action_sfx(ActionSfx::Jump(0)) {
                    unsafe {
                        Audio::global().play_sfx(sound);
                    }
                }
                player.action = Some(Action::Jump(0));
            // Power swimming
            } else if keys_change.a()
                && (player.action.is_none()
                    || matches!(player.action, Some(Action::PowerSwim(tick)) if BOOST_RANGE.contains(&tick)))
            {
                player.action = Some(Action::PowerSwim(Fp::zero()));
            }

            if matches!(player.action, Some(Action::PowerSwim(_))) {
                player.vel += dir * Fp::from_f32(5.5) * dt;
            } else if keys.a() {
                player.vel += dir * Fp::from_f32(3.0) * dt;
            }
        }
    }
}
