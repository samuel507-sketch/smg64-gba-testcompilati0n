use super::*;

#[derive(Default)]
pub struct Mario {
    pub pos: Vec3,
    pub vel: Vec3,
    pub floor_z: Option<Fp>,
}

impl Mario {
    pub fn tick(&mut self, dt: Fp, stage: &Stage) {
        self.pos += self.vel * Vec3::splat(dt);
        self.vel.z -= Fp::from_f32(0.3);

        // Search for floors
        self.floor_z = stage
            .tris
            .iter()
            .filter_map(|tri| tri_z_at(self.pos, tri))
            .max();

        // Collide with floor
        if let Some(z) = self.floor_z {
            self.floor_z = Some(z);
            if self.pos.z < z {
                self.pos.z = z;
                self.vel.z = Fp::zero();
            }
        }
    }
}

fn tri_z_at(pos: Vec3, tri: &ModelTri) -> Option<Fp> {
    fn edge(a: Vec3, b: Vec3, c: Vec3) -> Fp {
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
