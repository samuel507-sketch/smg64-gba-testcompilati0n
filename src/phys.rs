use super::*;

#[inline]
pub fn tri_z_at(p: Vec2<F32>, [a, b, c]: [Vec3<F32>; 3], norm: Vec3<F32>) -> Option<F32> {
    if inside_tri(p.with_z(F32::zero()), [a, b, c], Vec3::unit_z()) {
        Some((a - p.with_z(F32::zero())).dot(norm) * norm.z.recip())
    } else {
        None
    }

    // fn edge(a: Vec2<F32>, b: Vec2<F32>, c: Vec2<F32>) -> F32 {
    //     (c.y - b.y) * (a.x - b.x) - (c.x - b.x) * (a.y - b.y)
    // }

    // let area = edge(a.xy(), b.xy(), c.xy());

    // if area <= F32::zero() {
    //     return None;
    // }

    // let edge_a = edge(b.xy(), c.xy(), p);
    // let edge_b = edge(c.xy(), a.xy(), p);
    // let edge_c = edge(a.xy(), b.xy(), p);

    // if (edge_a | edge_b | edge_c) <= F32::zero() {
    //     return None;
    // }

    // Some(norm.z.recip() * (a - p.with_z(F32::zero())).dot(norm))
}

#[inline]
pub fn tri_collision_on(
    p0: Vec3<F32>,
    p1: Vec3<F32>,
    [a, b, c]: [Vec3<F32>; 3],
    norm: Vec3<F32>,
    frustum_norm: Vec3<F32>,
    early_check: impl FnOnce(F32, F32) -> bool,
) -> Option<(F32, F32)> {
    let snap_old = (a - p0).dot(norm);
    let snap_new = (a - p1).dot(norm);

    // Check penetration depths imply a collision *before* checking that we're in the triangle frustum (since that's expensive)
    if !early_check(snap_old, snap_new) {
        return None;
    }

    let is_inside =
        inside_tri(p0, [a, b, c], frustum_norm) || inside_tri(p1, [a, b, c], frustum_norm);

    // A collision is triggered if the intersection point lies in the triangle frustum
    if is_inside {
        Some((snap_old, snap_new))
    } else {
        None
    }
}

#[inline]
pub fn inside_tri(p: Vec3<F32>, [a, b, c]: [Vec3<F32>; 3], norm: Vec3<F32>) -> bool {
    norm.cross(a - c).dot(a - p) >= F32::zero()
        && norm.cross(b - a).dot(b - p) >= F32::zero()
        && norm.cross(c - b).dot(c - p) >= F32::zero()
}
