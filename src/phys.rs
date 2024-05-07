use super::*;

pub struct Mario {
    // State
    pub pos: Vec3<Fp>,
    pub old_pos: Vec3<Fp>,
    pub vel: Vec3<Fp>,

    // Secondary state
    pub floor_z: Option<Fp>,
    pub on_ground: bool,
}

impl Mario {
    pub fn new() -> Self {
        let pos = Vec3::new(Fp::zero(), Fp::zero(), Fp::from_i32(3));
        Self {
            pos,
            old_pos: pos,
            vel: Vec3::zero(),
            floor_z: None,
            on_ground: false,
        }
    }

    #[link_section = ".iwram"]
    pub fn tick(&mut self, dt: Fp, stage: &Stage) {
        self.pos += self.vel * dt;

        let foot = Fp::from_f32(0.2);
        let mid = Fp::from_f32(0.25);

        // Collide with surfaces
        self.on_ground = false;
        for tri in stage.tris {
            if let Some(snap_dist) = tri_snap_at(self.old_pos, self.pos, foot, mid, tri) {
                let is_floor = tri.norm.z > Fp::from_f32(0.75);

                self.pos += tri.norm * snap_dist;
                if is_floor {
                    self.vel.z = self.vel.z.max(Fp::zero());
                    self.on_ground = true;
                }
            }
        }
        self.old_pos = self.pos;

        // Find the closest floor, for our shadow
        self.floor_z = stage
            .tris
            .iter()
            .filter_map(|tri| tri_z_at(self.pos.xy(), tri))
            .filter(|z| *z <= self.pos.z + foot)
            .max();

        // Apply gravity
        if !self.on_ground {
            self.vel.z = (self.vel.z - Fp::from_f32(0.75)).max(Fp::from_f32(-10.0));
        }
    }

    pub fn handle_input(&mut self, dt: Fp, keys: KeyInput) {
        if keys.a() && self.on_ground {
            self.vel.z = Fp::from_f32(4.0);
        }
    }
}

#[link_section = ".iwram"]
fn tri_z_at(p: Vec2<Fp>, tri: &ModelTri) -> Option<Fp> {
    let tri_min = tri.min.map(|e| Fp::from_raw(e as i32));
    let tri_max = tri.max.map(|e| Fp::from_raw(e as i32));

    if p.x < tri_min.x || p.x > tri_max.x || p.y < tri_min.y || p.y > tri_max.y {
        return None;
    }

    fn edge(a: Vec2<Fp>, b: Vec2<Fp>, c: Vec2<Fp>) -> Fp {
        (c.y - b.y) * (a.x - b.x) - (c.x - b.x) * (a.y - b.y)
    }

    let to_vec = |p: ModelPos| {
        Vec3::new(
            Fp::from_raw(p.x as i32),
            Fp::from_raw(p.y as i32),
            Fp::from_raw(p.z as i32),
        )
    };

    let (a, b, c) = (to_vec(tri.a), to_vec(tri.b), to_vec(tri.c));

    let area = edge(a.xy(), b.xy(), c.xy());

    if area == Fp::zero() {
        return None;
    }

    let edge_a = edge(b.xy(), c.xy(), p);
    let edge_b = edge(c.xy(), a.xy(), p);
    let edge_c = edge(a.xy(), b.xy(), p);

    if edge_a <= Fp::zero() || edge_b <= Fp::zero() || edge_c <= Fp::zero() {
        return None;
    }
    let div = Fp::from_i32(256) / area; //unsafe { recip::<4>(area.to_raw() / 64) };
    let wa = edge_a * div / Fp::from_i32(256);
    let wb = edge_b * div / Fp::from_i32(256);
    let wc = edge_c * div / Fp::from_i32(256);

    Some(a.z * wa + b.z * wb + c.z * wc)
}

#[link_section = ".iwram"]
fn tri_snap_at(p0: Vec3<Fp>, p1: Vec3<Fp>, foot: Fp, mid: Fp, tri: &ModelTri) -> Option<Fp> {
    let tri_min = tri.min.map(|e| Fp::from_raw(e as i32));
    let tri_max = tri.max.map(|e| Fp::from_raw(e as i32));

    if p0.x.max(p1.x) < tri_min.x - mid
        || p0.x.min(p1.x) > tri_max.x + mid
        || p0.y.max(p1.y) < tri_min.y - mid
        || p0.y.min(p1.y) > tri_max.y + mid
        || p0.z.max(p1.z) + mid < tri_min.z - mid
        || p0.z.min(p1.z) + mid > tri_max.z + mid
    {
        return None;
    }

    fn edge(a: Vec2<Fp>, b: Vec2<Fp>, c: Vec2<Fp>) -> Fp {
        (c.y - b.y) * (a.x - b.x) - (c.x - b.x) * (a.y - b.y)
    }

    let to_vec = |p: ModelPos| {
        Vec3::new(
            Fp::from_raw(p.x as i32),
            Fp::from_raw(p.y as i32),
            Fp::from_raw(p.z as i32),
        )
    };

    let (a, b, c) = (to_vec(tri.a), to_vec(tri.b), to_vec(tri.c));

    let clip = (a - (p1 + Vec3::unit_z() * mid)).dot(tri.norm) + mid;
    let old_clip = (a - (p0 + Vec3::unit_z() * mid)).dot(tri.norm);

    // Only push out of the triangle if we are moving into it
    if (p1 - p0).dot(tri.norm) <= Fp::zero()
        // A collision can be triggered if either our current or previous position lies in the triangle frustum
        && (inside_tri(p0 + Vec3::unit_z() * foot, a, b, c) || inside_tri(p1 + Vec3::unit_z() * foot, a, b, c))
        // Only push out of the triangle if we were in front of it previously and are now behind it
        && clip >= Fp::zero() && old_clip <= Fp::zero()
    {
        Some(clip)
    } else {
        None
    }
}

#[link_section = ".iwram"]
pub fn inside_tri(p: Vec3<Fp>, a: Vec3<Fp>, b: Vec3<Fp>, c: Vec3<Fp>) -> bool {
    // Division here to prevent overflow for large polygons
    // TODO: Find a better solution
    ((b - a).cross(c - a) / Fp::from_i32(16))
        .cross(c - a)
        .dot(p - a)
        <= Fp::zero()
        && ((c - b).cross(a - b) / Fp::from_i32(16))
            .cross(a - b)
            .dot(p - b)
            <= Fp::zero()
        && ((a - c).cross(b - c) / Fp::from_i32(16))
            .cross(b - c)
            .dot(p - c)
            <= Fp::zero()
}
