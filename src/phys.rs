use super::*;

const POINTS: usize = 84;

#[derive(Copy, Clone, PartialEq)]
enum JumpKind {
    Normal,
    Long,
    Dive,
}

pub struct Player {
    // State
    pub pos: Vec3<Fp>,
    pub vel: Vec3<Fp>,
    pub ori: Vec3<Fp>,
    anim_time: Fp,
    jump_kind: Option<JumpKind>,

    // Output
    pub floor_z: Option<Fp>,
    pub on_ground: bool,
    pub old_pos: Vec3<Fp>,
    pub crouching: bool,

    // Animation
    pub transform: Transform,
    pub points: [Vec3<Fp>; POINTS],
}

impl Player {
    pub fn new() -> Self {
        let pos = Vec3::new(Fp::zero(), Fp::zero(), Fp::from_i32(5));
        Self {
            pos,
            vel: Vec3::zero(),
            ori: Vec3::zero(),
            anim_time: Fp::zero(),
            jump_kind: None,

            floor_z: None,
            on_ground: false,
            old_pos: pos,
            crouching: false,

            transform: Transform::identity(),
            points: {
                let figure = figure::load(FigureId::Mario);
                let anim = figure.anims[0];
                let point_range = figure.keyframes[anim.0 as usize];
                let mut points = [Vec3::zero(); POINTS];
                for i in 0..POINTS {
                    points[i] = figure.points[point_range.0 as usize + i].pos_fixed();
                }
                points
            },
        }
    }

    #[link_section = ".fast_text"]
    #[inline(never)]
    pub fn tick(&mut self, dt: Fp, stage: &Stage) {
        self.pos += self.vel * dt;

        let foot = Fp::from_f32(0.025);
        let mid = Fp::from_f32(0.2);

        // Collide with surfaces
        self.on_ground = false;
        for tri in stage.tris_at(self.pos.xy()) {
            if let Some((snap_dist, old_snap_dist)) =
                tri_snap_at(self.old_pos, self.pos, foot, mid, stage, tri)
            {
                let is_floor = tri.norm_fixed().z > Fp::from_f32(0.75) && self.vel.z <= Fp::zero();
                let snap_threshold = if is_floor {
                    Fp::from_f32(-0.15)
                } else {
                    Fp::zero()
                };

                // Only push out of the triangle if we were in front of it previously and are now behind it
                if snap_dist >= snap_threshold && old_snap_dist <= Fp::zero()
                    // Only push out of the triangle if we are moving into it
                    && (is_floor || (self.pos - self.old_pos).dot(tri.norm_fixed()) <= Fp::zero())
                {
                    self.pos += tri.norm_fixed() * snap_dist;
                    if is_floor {
                        self.vel.z = self.vel.z.max(Fp::zero());
                        self.on_ground = true;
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
        let friction = if self.on_ground {
            0.0005f32
        } else {
            match self.jump_kind {
                Some(JumpKind::Normal) => 0.2,
                Some(JumpKind::Long) => 0.1,
                Some(JumpKind::Dive) => 0.2,
                None => 0.2,
            }
        };
        self.vel *= Vec2::broadcast(Fp::from_f32(friction.powf(dt.to_f32()))).with_z(Fp::one());
        // Apply gravity
        if !self.on_ground {
            self.vel.z = (self.vel.z - Fp::from_f32(12.0) * dt).max(Fp::from_f32(-10.0));
        }

        // Reset jump
        if self.on_ground {
            self.jump_kind = None;
        }

        // Lerp orientation
        if self.vel.xy().magnitude_squared() > Fp::from_f32(0.1) {
            let lerp_rate = if self.on_ground {
                Fp::<8>::from_f32(0.4)
            } else {
                Fp::<8>::from_f32(0.1)
            };

            let tgt_ori = Fp::from_f32(self.vel.x.to_f32().atan2(self.vel.y.to_f32()));
            self.ori.x = if (tgt_ori - self.ori.x).abs() < Fp::from_f32(TAU * 0.5) {
                Lerp::lerp_unclamped(self.ori.x, tgt_ori, lerp_rate)
            } else if tgt_ori > self.ori.x {
                Lerp::lerp_unclamped(self.ori.x, tgt_ori - Fp::from_f32(TAU), lerp_rate)
            } else {
                Lerp::lerp_unclamped(self.ori.x, tgt_ori + Fp::from_f32(TAU), lerp_rate)
            };
            if self.ori.x > Fp::from_f32(TAU) {
                self.ori.x -= Fp::from_f32(TAU)
            }
            if self.ori.x < Fp::zero() {
                self.ori.x += Fp::from_f32(TAU)
            }
        }

        self.animate(dt);
    }

    #[link_section = ".fast_text"]
    #[inline(never)]
    pub fn animate(&mut self, dt: Fp) {
        // Set up model transform
        self.transform = Transform {
            mat: vek::row_major::Mat3::identity()
                .rotated_x(if self.jump_kind == Some(JumpKind::Dive) {
                    self.vel.z * Fp::from_f32(0.1)
                } else {
                    Fp::zero()
                })
                .rotated_z(-self.ori.x),
            offs: self.pos,
        };

        use vek::num_traits::Float;
        self.anim_time += dt * self.vel.xy().magnitude_squared().sqrt() * Fp::from_f32(0.5);

        let figure = figure::load(FigureId::Mario);
        let (anim, frame) = if !self.on_ground {
            match self.jump_kind {
                Some(JumpKind::Normal) => (figure.anims[2], 0),
                Some(JumpKind::Long) => (figure.anims[4], 0),
                Some(JumpKind::Dive) => (figure.anims[5], 0),
                None => (figure.anims[2], 0),
            }
        } else if self.crouching {
            (figure.anims[3], 0)
        } else if self.vel.magnitude_squared() > Fp::from_f32(0.1) {
            (figure.anims[1], (self.anim_time.shl(3).int() % 4 - 2).abs())
        } else {
            (figure.anims[0], 0)
        };
        let point_range = figure.keyframes[anim.0 as usize + frame as usize];
        for i in 0..POINTS {
            let new_point = figure.points[point_range.0 as usize + i];
            self.points[i] = (self.points[i] * Fp::from_i32(1)
                + new_point.pos_fixed() * Fp::from_i32(1))
                / Fp::from_i32(2);
        }
    }

    pub fn handle_input(&mut self, camera: &Camera, dt: Fp, keys: KeyInput, keys_change: KeyInput) {
        // Jumping
        if keys_change.a() && self.on_ground {
            self.jump_kind =
                if self.crouching && self.vel.xy().magnitude_squared() > Fp::from_f32(0.025) {
                    self.vel =
                        (self.vel.xy().normalized() * Fp::from_f32(8.0)).with_z(Fp::from_f32(4.0));
                    Some(JumpKind::Long)
                } else {
                    self.vel.z = Fp::from_f32(3.5);
                    Some(JumpKind::Normal)
                };
        } else if keys.a() && self.jump_kind == Some(JumpKind::Normal) && self.vel.z > Fp::zero() {
            self.vel.z += Fp::from_f32(6.0) * dt;
        }

        // Diving
        if keys_change.l()
            && (self.on_ground || matches!(self.jump_kind, None | Some(JumpKind::Normal)))
            && self.vel.xy().magnitude_squared() > Fp::from_f32(0.5)
        {
            self.jump_kind = Some(JumpKind::Dive);
            self.vel = (self.vel.xy().normalized() * Fp::from_f32(7.5)).with_z(Fp::from_f32(2.5));
        }

        self.crouching = self.on_ground && keys.r();

        if (keys.up() || keys.down() || keys.left() || keys.right()) && !self.crouching {
            let dir_x = (
                (camera.ori.x.to_f32() - TAU * 0.25).sin(),
                -(camera.ori.x.to_f32() - TAU * 0.25).cos(),
            );
            let dir_y = (camera.ori.x.to_f32().sin(), -camera.ori.x.to_f32().cos());

            let force = if self.on_ground {
                Fp::from_f32(20.0)
            } else {
                match self.jump_kind {
                    Some(JumpKind::Normal) => Fp::from_f32(3.5),
                    Some(JumpKind::Long) => Fp::from_f32(6.0),
                    Some(JumpKind::Dive) => Fp::from_f32(4.0),
                    None => Fp::from_f32(5.0),
                }
            };
            let amount_x =
                Fp::from_f32(keys.left() as i32 as f32 - keys.right() as i32 as f32) * force * dt;
            let amount_y =
                Fp::from_f32(keys.down() as i32 as f32 - keys.up() as i32 as f32) * force * dt;
            let offset = Vec3::new(
                Fp::from_f32(dir_y.0) * amount_y + Fp::from_f32(dir_x.0) * amount_x,
                Fp::from_f32(dir_y.1) * amount_y + Fp::from_f32(dir_x.1) * amount_x,
                Fp::zero(),
            );
            self.vel += offset;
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
    let div = Fp::from_i32(256) / area; //unsafe { recip::<256>(area.to_raw() / 64) };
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
