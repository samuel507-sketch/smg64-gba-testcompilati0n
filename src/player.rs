//! Code that manages the state of the player.

use super::*;
use core::cmp::Ordering;

/// Represents a game transition between two places or stages.
#[derive(Copy, Clone, PartialEq)]
pub enum GotoKind {
    /// A transition caused by the player dying (jumping back to the castle).
    Death,
    /// A transition caused by moving through a door with a particular orientation.
    Door(F32),
    /// A transition caused by collecting a star.
    Star,
}

/// Represents an action that may be performed by the player.
///
/// Most of these are obvious. Non-obvious entries are labelled.
#[derive(Copy, Clone, PartialEq)]
pub enum Action {
    /// A regular jump. The number denotes the triple jump sequence (i.e: 0 -> 1 -> 2 -> 0 -> ...)
    Jump(u8),
    LongJump,
    WallJump,
    KickJump,
    Dive,
    Slide,
    SlideKick,
    // (orientation)
    FlipJump(F32),
    SideJump,
    BackFlip,
    WallSlide,
    Monkeybars,
    // (on_ground, timeout)
    GroundPound(bool, F32),
    Punch(F32),
    PowerSwim(F32),
    Crawling,
    Hurt,
    /// Inactive states occur when the player is in some sort of transition mode.
    ///
    /// For example, after jumping through a painting the player will be `Inactive` until the scene transition occurs.
    Inactive,
    // ((ledge_pos, ledge_dir))
    LedgeGrab((Vec3<F32>, Vec2<F32>)),
    // (pole_entity, at_top)
    PoleGrab(Id<Entity>, bool),
}

// Keyframe times for the ground pound
pub const GROUND_POUND_FREEZE: F32 = F32::from_f32(0.45);
pub const GROUND_POUND_FINISH: F32 = F32::from_f32(0.45);

/// Represents a kind of barrier that the player might be colliding with.
#[derive(Copy, Clone)]
pub enum Barrier {
    Floor,
    Slope,
    Wall,
    Ceiling,
}

/// The state of the player
#[derive(Clone)]
pub struct Player {
    // Stateful things
    pub action: Option<Action>,
    pub anim_time: F32,
    pub time_since_footstep: F32,
    pub last_jump_timer: Option<(u8, F32)>,
    pub health: u8,

    // Outputs
    /// The z position of the closest floor below the player.
    pub floor_z: Option<F32>,
    /// If the player is on the ground, is `Some((surface, normal))`.
    pub on_ground: Option<(Surface, Vec3<F32>)>,
    /// If the player is on a slope, is `Some((surface, normal))`.
    pub on_slope: Option<(Surface, Vec3<F32>)>,
    /// If the player is touching a wall, is `Some(normal)`.
    pub on_wall: Option<Vec3<F32>>,
    /// If the player is touching a ceiling, is `Some(surface)`.
    pub on_ceiling: Option<Surface>,
    /// The player's position from the previous frame.
    pub old_pos: Vec3<F32>,
    /// The current movement direction of the player, if any.
    pub move_dir: Option<Vec2<F32>>,
    /// The player's current facing direction.
    pub ori_dir: Vec2<F32>,
    /// Whether the player is currently in a crouch-like action.
    pub crouching: bool,
    /// Whether the player is currently doing monkey-bars on a ceiling.
    pub grabbing_ceiling: bool,
    /// If the player is current swimming, will be `Some(on_surface)`.
    pub swimming: Option<bool>,
    /// The rate at which the player is currently turning a corner. Used to 'tilt' the player when turning.
    pub turn_rate: F32,
    /// The orientation that the player wants to eventually turn toward.
    pub wanted_ori: Option<F32>,
    /// The amount of tilt the player is currentl performing.
    pub tilt_ori: F32,
    /// How long the player has been underwater.
    pub breath_timer: Option<F32>,
    /// Whether the player's movement is currently being forced by some action where input is not permitted (like walking
    /// through a door). `Some((timer, goto))`.
    pub forced: Option<(F32, GotoKind)>,
}

impl Player {
    pub fn new() -> Self {
        Self {
            action: None,
            anim_time: F32::zero(),
            time_since_footstep: F32::zero(),
            last_jump_timer: None,
            health: 8,
            floor_z: None,
            on_ground: None,
            on_slope: None,
            on_wall: None,
            on_ceiling: None,
            old_pos: Vec3::zero(),
            move_dir: None,
            ori_dir: Vec2::unit_y(),
            crouching: false,
            grabbing_ceiling: false,
            swimming: None,
            turn_rate: F32::zero(),
            wanted_ori: None,
            tilt_ori: F32::zero(),
            breath_timer: None,
            forced: None,
        }
    }

    #[inline]
    pub fn is_sliding(&self) -> bool {
        matches!(
            self.action,
            Some(Action::Dive | Action::Slide | Action::SlideKick)
        )
    }

    #[inline]
    pub fn is_turning(&self, vel: &Vel) -> bool {
        self.on_ground.is_some()
            && self
                .move_dir
                .map_or(false, |md| vel.xy().dot(md.map(F32::conv)) < F32_12::zero())
            && self.on_wall.is_none()
    }
}

/// The vertical midpoint of the player.
pub const PLAYER_MID: F32 = F32::from_f32(0.3);
/// The height of the player.
pub const PLAYER_TOP: F32 = F32::from_f32(0.5);

/// Perform collision resolution against the given surface.
// #[inline(never)]
// #[cfg_attr(platform = "gba", link_section = ".fast_text")]
// #[cfg_attr(platform = "gba", instruction_set(arm::a32))]
fn resolve_tri_collision(
    tri: ([Vec3<F32>; 3], [bool; 3], Vec3<F32>, Surface),
    p0: Vec3<F32>,
    p1: Vec3<F32>,
    terminal_vel: Option<F32_12>,
    was_on_surface: bool,
    model_id: FigureModelId,
    pos: &mut Pos,
    vel: &mut Vel,
    player: &mut Player,
    particles: &mut crate::scene::ParticleMgr,
    floor_snap: &mut Option<Vec3<F32>>,
    // (ledge_pos, ledge_axis)
    closest_ledge: &mut Option<(Vec3<F32>, Vec3<F32>)>,
    platform_supports_player: &mut bool,
    is_forced: bool,
) -> bool {
    let (tri_pos, ledges, norm, surface) = tri;

    // Doorways are passed through if movement is forced (i.e: a cutscene)
    if is_forced && surface.is(SurfaceKind::Doorway) {
        return false;
    }

    const FLOOR_THRESHOLD: f32 = 0.8;
    const WALL_THRESHOLD: f32 = 0.2;
    let (barrier, min_snap, max_snap) = if norm.z < F32::from_f32(-WALL_THRESHOLD) {
        // When doing monkey bars, the player snaps to the ceiling
        let ceiling_min_snap = if let Some(Action::Monkeybars) = player.action
            && surface.is(SurfaceKind::Monkeybars)
        {
            F32::from_f32(-0.1)
        } else {
            F32::zero()
        };
        (Barrier::Ceiling, ceiling_min_snap, F32::zero())
    } else if norm.z < F32::from_f32(WALL_THRESHOLD) {
        (Barrier::Wall, F32::zero(), F32::zero())
    } else if (surface.is(SurfaceKind::Slide) || norm.z < F32::from_f32(FLOOR_THRESHOLD))
        && !surface.is(SurfaceKind::Floor)
    {
        (Barrier::Slope, F32::zero(), F32::zero())
    } else {
        // Unlike other barriers, the player can 'snap' to a floor that a little way below them, to prevent
        // repeated falling when walking down slopes.
        // TODO: Find a dt-independent solution to this instead
        let (min_snap, max_snap) = if was_on_surface && vel.z <= F32_12::zero() {
            (F32::from_f32(-0.25), F32::from_f32(0.1))
        } else {
            (F32::zero(), F32::zero())
        };
        (Barrier::Floor, min_snap, max_snap)
    };

    // Update the shadow if the triangle is vertically closer
    let hit_z = phys::tri_z_at(pos.xy(), tri_pos, norm);
    if hit_z
        .filter(|hz| *hz <= pos.z + PLAYER_MID)
        .map_or(false, |hz| player.floor_z.map_or(true, |f_z| hz > f_z))
    {
        player.floor_z = hit_z;
    }

    // The offset applied to the snapping distance, giving the player dimensionality.
    // We use the surface normal to lerp between a smaller and larger radius, resulting in the player having an
    // 'oval' shape, for the sake of collision resolution.
    let snap_offset = Lerp::lerp(PLAYER_MID / 2, PLAYER_MID, norm.z.abs());

    // Detect ledges
    for i in (0..3).filter(|i| ledges[*i]) {
        let edge_pairs = [
            [tri_pos[0], tri_pos[1]],
            [tri_pos[1], tri_pos[2]],
            [tri_pos[2], tri_pos[0]],
        ];
        let edge = edge_pairs[i];

        let top_pos = **pos + Vec3::unit_z() * PLAYER_TOP;

        let line = LineSegment3 {
            start: edge[0],
            end: edge[1],
        };
        let ledge = line.projected_point(top_pos);
        let diff_z = ledge.z - top_pos.z;

        if diff_z.abs() > F32::from_f32(0.25) {
            continue;
        }

        let line2d = LineSegment2 {
            start: edge[0].xy(),
            end: edge[1].xy(),
        };
        let ledge2d = line.projected_point(top_pos);
        let pos_2d = line2d.projected_point(top_pos.xy());

        if (pos_2d - top_pos.xy()).magnitude_squared() > F32::from_f32(0.2f32.powi(2)) {
            continue;
        }

        let grab_pos = top_pos
            + if matches!(player.action, Some(Action::LedgeGrab(_)))
                && let Some(move_dir) = player.move_dir
            {
                move_dir.with_z(F32::zero()) * F32::from_f32(0.25)
            } else {
                Vec3::zero()
            };
        if closest_ledge.map_or(true, |(prev_pos, _)| {
            pos_2d.distance_squared(grab_pos.xy()) < prev_pos.xy().distance_squared(grab_pos.xy())
        }) {
            *closest_ledge = Some((pos_2d.with_z(ledge.z), edge[1] - edge[0]));
        }
    }

    if let Some((snap_old, snap_new)) = phys::tri_collision_on(
        p0,
        p1,
        tri_pos,
        norm,
        // For floors, we project the frustum *upwards* instead of sideways to prevent missed collision on hill peaks
        // TODO: Is this a good idea?
        if matches!(barrier, Barrier::Floor | Barrier::Slope) {
            Vec3::unit_z()
        } else {
            norm
        },
        // Only collide with the triangle if we were in front of it previously and are now behind it
        |so, sn| sn + snap_offset >= min_snap && so <= max_snap,
    ) {
        // Offset the new snap position by the collider width
        let snap_new = snap_new + snap_offset;

        let snap_displacement = norm * snap_new;
        // This is a bit hacky. We track the 'most vertically positive' offset to a floor so that we don't end up
        // trying to snap *down* to a floor that's beneath our current floor. Not particularly neat code.
        if matches!(barrier, Barrier::Floor | Barrier::Slope) {
            if floor_snap.map_or(true, |fs| snap_displacement.z > fs.z) {
                *floor_snap = Some(snap_displacement);
            }
        } else if !(matches!(barrier, Barrier::Ceiling)
            && matches!(player.action, Some(Action::LedgeGrab(_))))
        {
            **pos += snap_displacement;
        }
        match barrier {
            // Swimming is special-cased: all barriers behave like ceilings
            _ if player.swimming.is_some() => {
                // Arrest velocity relative to barrier
                vel.0 -= {
                    let norm = norm.map(F32::conv);
                    norm * norm.dot(vel.0).max(F32_12::zero())
                };
            }
            // Floors arrest vertical velocity but maintain horizontal velocity
            Barrier::Floor => {
                // Fall damage
                if let Some(terminal_vel) = terminal_vel
                    && vel.z <= terminal_vel
                {
                    player.health = player.health.saturating_sub(1);
                    if let Some(sound) = audio::map_action_sfx(model_id, ActionSfx::Hurt) {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                }

                if !was_on_surface && vel.z < F32_12::zero() {
                    let _ = particles.create_dust(**pos, F32::from_f32(0.5), F32::from_f32(0.2));
                }
                if vel.z <= F32_12::zero() {
                    if player.is_sliding() {
                        // Arrest velocity relative to barrier (ignoring z component to prevent breaking floor snapping)
                        vel.0 -= {
                            let norm = norm.map(F32::conv);
                            (norm * norm.dot(vel.0)).xy().with_z(F32_12::zero())
                        };
                    }
                    vel.z = F32_12::zero();

                    player.on_ground = Some((surface, norm));
                    *platform_supports_player = true;
                }
            }
            // Slopes cause the player to slide
            Barrier::Slope => {
                player.action = match player.action {
                    Some(Action::Dive) => Some(Action::Dive),
                    Some(Action::Slide) => Some(Action::Slide),
                    Some(Action::SlideKick) => Some(Action::SlideKick),
                    _ => {
                        if player.ori_dir.dot(norm.xy()) > F32::zero() {
                            Some(Action::Slide)
                        } else {
                            Some(Action::Dive)
                        }
                    }
                };
                // Arrest velocity relative to barrier
                vel.0 -= {
                    let norm = norm.map(F32::conv);
                    norm * norm.dot(vel.0)
                };
                player.on_slope = Some((surface, norm));
                *platform_supports_player = true;
            }
            // Walls and ceilings simply arrest velocity in the direction of the barrier
            Barrier::Wall => {
                if player.move_dir.map_or(false, |md| {
                    md.dot(-norm.xy()) > F32::from_f32(/*0.3*/ 0.0)
                }) {
                    player.on_wall = Some(norm);
                }
                // Arrest velocity relative to barrier
                let arrest = {
                    let norm = norm.map(F32::conv);
                    norm * norm.dot(vel.0).min(F32_12::zero())
                };
                // Bonk!
                if matches!(
                    player.action,
                    Some(Action::Dive | Action::LongJump | Action::SlideKick)
                ) && vel.xy().dot(-norm.xy().map(F32::conv)) > F32_12::from_f32(4.0)
                {
                    if let Some(sound) = audio::map_action_sfx(model_id, ActionSfx::Bonk) {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }

                    player.action = Some(Action::Hurt);
                    vel.0 = norm.map(F32::conv) * F32_12::from_f32(1.5)
                        + Vec3::unit_z() * F32_12::from_f32(1.0);
                    for i in 0..6 {
                        let x = Vec3::unit_z().cross(norm);
                        let y = x.cross(norm);

                        let sparkle_pos = **pos
                            + Vec2::new(x, y)
                                .map2(F32::from_int(i).sin_cos(), |dir, angle| dir * angle)
                                .sum()
                                * F32::from_f32(0.4);
                        let _ = particles.create_sparkle(
                            sparkle_pos,
                            F32::from_f32(0.5),
                            F32::from_f32(0.15),
                        );
                    }
                } else {
                    vel.0 -= arrest;
                }
            }
            Barrier::Ceiling => {
                player.on_ceiling = Some(surface);
                if matches!(player.action, Some(Action::Monkeybars)) {
                    vel.z = F32_12::zero();
                } else {
                    // Bonk!
                    vel.z = vel.z.min(F32_12::zero());
                }
            }
        }
        true
    } else {
        false
    }
}

/// Update the player for this frame.
#[inline]
pub fn tick(scene: &mut Scene, dt: F32) {
    let join = scene.entities.join((
        &mut *scene.player_store,
        &scene.figure_store,
        &mut *scene.pos_store,
        &mut scene.ori_store,
        &mut scene.vel_store,
    ));

    let mut events = ArrayVec::<_, 4>::new();

    for (player, figure, pos, ori, vel) in join {
        if matches!(player.action, Some(Action::Inactive)) {
            continue;
        }

        // Player body size
        let mid_offset = Vec3::unit_z() * PLAYER_MID;
        let waist_depth = scene.water_level.map(|wl| wl - PLAYER_MID);

        // Move position according to velocity
        if !matches!(player.action, Some(Action::GroundPound(false, tick)) if tick < GROUND_POUND_FREEZE)
        {
            let mut vel_offset = (**vel * dt.conv()).map(F32_12::conv);

            // When swimming, clamp position due to velocity change to below the water
            // TODO: This feels like a huge hack
            if let Some(wd) = waist_depth
                && player.swimming.is_some()
                && !matches!(player.action, Some(Action::Jump(_)))
            {
                vel_offset.z = vel_offset.z.min((wd - pos.z).max(F32::zero()));
            }

            player.old_pos = **pos;
            **pos += vel_offset;
        }

        // Set swimming state
        let was_swimming = player.swimming.is_some();
        player.swimming = waist_depth.and_then(|wd| {
            if pos.z == wd {
                Some(true)
            } else if pos.z < wd {
                Some(false)
            } else {
                None
            }
        });

        if !was_swimming && player.swimming.is_some() && vel.z < F32_12::from_f32(-2.0) {
            unsafe { Audio::global().play_sfx(SoundId::BigSplash) };
        }

        // Remove/restore health in water
        if let Some(waist_depth) = waist_depth {
            player.breath_timer = match (player.swimming, player.breath_timer) {
                (None, _) => None,

                (Some(true), Some(bt)) if player.health >= 8 => None,
                (Some(true), Some(bt)) if bt > F32::from_f32(0.5) => {
                    player.health += 1;
                    Some(F32::zero())
                }
                (Some(true), Some(bt)) => Some(bt + dt),
                (Some(true), None) => None,

                (Some(false), Some(bt)) if bt > F32::from_f32(5.0) => {
                    player.health = player.health.saturating_sub(1);
                    Some(F32::zero())
                }
                (Some(false), Some(bt)) => Some(bt + dt),
                (Some(false), None) => Some(F32::zero()),
            };
        }

        let (grav, terminal_vel) = if player.swimming.is_some() {
            (F32_12::zero(), None)
        } else if matches!(player.action, Some(Action::PoleGrab(_, _))) {
            (F32_12::zero(), None)
        } else {
            (F32_12::from_f32(10.0), Some(F32_12::from_f32(-10.0)))
        };

        // Apply gravity
        vel.z = vel.z - grav * dt;
        if let Some(terminal_vel) = terminal_vel
            && vel.z < terminal_vel
        {
            vel.z = terminal_vel;
        }

        // Collide with surfaces
        let was_on_surface = player.on_ground.is_some() || player.on_slope.is_some();
        player.on_ground = None;
        player.on_slope = None;
        player.on_wall = None;
        player.on_ceiling = None;
        player.floor_z = None;

        let mut floor_snap = None;
        let mut closest_ledge = None;
        in_default(|| {
            for tri in scene.stage.tris_at(pos.xy()) {
                let get_point = |p: ModelVert| scene.stage.points[p.point as usize].pos_fixed();
                let tri_data = (
                    [get_point(tri.a), get_point(tri.b), get_point(tri.c)],
                    tri.ledge_flags(),
                    tri.norm_fixed(),
                    tri.surface,
                );

                let p0 = player.old_pos + mid_offset;
                let p1 = **pos + mid_offset;
                let is_touch = resolve_tri_collision(
                    tri_data,
                    p0,
                    p1,
                    terminal_vel,
                    was_on_surface,
                    figure.model_id,
                    pos,
                    vel,
                    player,
                    &mut scene.particles,
                    &mut floor_snap,
                    &mut closest_ledge,
                    &mut false,
                    player.forced.is_some(),
                );

                // on_touch
                if is_touch
                    && let Some(face_idx) = tri.face()
                    && let Some(on_touch) = scene.stage.faces[face_idx].on_touch.clone()
                {
                    events.push(on_touch);
                }
            }

            for (collider, figure) in scene
                .entities
                .join((&mut scene.collider_store, &scene.figure_store))
            {
                collider.supports_player = false;

                // TODO: Distance check
                // TODO: Transform player to figure space to avoid unnecessary transformation work
                let figure_model = figure::load(figure.model_id);
                for tri in figure_model.tris {
                    let get_point = |idx: usize| {
                        figure
                            .transform
                            .transform(figure_model.points[idx].pos_fixed())
                    };
                    let tri_data = (
                        [
                            get_point(tri.a.point as usize),
                            get_point(tri.b.point as usize),
                            get_point(tri.c.point as usize),
                        ],
                        [false; 3],
                        figure.transform.transform_dir(tri.norm_fixed()),
                        Surface(0),
                    );

                    let p0 = player.old_pos + mid_offset;
                    let p1 = **pos + mid_offset;
                    resolve_tri_collision(
                        tri_data,
                        p0,
                        p1,
                        terminal_vel,
                        was_on_surface,
                        figure.model_id,
                        pos,
                        vel,
                        player,
                        &mut scene.particles,
                        &mut floor_snap,
                        &mut closest_ledge,
                        &mut collider.supports_player,
                        player.forced.is_some(),
                    );
                }
            }

            if let Some(floor_snap) = floor_snap {
                **pos += floor_snap;
            }
        });

        let on_ledge = if (matches!(player.action, Some(Action::Jump(_) | Action::SideJump | Action::FlipJump(_) | Action::BackFlip) | None if player.on_wall.is_some() && vel.z < F32_12::zero())
            || matches!(player.action, Some(Action::LedgeGrab(_))))
            && player.on_ground.is_none()
            && let Some((ledge_pos, ledge_axis)) = closest_ledge
        {
            let fwd = ledge_axis.cross(Vec3::unit_z()).normalized();
            player.action = Some(Action::LedgeGrab((ledge_pos, fwd.xy())));
            // Offset the player from the ledge
            let top_pos = **pos + Vec3::unit_z() * PLAYER_TOP;
            **pos += /*fwd * (ledge_pos - top_pos).dot(fwd) * F32::from_f32(1.0) + */(ledge_pos - top_pos) * F32::from_f32(0.5);
            // pos.z += (ledge_pos.z - PLAYER_TOP - pos.z) * F32::from_f32(0.5);
            vel.z = F32_12::zero();
            true
        } else {
            false
        };

        if let Some(Action::LedgeGrab((ledge_rpos, _))) = player.action {}

        // Apply friction

        // Find friction due to surface/medium
        let (surf_fric, air_fric): (F32_12, F32_12) = if player.swimming.is_some() {
            (F32_12::zero(), F32_12::from_f32(3.0))
        } else if let Some((surf, _)) = player.on_ground {
            if surf.is(SurfaceKind::Slippery) {
                (F32_12::from_f32(1.0), F32_12::zero())
            } else {
                (F32_12::from_f32(4.0), F32_12::zero())
            }
        } else if let Some((surf, _)) = player.on_slope {
            if surf.is(SurfaceKind::Slippery) {
                (F32_12::from_f32(0.75), F32_12::zero())
            } else {
                (F32_12::from_f32(1.0), F32_12::zero())
            }
        } else if matches!(player.action, Some(Action::WallSlide | Action::Monkeybars)) {
            (F32_12::zero(), F32_12::from_f32(6.0))
        } else if matches!(player.action, Some(Action::LedgeGrab(_))) {
            (F32_12::from_f32(7.0), F32_12::zero())
        } else if matches!(player.action, Some(Action::PoleGrab(_, _))) {
            (F32_12::zero(), F32_12::from_f32(8.0))
        } else {
            (F32_12::from_f32(1.65), F32_12::zero())
        };
        // Combine with friction due to player action
        let surf_fric = match player.action {
            Some(Action::LedgeGrab(_) | Action::Monkeybars) => surf_fric,
            // Wall shimmy
            _ if player.on_wall.is_some() && player.on_ground.is_some() && !player.crouching => {
                F32_12::from_f32(6.0) * surf_fric
            }
            Some(Action::FlipJump(_)) => F32_12::from_f32(0.5) * surf_fric,
            _ if player.is_sliding() => F32_12::from_f32(0.5) * surf_fric,
            _ if player.crouching => F32_12::from_f32(0.5) * surf_fric,
            _ => surf_fric,
        };
        if surf_fric > F32_12::zero() {
            // To avoid precision issues, snap small velocities to zero
            if (player.on_ground.is_some()
                || matches!(
                    player.action,
                    Some(Action::Monkeybars | Action::LedgeGrab(_))
                ))
                && vel.xy().magnitude_squared() < F32_12::from_f32(0.025)
                && player.move_dir.is_none()
            {
                **vel = Vec2::zero().with_z(vel.z);
            } else {
                let scale = (F32_12::one() + dt.conv() * surf_fric).recip();
                **vel *= Vec2::broadcast(scale).with_z(F32_12::one());
            }
        }
        if air_fric > F32_12::zero() {
            let scale = (F32_12::one() + dt.conv() * air_fric).recip();
            **vel *= scale;
        }

        // Reset actions

        if player.on_ground.is_some() {
            player.last_jump_timer = match player.action {
                Some(Action::Jump(i)) => Some((i, F32::zero())),
                Some(_) => None,
                None => player.last_jump_timer.map(|(id, t)| (id, t + dt)),
            };
        }

        // Update forced movement
        player.forced = player.forced.map(|(tick, kind)| (tick + dt, kind));

        // Map actions based on continuation conditions. Also perform action side-effects.
        player.action = match player.action {
            // Special-case swimming actions
            Some(Action::PowerSwim(tick))
                if player.swimming.is_some() && tick < F32::from_f32(0.7) =>
            {
                Some(Action::PowerSwim(tick + dt))
            }
            Some(Action::PowerSwim(_)) => None,
            // Exit any non-swimming actions when in the water
            Some(_) if player.swimming.is_some() => None,
            Some(Action::FlipJump(flip_ori)) if flip_ori < F32::from_f32(TAU) => {
                ori.y = flip_ori;
                Some(Action::FlipJump(flip_ori + dt * F32::from_f32(14.0)))
            }
            Some(Action::FlipJump(_)) => None,
            Some(
                Action::Jump(_)
                | Action::SideJump
                | Action::BackFlip
                | Action::LongJump
                | Action::WallJump
                | Action::KickJump,
            ) if player.on_ground.is_some() => None,
            Some(Action::Dive | Action::Slide | Action::SlideKick)
                if player.on_ground.is_some()
                    && vel.magnitude_squared() < F32_12::from_f32(0.3.powi(2)) =>
            {
                None
            }
            Some(Action::WallSlide)
                if player.on_ground.is_some()
                    || player.on_wall.is_none()
                    || vel.z >= F32_12::zero() =>
            {
                None
            }
            Some(Action::GroundPound(false, tick)) if player.on_ground.is_some() => {
                for i in 0..12 {
                    let dust_pos = **pos + F32::from_int(i).sin_cos() * F32::from_f32(0.3);
                    let _ = scene.particles.create_dust(
                        dust_pos,
                        F32::from_f32(0.5),
                        F32::from_f32(0.15),
                    );
                }
                unsafe { Audio::global().play_sfx(SoundId::GroundPound) };
                Some(Action::GroundPound(true, F32::zero()))
            }
            Some(Action::GroundPound(true, tick)) if tick > GROUND_POUND_FINISH => None,
            Some(Action::GroundPound(on_ground, tick)) => {
                Some(Action::GroundPound(on_ground, tick + dt))
            }
            Some(Action::Punch(tick)) if tick > F32::from_f32(0.3) => None,
            Some(Action::Punch(tick)) => Some(Action::Punch(tick + dt)),
            // Cancel crouch
            Some(Action::Crawling) if !player.crouching || player.move_dir.is_none() => None,
            // Cancel monkey bars
            Some(Action::Monkeybars)
                if !player
                    .on_ceiling
                    .map_or(false, |s| s.is(SurfaceKind::Monkeybars))
                    || !player.grabbing_ceiling =>
            {
                None
            }
            // Start crouch
            None if player.crouching
                && player.move_dir.is_some()
                && vel.xy().magnitude_squared() < F32_12::from_f32(0.1) =>
            {
                Some(Action::Crawling)
            }
            Some(Action::Hurt)
                if player.on_ground.is_some()
                    && vel.magnitude_squared() <= F32_12::from_f32(0.1.powi(2)) =>
            {
                None
            }
            Some(Action::LedgeGrab(_)) if !on_ledge => None,
            action => action,
        };

        // Apply wall sliding
        if player.on_ground.is_none()
            && player.on_wall.is_some()
            && vel.z < F32_12::from_f32(-0.5)
            && matches!(
                player.action,
                None | Some(
                    Action::Jump(_)
                        | Action::BackFlip
                        | Action::SideJump
                        | Action::LongJump
                        | Action::WallJump
                        | Action::KickJump
                )
            )
        {
            player.action = Some(Action::WallSlide);
        }

        // Lerp orientation
        player.turn_rate = step_toward(
            player.turn_rate,
            {
                if player.action.is_none()
                    && player.on_ground.is_some()
                    && let Some(md) = player.move_dir
                {
                    player.wanted_ori = Some(md.x.atan2(md.y));
                }

                let tgt_ori = if player.swimming.is_some() {
                    ori.x
                } else if let Some(Action::LedgeGrab((_, ledge_dir))) = player.action {
                    player.wanted_ori = None;
                    ledge_dir.x.atan2(ledge_dir.y)
                } else if let Some(wall_norm) = player.on_wall
                    && (matches!(player.action, Some(Action::WallSlide))
                        || player.on_ground.is_some())
                    && !player.crouching
                {
                    player.wanted_ori = None;
                    wall_norm.x.atan2(wall_norm.y)
                } else if vel.xy().magnitude_squared() > F32_12::from_f32(0.01) {
                    if player.action.is_none() && !player.crouching && player.on_ground.is_some() {
                        player.wanted_ori.unwrap_or(ori.x)
                    } else {
                        player.wanted_ori = None;
                        vel.x.atan2(vel.y).conv()
                    }
                } else {
                    player.wanted_ori.unwrap_or(ori.x)
                };
                let tgt_ori = if (tgt_ori - ori.x).abs() < F32::from_f32(TAU * 0.5) {
                    tgt_ori
                } else if tgt_ori > ori.x {
                    tgt_ori - F32::from_f32(TAU)
                } else {
                    tgt_ori + F32::from_f32(TAU)
                };

                let lerp_rate =
                    if matches!(player.action, Some(Action::Crawling | Action::Monkeybars)) {
                        F32::from_f32(4.0)
                    } else if player.is_turning(vel) {
                        F32::zero()
                    } else if matches!(player.action, Some(Action::SideJump)) {
                        if vel.z > F32_12::zero() {
                            F32::zero()
                        } else {
                            F32::from_f32(3.0)
                        }
                    } else if matches!(
                        player.action,
                        Some(Action::WallJump | Action::WallSlide | Action::LedgeGrab(_))
                    ) {
                        F32::from_f32(10.0)
                    } else if matches!(player.action, Some(Action::BackFlip | Action::Hurt)) {
                        F32::zero()
                    } else if player.on_ground.is_some() {
                        if player.is_sliding() && false {
                            F32::from_f32(4.5)
                        } else {
                            F32::from_f32(0.5) * (F32::one() + (tgt_ori - ori.x).abs() * 8)
                        }
                    } else {
                        F32::from_f32(1.0) * (F32::one() + (tgt_ori - ori.x).abs() * 6)
                    };

                ori.x = spherical_step_toward(ori.x, tgt_ori, lerp_rate * dt);

                if player.on_ground.is_some() {
                    (tgt_ori - ori.x) * F32::from_f32(1.75)
                } else {
                    F32::zero()
                }
            },
            F32::from_f32(1.0) * dt,
        );
        let tgt_tilt = if let Some((_, norm)) = player.on_ground
            && player.action.is_none()
        {
            -vel.magnitude_squared().conv() * F32::from_f32(0.05)
                - norm.xy().dot(player.ori_dir) * F32::from_f32(0.5)
        } else {
            F32::zero()
        };
        player.tilt_ori = step_toward(player.tilt_ori, tgt_tilt, dt);

        player.ori_dir = ori.x.sin_cos();
    }

    // Snap to pole
    for (player_pos, player) in scene
        .entities
        .join((scene.pos_store.has(), &mut *scene.player_store))
    {
        let mut pole_join = scene
            .entities
            .join((scene.pos_store.has(), &scene.pole_store));
        if let Some(Action::PoleGrab(pole_entity, _)) = player.action
            && let Some((pole_pos, pole)) = pole_join.get(pole_entity)
        {
            let pole_pos = **pole_pos.get(&scene.pos_store);
            let player_pos = &mut **player_pos.get_mut(&mut scene.pos_store);
            if player_pos.z >= pole_pos.z {
                let pole_top = pole_pos.z + pole.height;
                *player_pos = pole_pos.xy().with_z(player_pos.z.min(pole_top));
                player.action = Some(Action::PoleGrab(pole_entity, player_pos.z == pole_top));
            } else {
                player.action = None;
            }
        }
    }

    for e in events {
        scene.perform_event(&e);
    }
}

/// Determine the idle keyframe sequence for the given player model.
#[inline]
fn figure_idle_seq(model_id: FigureModelId) -> (F32, &'static [u8]) {
    match model_id {
        FigureModelId::Mario => (
            F32::from_f32(5.5),
            &[0, 0, 0, 0, 0, 1, 2, 2, 2, 1, 3, 4, 5, 5, 5, 5, 4],
        ),
        FigureModelId::Larry => (F32::from_f32(2.0), &[0, 1, 2, 3, 4, 5]),
        FigureModelId::Wario => (
            F32::from_f32(5.5),
            &[
                0, 0, 0, 1, 2, 2, 2, 2, 3, 3, 3, 4, 5, 6, 5, 6, 7, 8, 0, 0, 0,
            ],
        ),
        FigureModelId::Yoshi => (
            F32::from_f32(2.5),
            &[0, 0, 0, 1, 1, 2, 2, 3, 3, 3, 2, 2, 1, 1],
        ),
        FigureModelId::Luigi => (
            F32::from_f32(5.5),
            &[0, 0, 0, 0, 0, 1, 2, 2, 2, 1, 3, 4, 5, 5, 5, 5, 4],
        ),
        other => panic!("idle anim not implemented for {other:?}"),
    }
}

/// Perform animation for the player.
#[inline]
pub fn animate(scene: &mut Scene, dt: F32) {
    let join = scene.entities.join((
        &mut *scene.player_store,
        &*scene.pos_store,
        &mut scene.ori_store,
        &scene.vel_store,
        &mut scene.figure_store,
    ));

    for (player, pos, ori, vel, figure) in join {
        // The player always gets transformed
        figure.needs_transform = true;

        if matches!(player.action, Some(Action::Inactive)) {
            figure.extra_scale = Vec3::zero();
            continue;
        }

        figure.shadow = player.floor_z.map(|z| pos.xy().with_z(z));

        let speed = vel.xy().magnitude().conv();

        ori.y = if player.swimming.is_some() {
            ori.y
        } else if let Some(Action::PoleGrab(_, at_top)) = player.action {
            if at_top {
                if ori.y < F32::from_f32(TAU * 0.25) {
                    (ori.y - dt * 8).rem_euclid(F32::from_f32(TAU))
                } else {
                    (ori.y - dt * 8).max(F32::from_f32(TAU * 0.49))
                }
            } else {
                F32::from_f32(TAU) //step_toward(ori.y, F32::from_f32(TAU), dt * 8)
            }
        } else if let Some(Action::FlipJump(flip_ori)) = player.action {
            -flip_ori
        } else if player.is_sliding() {
            vel.z.conv() * F32::from_f32(0.1)
        } else if player.action == Some(Action::BackFlip) {
            let tau = F32::from_f32(TAU);
            (vel.z.conv() * F32::from_f32(-1.35)).clamp(-tau, tau) + tau
        } else if player.action == Some(Action::Jump(2)) {
            let half_tau = F32::from_f32(TAU * 0.5);
            vel.z.conv().clamp(-half_tau, half_tau) + half_tau
        } else if let Some(Action::GroundPound(false, tick)) = player.action {
            let tau = F32::from_f32(TAU);
            -(tick * F32::from_f32(20.0)).min(tau)
        } else {
            spherical_step_toward(ori.y, player.tilt_ori, dt * 8)
        };
        ori.z = if player.action == Some(Action::SideJump) {
            let half_tau = F32::from_f32(TAU * 0.5);
            -((vel.z.conv() * F32::from_f32(0.65)).clamp(-half_tau, half_tau) + half_tau)
        } else {
            (player.turn_rate * speed).clamp(F32::from_f32(-0.3), F32::from_f32(0.3))
        };

        figure.extra_ori.x = if let Some((tick, GotoKind::Star)) = player.forced {
            let tau = F32::from_f32(TAU);
            (tick * F32::from_f32(12.0)).clamp(F32::zero(), tau)
        } else {
            F32::zero()
        };

        // Make y orientation happen from the middle of the body
        figure.ori_offset_z = Some(PLAYER_MID);

        // Magic!
        figure.extra_scale = Vec3::broadcast(F32::from_f32(0.065));

        let anim_dt = match player.action {
            Some(Action::Jump(2) | Action::BackFlip) => F32::zero(),
            Some(Action::Jump(_) | Action::FlipJump(_) | Action::SideJump) => dt,
            Some(Action::Monkeybars) => dt * speed * F32::from_f32(2.5),
            _ => dt * Ord::max(speed * F32::from_f32(0.5), F32::from_f32(1.0)),
        };
        player.anim_time += anim_dt;
        player.time_since_footstep += anim_dt;

        let is_moving = speed > F32::from_f32(0.25);
        let is_standing = player.on_ground.is_some() && !player.crouching && !is_moving;
        let is_turning = player.on_ground.is_some() && player.is_turning(vel);
        let is_skidding = player.on_ground.is_some()
            && player.move_dir.is_none()
            && is_moving
            && player.action.is_none();

        if (player.is_sliding() || is_skidding || (player.crouching && is_moving))
            && (player.on_slope.is_some() || player.on_ground.is_some())
        {
            let dust_pos = player.old_pos + (**pos - player.old_pos) * rand()
                - player.ori_dir.with_z(F32::zero()) * F32::from_f32(0.25);
            let _ = scene
                .particles
                .create_dust(dust_pos, F32::from_f32(0.2), F32::from_f32(0.15));
            unsafe {
                Audio::global().play_sfx_ext(SoundId::Sliding, true, false);
            }
        } else {
            unsafe {
                Audio::global().cancel_sfx(SoundId::Sliding);
            }
        }

        if is_turning || is_skidding {
            let _ = scene
                .particles
                .create_dust(**pos, F32::from_f32(0.2), F32::from_f32(0.15));
        }

        let model = figure::load(figure.model_id);
        let (anim, frame) = match player.action {
            Some(Action::Inactive) => (model.anims[0], 0),
            Some(Action::Jump(0)) => (model.anims[2], 0),
            Some(Action::Jump(1)) if vel.z < F32_12::zero() => (model.anims[10], 0),
            Some(Action::Jump(1)) => (model.anims[7], 0),
            Some(Action::Jump(_)) if vel.z > F32_12::from_f32(2.5) => (model.anims[7], 0),
            Some(Action::Jump(_)) if vel.z > F32_12::from_f32(-2.5) => (model.anims[6], 0),
            Some(Action::Jump(_)) => (model.anims[8], 0),
            Some(Action::LongJump) => (
                model.anims[4],
                (player.anim_time * F32::from_f32(1.6)).int().min(2),
            ),
            Some(Action::WallJump) => (model.anims[10], 0),
            Some(Action::KickJump) if player.anim_time < F32::from_f32(0.3) => (model.anims[25], 0),
            Some(Action::KickJump) => (model.anims[8], 0),
            Some(Action::Dive) => (model.anims[5], 0),
            Some(Action::Slide) => (model.anims[22], 0),
            Some(Action::SlideKick) => (model.anims[29], 0),
            Some(Action::FlipJump(_)) => (model.anims[6], 0),
            Some(Action::SideJump) if vel.z > F32_12::from_f32(2.0) => (model.anims[23], 0),
            Some(Action::SideJump) if vel.z > F32_12::from_f32(-2.0) => (model.anims[6], 0),
            Some(Action::SideJump) => (model.anims[8], 0),
            Some(Action::BackFlip) if vel.z > F32_12::from_f32(0.5) => (model.anims[6], 0),
            Some(Action::BackFlip) => (model.anims[8], 0),
            Some(Action::WallSlide) => {
                if false {
                    let dust_offset = (-player.ori_dir * F32::from_f32(0.15)).with_z(F32::zero());
                    let _ = scene.particles.create_dust(
                        **pos + dust_offset,
                        F32::from_f32(0.5),
                        F32::from_f32(0.15),
                    );
                }
                (model.anims[9], 0)
            }
            Some(Action::LedgeGrab(_)) => (model.anims[32], 0),
            Some(Action::PoleGrab(_, true)) => (model.anims[34], 0),
            Some(Action::PoleGrab(_, false)) if vel.z < F32_12::from_f32(0.1) => {
                (model.anims[33], 0)
            }
            Some(Action::PoleGrab(_, false)) => (
                model.anims[33],
                (player.anim_time * F32::from_f32(6.0)).int() % 2,
            ),
            Some(Action::GroundPound(false, tick)) if tick < GROUND_POUND_FREEZE => {
                (model.anims[6], 0)
            }
            Some(Action::GroundPound(false, _)) => (model.anims[11], 0),
            Some(Action::GroundPound(true, _)) => (model.anims[22], 0),
            Some(Action::Punch(_)) if player.anim_time < F32::from_f32(0.2) => (model.anims[26], 0),
            Some(Action::Punch(_)) => (model.anims[26], 1),
            Some(Action::Crawling) => (
                model.anims[24],
                [0, 1, 0, 2][(player.anim_time * F32::from_f32(7.0)).int() as usize % 4],
            ),
            Some(Action::Monkeybars) => (model.anims[30], {
                let idx = (player.anim_time * F32::from_f32(7.0)).int();
                // If moving, animate normally. If not moving, snap to nearest hanging position
                (if is_moving { idx } else { (idx + 2) / 4 * 4 }) % 8
            }),
            Some(Action::Hurt) if player.on_ground.is_some() => (model.anims[28], 0),
            Some(Action::Hurt) => (model.anims[27], 0),
            None if player.on_ground.is_some() => {
                if player.crouching {
                    (model.anims[3], 0)
                } else if is_standing {
                    if player.on_wall.is_some() {
                        (model.anims[19], 0)
                    } else {
                        (model.anims[0], {
                            let (speed, seq) = figure_idle_seq(figure.model_id);
                            seq[(player.anim_time * speed).int() as usize % seq.len()] as i32
                        })
                    }
                // Wall shimmy
                } else if let Some(wall_dir) = player.on_wall {
                    (
                        if wall_dir.cross(Vec3::unit_z()).dot(vel.map(F32_12::conv)) > F32::zero() {
                            model.anims[20]
                        } else {
                            model.anims[21]
                        },
                        (player.anim_time * F32::from_f32(4.5)).int() % 2,
                    )
                } else if is_turning {
                    (model.anims[12], 0)
                } else if is_skidding {
                    (model.anims[31], 0)
                } else {
                    const FOOTSTEP_PERIOD: f32 = 0.25;
                    let footstep_period = F32::from_f32(FOOTSTEP_PERIOD);
                    let frame = (player.anim_time * F32::from_f32(const { 2.0 / FOOTSTEP_PERIOD }))
                        .int()
                        % 4;
                    if player.time_since_footstep > footstep_period {
                        if let Some(sound) =
                            audio::map_action_sfx(figure.model_id, ActionSfx::Footstep)
                        {
                            unsafe {
                                Audio::global().play_sfx(sound);
                            }
                        }
                        player.time_since_footstep %= footstep_period;
                        let dust_offset = (player.ori_dir.yx()
                            * Vec2::new(0.07, -0.07).map(F32::from_f32))
                        .with_z(F32::zero());
                        let dust_offset = if (1..3).contains(&frame) {
                            -dust_offset
                        } else {
                            dust_offset
                        };
                        let _ = scene.particles.create_dust(
                            **pos + dust_offset,
                            F32::from_f32(0.5),
                            F32::from_f32(0.1),
                        );
                    }

                    (model.anims[1], (frame - 2).abs())
                }
            }
            Some(Action::PowerSwim(tick)) => {
                (model.anims[17], (tick * F32::from_f32(3.0)).int().min(1))
            }
            None if player.swimming.is_some() => {
                if vel.magnitude_squared() < F32_12::from_f32(0.1.powi(2)) {
                    (model.anims[16], 0)
                } else {
                    (
                        model.anims[18],
                        (player.anim_time * F32::from_f32(2.5)).int() % 2,
                    )
                }
            }
            None => (model.anims[10], 0),
        };

        // Forced actions sometimes override animations
        let (anim, frame) = match player.forced {
            Some((tick, GotoKind::Door(_))) if tick < F32::from_f32(0.4) => (model.anims[13], 0),
            Some((tick, GotoKind::Door(_))) if tick < F32::from_f32(0.6) => (model.anims[13], 1),
            Some((_, GotoKind::Death)) => (model.anims[14], 0),
            Some((tick, GotoKind::Star)) => {
                (model.anims[15], (tick * F32::from_f32(3.5)).int().min(3))
            }
            _ => (anim, frame),
        };

        let blend = match player.action {
            None if is_standing => F32::from_f32(0.010f32.powf(dt.to_f32())),
            None if player.swimming.is_some() => F32::from_f32(0.05f32.powf(dt.to_f32())),
            Some(Action::PoleGrab(_, true)) => F32::from_f32(0.002f32.powf(dt.to_f32())),
            _ => F32::from_f32(0.0000005f32.powf(dt.to_f32())),
        };
        let point_range = model.keyframes[anim.0 as usize + frame as usize];
        let points_to_animate = model.points_per_keyframe();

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
                let new_point = model.points[point_range.0 as usize + i].pos_fixed();
                points[i] =
                    ModelPoint::from_fixed(new_point + (points[i].pos_fixed() - new_point) * blend);
            }
        });
    }
}

/// Handle keypad input for the current frame.
#[inline]
pub fn handle_input(scene: &mut Scene, dt: F32, keys: &KeyMgr) {
    let join = scene.entities.join((
        &mut *scene.player_store,
        &mut *scene.pos_store,
        &mut scene.ori_store,
        &mut scene.vel_store,
        &scene.figure_store,
    ));

    for (player, pos, ori, vel, figure) in join {
        if matches!(player.action, Some(Action::Inactive)) {
            continue;
        }

        // Forced actions prevent normal input
        if let Some((tick, kind)) = player.forced {
            // Some provide input of their own
            if let GotoKind::Door(enter_ori) = kind {
                player.wanted_ori = Some(enter_ori);
                if tick > F32::from_f32(0.6) {
                    player.move_dir = Some(enter_ori.sin_cos());
                    **vel += enter_ori.sin_cos().with_z(F32::zero()).map(F32::conv)
                        * F32_12::from_f32(6.0)
                        * dt.conv();
                }
            }
            return;
        }

        player.grabbing_ceiling = false;

        // Jumping
        if keys.pressed().a() && player.on_ground.is_some() && player.action.is_none() {
            if player.crouching {
                if vel.xy().magnitude_squared() > F32_12::from_f32(0.1) {
                    **vel = (vel.xy().normalized() * F32_12::from_f32(8.0))
                        .with_z(F32_12::from_f32(3.25));
                    if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::LongJump)
                    {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                    player.anim_time = F32::zero();
                    player.action = Some(Action::LongJump);
                } else {
                    **vel = (player.ori_dir.map(F32::conv) * F32_12::from_f32(-1.5))
                        .with_z(F32_12::from_f32(5.5));
                    player.anim_time = F32::zero();
                    if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::BackFlip)
                    {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                    player.action = Some(Action::BackFlip);
                }
            } else if player.is_turning(vel) {
                ori.x = player.move_dir.map_or(F32::zero(), |md| md.x.atan2(md.y));
                **vel = (ori.x.sin_cos().map(F32::conv) * F32_12::from_f32(1.5))
                    .with_z(F32_12::from_f32(5.5));
                ori.x -= F32::from_f32(TAU * 0.25);
                player.anim_time = F32::zero();

                if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::Jump(2)) {
                    unsafe {
                        Audio::global().play_sfx(sound);
                    }
                }

                player.action = Some(Action::SideJump);
            } else {
                do_regular_jump(player, vel, figure);
            };
        } else if keys.held().a() {
            if player
                .on_ceiling
                .map_or(false, |s| s.is(SurfaceKind::Monkeybars))
                && !matches!(player.action, Some(Action::LedgeGrab(_)))
            {
                player.action = Some(Action::Monkeybars);
                player.grabbing_ceiling = true;
            }
            if matches!(player.action, Some(Action::Jump(_))) && vel.z > F32_12::zero() {
                vel.z += F32_12::from_f32(3.25) * dt;
            }
        }

        // Jump out of slide
        if keys.pressed().a()
            && let Some((_, surf_norm)) = player.on_ground.or(player.on_slope)
            && matches!(player.action, Some(Action::Slide))
        {
            vel.0 = (vel.0.xy() + surf_norm.xy().map(F32::conv) * F32_12::from_f32(2.0))
                .with_z(F32_12::from_f32(3.0));
            player.anim_time = F32::zero();

            if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::Jump(0)) {
                unsafe {
                    Audio::global().play_sfx(sound);
                }
            }
            player.action = Some(Action::Jump(0));
        }

        // Wall jumping
        if let Some(wall_norm) = player.on_wall
            && keys.pressed().a()
            && player.action == Some(Action::WallSlide)
        {
            let wall_dir = wall_norm.xy().normalized();
            **vel += player
                .move_dir
                .map_or(wall_dir, |md| {
                    (md.reflected(wall_dir) + wall_dir).map(|e| e >> 1)
                })
                .map(F32::conv)
                * F32_12::from_f32(5.0);
            vel.z = F32_12::from_f32(4.0);
            if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::WallJump) {
                unsafe {
                    Audio::global().play_sfx(sound);
                }
            }
            player.action = Some(Action::WallJump);
        }

        // Climb up from ledge
        if let Some(Action::LedgeGrab((ledge_pos, _))) = player.action
            && keys.pressed().a()
        {
            // TODO: Make this code more elegant
            let rpos = (ledge_pos - **pos).xy();
            **pos += (rpos * F32::from_f32(1.5)).with_z(PLAYER_TOP + F32::from_f32(0.025));
            player.action = None;
        }

        if (keys.pressed().l() || keys.pressed().a())
            && matches!(player.on_ground, Some((surf, _)) if !surf.is(SurfaceKind::Slide))
            && matches!(player.action, Some(Action::Dive | Action::SlideKick))
        {
            // Cancel dive
            player.action = Some(Action::FlipJump(F32::zero()));
            player.anim_time = F32::zero();
            vel.z = F32_12::from_f32(1.2);
        } else if keys.pressed().l()
            && matches!(
                player.action,
                None | Some(Action::Jump(_) | Action::WallJump | Action::SideJump)
            )
            && player.swimming.is_none()
        {
            if vel.xy().magnitude_squared() != F32_12::zero()
                && (vel.xy().magnitude_squared() > F32_12::from_f32(1.5)
                    || player.move_dir.is_some())
            {
                if player.crouching {
                    player.action = Some(Action::SlideKick);
                    **vel = (vel.xy().normalized() * F32_12::from_f32(6.5))
                        .with_z(vel.z.max(F32_12::from_f32(1.5)));
                } else {
                    player.action = Some(Action::Dive);
                    **vel = (vel.xy().normalized() * F32_12::from_f32(6.5))
                        .with_z(vel.z.max(F32_12::from_f32(2.0)));
                }

                if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::Dive) {
                    unsafe {
                        Audio::global().play_sfx(sound);
                    }
                }
            } else if !matches!(player.action, Some(Action::KickJump)) && player.on_ground.is_none()
            {
                if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::Dive) {
                    unsafe {
                        Audio::global().play_sfx(sound);
                    }
                }

                player.action = Some(Action::KickJump);
                player.anim_time = F32::zero();
                vel.z = F32_12::from_f32(2.5);
            } else if player.on_ground.is_some() {
                if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::Jump(0)) {
                    unsafe {
                        Audio::global().play_sfx(sound);
                    }
                }

                player.action = Some(Action::Punch(F32::zero()));
                **vel =
                    (player.ori_dir.map(F32::conv) * F32_12::from_f32(0.5)).with_z(F32_12::zero());
                player.anim_time = F32::zero();
            }
        }

        if keys.pressed().r()
            && player.on_ground.is_none()
            && matches!(
                player.action,
                None | Some(
                    Action::Jump(_)
                        | Action::BackFlip
                        | Action::SideJump
                        | Action::WallJump
                        | Action::KickJump
                )
            )
        {
            **vel = Vec3::zero();
            player.action = Some(Action::GroundPound(false, F32::zero()));
        } else if matches!(player.action, Some(Action::LedgeGrab(_))) && keys.pressed().r() {
            player.action = None;
            // TODO: Find a better way of pushing the player out of the 'grab zone'
            pos.z -= F32::from_f32(0.01);
        }

        player.crouching = player.on_ground.is_some() && keys.held().r();

        player.move_dir = None;

        let any_direction =
            keys.held().up() || keys.held().down() || keys.held().left() || keys.held().right();
        if let Some(on_surface) = player.swimming {
            ori.x +=
                F32::from_f32(1.5) * (keys.held().right() as i32 - keys.held().left() as i32) * dt;
            ori.y +=
                F32::from_f32(1.25) * (keys.held().down() as i32 - keys.held().up() as i32) * dt;
            ori.y = (ori.y * F32::from_f32(0.8.powf(dt.to_f32())))
                .clamp(F32::from_f32(TAU * -0.25), F32::from_f32(TAU * 0.25));

            let dir_hor = ori.x.sin_cos();
            let dir = (dir_hor * ori.y.cos()).with_z(ori.y.sin());

            // If the player kicks within a specific interval, they get an early boost
            const BOOST_RANGE: core::ops::Range<F32> = F32::from_f32(0.6)..F32::from_f32(0.7);

            // Jump out of water
            if keys.pressed().a() && on_surface && keys.held().down() {
                vel.z = F32_12::from_f32(3.0);
                player.anim_time = F32::zero();
                if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::Jump(0)) {
                    unsafe {
                        Audio::global().play_sfx(sound);
                    }
                }
                player.action = Some(Action::Jump(0));
            // Power swimming
            } else if keys.pressed().a()
                && (player.action.is_none()
                    || matches!(player.action, Some(Action::PowerSwim(tick)) if BOOST_RANGE.contains(&tick)))
            {
                player.action = Some(Action::PowerSwim(F32::zero()));
            }

            if matches!(player.action, Some(Action::PowerSwim(_))) {
                **vel += dir.map(F32::conv) * F32_12::from_f32(4.5) * dt.conv();
            } else if keys.held().a() {
                **vel += dir.map(F32::conv) * F32_12::from_f32(3.0) * dt.conv();
            }
        } else if let Some(Action::PoleGrab(_, at_top)) = player.action {
            ori.x +=
                F32::from_f32(2.5) * (keys.held().right() as i32 - keys.held().left() as i32) * dt;
            if keys.held().up() {
                vel.z += F32_12::from_f32(6.0) * dt;
            } else if keys.held().down() {
                ori.x += vel.z.conv() * F32::from_f32(8.0) * dt;
                vel.z -= F32_12::from_f32(8.0) * dt;
            }

            if keys.held().down() && player.on_ground.is_some() {
                player.action = None;
            } else if keys.pressed().a() {
                let dir_hor = ori.x.sin_cos().map(F32::conv);
                if at_top {
                    **vel += dir_hor * F32_12::from_f32(6.0);
                    vel.z = F32_12::from_f32(6.0);
                    if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::Jump(2))
                    {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                    player.action = Some(Action::SideJump);
                } else {
                    **vel -= dir_hor * F32_12::from_f32(3.5);
                    vel.z = F32_12::from_f32(3.5);
                    if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::WallJump)
                    {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }
                    player.action = Some(Action::WallJump);
                }
            }
        } else if any_direction {
            let dir_x = (scene.camera.ori.x + F32::from_f32(TAU * -0.25)).sin_cos()
                * Vec2::new(F32::one(), -F32::one());
            let dir_y = scene.camera.ori.x.sin_cos() * Vec2::new(F32::one(), -F32::one());
            let amount_x = F32::from_int(keys.held().left() as i32 - keys.held().right() as i32);
            let amount_y = F32::from_int(keys.held().down() as i32 - keys.held().up() as i32);

            let move_dir = dir_y * amount_y + dir_x * amount_x;
            let move_dir = if move_dir.magnitude_squared() == F32::zero() {
                Vec2::zero()
            } else {
                move_dir.normalized_fast()
            };
            player.move_dir = Some(move_dir);

            let slip = if matches!(player.on_ground, Some((surf, _)) if surf.is(SurfaceKind::Slippery))
            {
                F32_12::from_f32(0.3)
            } else {
                F32_12::from_f32(1.0)
            };

            let force = match player.action {
                Some(Action::Inactive | Action::PoleGrab(_, _)) => F32_12::zero(),
                // Swimming handled elsewhere
                Some(Action::PowerSwim(_)) => F32_12::zero(),

                Some(
                    Action::Jump(_)
                    | Action::FlipJump(_)
                    | Action::SideJump
                    | Action::KickJump
                    | Action::BackFlip,
                ) => F32_12::from_f32(3.5),
                Some(Action::LongJump) => F32_12::from_f32(7.5),
                Some(Action::WallJump) => F32_12::from_f32(2.0),
                Some(Action::Dive | Action::Slide | Action::SlideKick)
                    if player.on_slope.is_some() || player.on_ground.is_some() =>
                {
                    // Only allow movement side to side
                    let side =
                        move_dir.yx().map(F32::conv) * Vec2::new(-F32_12::one(), F32_12::one());
                    F32_12::from_f32(0.5)
                        + side.dot(vel.xy()).abs().min(F32_12::from_f32(2.6))
                            * F32_12::from_f32(1.5)
                }
                Some(Action::Dive | Action::Slide | Action::SlideKick)
                    if player.on_slope.is_some() =>
                {
                    F32_12::from_f32(2.0) * vel.xy().magnitude()
                }
                Some(Action::Dive | Action::Slide | Action::SlideKick)
                    if player.on_ground.is_some() =>
                {
                    F32_12::from_f32(1.0)
                        * (vel.xy().magnitude() - F32_12::from_f32(0.35)).max(F32_12::zero())
                }
                Some(Action::Dive | Action::Slide | Action::SlideKick) => F32_12::from_f32(4.0),
                Some(Action::WallSlide) => F32_12::from_f32(10.0),
                Some(Action::GroundPound(_, _)) => F32_12::zero(),
                Some(Action::Punch(_)) => F32_12::zero(),
                Some(Action::Crawling) => F32_12::from_f32(1.0) * slip,
                Some(Action::Monkeybars | Action::LedgeGrab(_)) => F32_12::from_f32(3.0),
                Some(Action::Hurt) => F32_12::zero(),
                None if player.crouching => F32_12::zero(),
                None => {
                    let factor = if vel.xy().magnitude_squared() > F32_12::from_f32(0.1.powi(2))
                        && player.is_turning(vel)
                    {
                        vel.xy()
                            .normalized_fast()
                            .dot(move_dir.map(F32::conv))
                            .clamp(F32_12::from_f32(0.3), F32_12::one())
                    } else {
                        F32_12::one()
                    };

                    factor * F32_12::from_f32(10.0) * slip
                }
            };

            **vel += (move_dir.map(F32::conv) * force * dt.conv()).with_z(F32_12::zero());
        }
    }
}

/// Have the player perform a regular jump.
///
/// This is factored out because jumps can be triggered by external events (like landing on an enemy).
#[inline]
pub fn do_regular_jump(player: &mut Player, vel: &mut Vel, figure: &Figure) {
    // Double and triple jumps
    let jump_id = if let Some((id, timer)) = player.last_jump_timer
        && timer < F32::from_f32(0.4)
    {
        // Are we moving fast enough to triple jump?
        if vel.xy().magnitude_squared() > F32_12::from_f32(2.5) {
            (id + 1) % 3
        } else {
            (id + 1) % 2
        }
    } else {
        player.last_jump_timer = None;
        0
    };
    let z_vel = match jump_id {
        0 => F32_12::from_f32(3.5),
        1 => F32_12::from_f32(4.0),
        _ => F32_12::from_f32(5.0),
    };
    vel.z = z_vel;
    player.anim_time = F32::zero();

    if let Some(sound) = audio::map_action_sfx(figure.model_id, ActionSfx::Jump(jump_id)) {
        unsafe {
            Audio::global().play_sfx(sound);
        }
    }

    player.action = Some(Action::Jump(jump_id));
}
