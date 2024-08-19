use super::*;

#[link_section = ".fast_text"]
pub fn tri_z_at(p: Vec2<Fp>, stage: &Stage, tri: &StageTri) -> Option<Fp> {
    let tri_min = tri.min.map(|e| Fp::from_i32(e as i32) / 256);
    let tri_max = tri.max.map(|e| Fp::from_i32(e as i32) / 256);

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
    let wa = edge_a * div / 256;
    let wb = edge_b * div / 256;
    let wc = edge_c * div / 256;

    Some(a.z * wa + b.z * wb + c.z * wc)
}

#[link_section = ".fast_text"]
pub fn tri_collision_on(
    p0: Vec3<Fp>,
    p1: Vec3<Fp>,
    stage: &Stage,
    tri: &StageTri,
) -> Option<(Fp, Fp)> {
    // let tri_min = tri.min.map(|e| Fp::from_i32(e as i32) / 256);
    // let tri_max = tri.max.map(|e| Fp::from_i32(e as i32) / 256);

    // TODO: Make sure we don't miss things here
    // if p0.x.max(p1.x) + Fp::one() < tri_min.x - mid
    //     || p0.x.min(p1.x) - Fp::one() > tri_max.x + mid
    //     || p0.y.max(p1.y) + Fp::one() < tri_min.y - mid
    //     || p0.y.min(p1.y) - Fp::one() > tri_max.y + mid
    //     || p0.z.max(p1.z) + Fp::one() + mid < tri_min.z - mid
    //     || p0.z.min(p1.z) - Fp::one() + mid > tri_max.z + mid
    // {
    //     return None;
    // }

    let (a, b, c) = (
        stage.points[tri.a.point as usize].pos_fixed(),
        stage.points[tri.b.point as usize].pos_fixed(),
        stage.points[tri.c.point as usize].pos_fixed(),
    );
    let norm = tri.norm_fixed();

    let is_inside = inside_tri(p0, a, b, c, norm) || inside_tri(p1, a, b, c, norm);

    // A collision is triggered if the intersection point lies in the triangle frustum
    if is_inside {
        Some(((a - p1).dot(norm), (a - p0).dot(norm)))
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
