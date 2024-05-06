use super::*;

pub struct Mario {
    // State
    pub pos: Vec3<Fp>,
    pub vel: Vec3<Fp>,

    // Secondary state
    pub floor_z: Option<Fp>,
    pub on_ground: bool,
}

impl Mario {
    pub fn new() -> Self {
        Self {
            pos: Vec3::new(Fp::zero(), Fp::zero(), Fp::from_i32(1)),
            vel: Vec3::zero(),
            floor_z: None,
            on_ground: false,
        }
    }

    pub fn tick(&mut self, dt: Fp, stage: &Stage) {
        self.pos += self.vel * dt;

        // Search for floors
        let floor = stage
            .tris
            .iter()
            .filter_map(|tri| tri_z_at(self.pos, tri))
            .filter(|z| self.pos.z >= *z - Fp::from_i32(1))
            .max();

        // Collide with floor
        self.on_ground = false;
        if let Some(z) = floor {
            self.floor_z = Some(z);
            if self.pos.z <= z {
                self.pos.z = z;
                self.vel.z = Fp::zero();
                self.on_ground = true;
            }
        }

        // Apply gravity
        self.vel.z -= Fp::from_f32(1.0);
    }

    pub fn handle_input(&mut self, dt: Fp, keys: KeyInput) {
        if keys.a() && self.on_ground {
            self.vel.z = Fp::from_f32(7.5);
        }
    }
}

fn tri_z_at(pos: Vec3<Fp>, tri: &ModelTri) -> Option<Fp> {
    fn edge(a: Vec3<Fp>, b: Vec3<Fp>, c: Vec3<Fp>) -> Fp {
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

    let area = edge(a, b, c);

    if area <= Fp::zero() {
        return None;
    }

    let edge_a = edge(b, c, pos);
    let edge_b = edge(c, a, pos);
    let edge_c = edge(a, b, pos);

    if edge_a <= Fp::zero() || edge_b <= Fp::zero() || edge_c <= Fp::zero() {
        return None;
    }

    let wa = edge_a / area;
    let wb = edge_b / area;
    let wc = edge_c / area;

    Some(a.z * wa + b.z * wb + c.z * wc)
}
