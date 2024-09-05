use super::*;

#[inline]
pub fn tri_z_at(p: Vec2<F32>, stage: &Stage, tri: &StageTri) -> Option<F32> {
    let tri_min = tri.min.map(|e| F32::from_int(e as i32) / 256);
    let tri_max = tri.max.map(|e| F32::from_int(e as i32) / 256);

    if p.x < tri_min.x || p.x > tri_max.x || p.y < tri_min.y || p.y > tri_max.y {
        return None;
    }

    fn edge(a: Vec2<F32>, b: Vec2<F32>, c: Vec2<F32>) -> F32 {
        (c.y - b.y) * (a.x - b.x) - (c.x - b.x) * (a.y - b.y)
    }

    let (a, b, c) = (
        stage.points[tri.a.point as usize].pos_fixed().map(from_fp),
        stage.points[tri.b.point as usize].pos_fixed().map(from_fp),
        stage.points[tri.c.point as usize].pos_fixed().map(from_fp),
    );

    let area = edge(a.xy(), b.xy(), c.xy());

    if area <= F32::zero() {
        return None;
    }

    let edge_a = edge(b.xy(), c.xy(), p);
    let edge_b = edge(c.xy(), a.xy(), p);
    let edge_c = edge(a.xy(), b.xy(), p);

    if edge_a <= F32::zero() || edge_b <= F32::zero() || edge_c <= F32::zero() {
        return None;
    }
    let div = F32::from_int(256) / area.max(F32::from_f32(0.01)); //unsafe { recip::<256>(area.to_raw() / 64) };
    let wa = edge_a * div / 256;
    let wb = edge_b * div / 256;
    let wc = edge_c * div / 256;

    Some(a.z * wa + b.z * wb + c.z * wc)
}

#[inline]
pub fn tri_collision_on(
    p0: Vec3<F32>,
    p1: Vec3<F32>,
    stage: &Stage,
    tri: &StageTri,
) -> Option<(F32, F32)> {
    // let tri_min = tri.min.map(|e| F32::from_int(e as i32) / 256);
    // let tri_max = tri.max.map(|e| F32::from_int(e as i32) / 256);

    // TODO: Make sure we don't miss things here
    // if p0.x.max(p1.x) + F32::one() < tri_min.x - mid
    //     || p0.x.min(p1.x) - F32::one() > tri_max.x + mid
    //     || p0.y.max(p1.y) + F32::one() < tri_min.y - mid
    //     || p0.y.min(p1.y) - F32::one() > tri_max.y + mid
    //     || p0.z.max(p1.z) + F32::one() + mid < tri_min.z - mid
    //     || p0.z.min(p1.z) - F32::one() + mid > tri_max.z + mid
    // {
    //     return None;
    // }

    let (a, b, c) = (
        stage.points[tri.a.point as usize].pos_fixed().map(from_fp),
        stage.points[tri.b.point as usize].pos_fixed().map(from_fp),
        stage.points[tri.c.point as usize].pos_fixed().map(from_fp),
    );
    let norm = tri.norm_fixed().map(from_fp);

    let is_inside = inside_tri(p0, a, b, c, norm) || inside_tri(p1, a, b, c, norm);

    // A collision is triggered if the intersection point lies in the triangle frustum
    if is_inside {
        Some(((a - p1).dot(norm), (a - p0).dot(norm)))
    } else {
        None
    }
}

#[inline]
pub fn inside_tri(p: Vec3<F32>, a: Vec3<F32>, b: Vec3<F32>, c: Vec3<F32>, norm: Vec3<F32>) -> bool {
    norm.cross(a - c).dot(p - a) <= F32::zero()
        && norm.cross(b - a).dot(p - b) <= F32::zero()
        && norm.cross(c - b).dot(p - c) <= F32::zero()
}
