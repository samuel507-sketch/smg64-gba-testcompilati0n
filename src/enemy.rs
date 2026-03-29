//! Code for managing enemy movement (right now, just goombas).

use super::*;

#[derive(Default)]
pub struct Enemy {
    pub old_pos: Vec3<F32>,
    pub on_ground: bool,
    pub death_timer: Option<F32>,
}

#[inline]
pub fn tick(scene: &mut Scene, dt: F32) {
    let player_pos = scene
        .entities
        .join(&*scene.pos_store)
        .get(scene.player_id)
        .copied();

    // Movement
    for (enemy, pos, ori, vel, figure) in scene.entities.join((
        &mut scene.enemy_store,
        &mut *scene.pos_store,
        &mut scene.ori_store,
        &mut scene.vel_store,
        &mut scene.figure_store,
    )) {
        // Don't tick if we're too far from the player
        if player_pos
            .map_or(scene.camera.pos, |p| *p)
            .xy()
            .distance_squared(pos.xy())
            > F32::from_f32(10.0.powi(2))
        {
            continue;
        }

        figure.needs_transform = true;

        enemy.old_pos = **pos;
        **pos += vel.map(F32_12::conv) * dt;

        vel.z -= F32_12::from_f32(10.0) * dt;

        // Perform collision resolution with stage triangles
        enemy.on_ground = false;
        figure.shadow = None;
        for tri in scene.stage.tris_at(pos.xy()) {
            let norm = tri.norm_fixed();
            let get_point = |p: ModelVert| scene.stage.points[p.point as usize].pos_fixed();
            let tri_pos = [get_point(tri.a), get_point(tri.b), get_point(tri.c)];

            const ENEMY_MID: F32 = F32::from_f32(0.15); // Vertical midpoint of an enemy
            if let Some((snap_old, snap_new)) = phys::tri_collision_on(
                enemy.old_pos + Vec3::unit_z() * ENEMY_MID,
                **pos + Vec3::unit_z() * ENEMY_MID,
                tri_pos,
                norm,
                norm,
                |so, sn| sn + ENEMY_MID >= F32::zero() && so <= F32::zero(),
            ) {
                let snap_new = snap_new + ENEMY_MID;

                // If colliding with a triangle, snap to the triangle surface
                **pos += norm * snap_new;

                // If the triangle is a floor, stop the enemy from falling
                if norm.z > F32::from_f32(0.8) {
                    vel.z = F32_12::zero();
                    enemy.on_ground = true;
                }
            }

            // Update shadow z position based on the triangle that appears closest vertically below
            let hit_z = phys::tri_z_at(pos.xy(), tri_pos, norm);
            if hit_z
                .filter(|z| *z <= pos.z + ENEMY_MID)
                .map_or(false, |hz| figure.shadow.map_or(true, |s| hz > s.z))
            {
                figure.shadow = hit_z.map(|hz| pos.xy().with_z(hz));
            }
        }

        if enemy.on_ground {
            // Apply friction
            **vel *= Vec2::broadcast(F32_12::from_f32(0.8)).with_z(F32_12::one());

            // Update AI
            if let Some(player_pos) = player_pos {
                let dir = (*player_pos - **pos).xy();
                let dir = if dir.magnitude_squared() == F32::zero() {
                    Vec2::zero()
                } else {
                    dir.normalized_fast()
                };
                // Move toward the player
                **vel += (dir.map(F32::conv) * F32_12::from_f32(0.25)).with_z(F32_12::zero());
                // Look toward the player
                ori.x = dir.x.atan2(dir.y);
            }
        }
    }

    // Determine when enemies should be deleted
    let mut to_delete = ArrayVec::<_, 8>::new();
    for (entity_id, enemy, pos, vel, figure) in scene.entities.join((
        &*scene.entities,
        &mut scene.enemy_store,
        &mut *scene.pos_store,
        scene.vel_store.has(),
        scene.figure_store.has(),
    )) {
        // Death sequence
        if let Some(death_timer) = &mut enemy.death_timer {
            if *death_timer <= F32::zero() {
                unsafe { Audio::global().play_sfx(SoundId::GoombaDeath) };
                to_delete.push(entity_id);
            } else {
                *death_timer -= dt;
            }
            **vel.get_mut(&mut scene.vel_store) = Vec3::zero();
            continue;
        }

        if let Some(player_pos) = player_pos {
            // Whether the enemy is colliding with the player
            let hit = player_pos.distance_squared(**pos) < F32::from_f32(0.3.powi(2));

            if hit
                && let Some((player_vel, player, player_figure)) = scene
                    .entities
                    .join((
                        &mut scene.vel_store,
                        &mut *scene.player_store,
                        scene.figure_store.has(),
                    ))
                    .get(scene.player_id)
            {
                // Find the direction to the player
                let dir = (*player_pos - **pos).xy();
                let dir = if dir.magnitude_squared() == F32::zero() {
                    Vec2::zero()
                } else {
                    dir.normalized_fast()
                };

                // If the player was moving downward...
                if player_vel.z < F32_12::zero() {
                    // ...flatten the enemy
                    figure.get_mut(&mut scene.figure_store).extra_scale.z *= F32::from_f32(0.2);

                    // Start the death timer
                    enemy.death_timer = Some(F32::from_f32(0.9));
                    unsafe { Audio::global().play_sfx(SoundId::GoombaFlatten) };

                    // Bounce the player upward if they jumped on the enemy
                    if !matches!(player.action, Some(player::Action::GroundPound(..))) {
                        player::do_regular_jump(
                            player,
                            player_vel,
                            player_figure.get(&scene.figure_store),
                        );
                    }
                } else {
                    // Hurt the player
                    player.health = player.health.saturating_sub(1);
                    **player_vel =
                        dir.map(F32::conv).with_z(F32_12::from_f32(0.5)) * F32_12::from_f32(3.0);

                    // Play a hurt sound
                    if let Some(sound) = audio::map_action_sfx(
                        player_figure.get(&scene.figure_store).model_id,
                        ActionSfx::Hurt,
                    ) {
                        unsafe {
                            Audio::global().play_sfx(sound);
                        }
                    }

                    // Temporarily stop the enemy's horizontal movement
                    **vel.get_mut(&mut scene.vel_store) *= Vec3::unit_z();
                }
            }
        }
    }

    // Delete any enemies that need deleting
    for entity_id in to_delete {
        scene.entities.delete(entity_id);
    }
}
