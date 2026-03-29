//! Collision code

use super::*;

/// If the point `p` is vertically aligned with the triangle a/b/c/norm, returns the z position at which `p` intersects the
/// triangle.
///
/// This is used to determine things like the height of the floor, or where an entity's shadow should be.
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

/// For the line segment p0/p1, and the triangle a/b/c/norm, return the distance that `p0` and `p1` need to travel along the
/// triangle normal in order to snap to its surface, but only if the line segment p0/p1 passes through the triangle.
///
/// The `frustum_norm` field is used to determine the orientation of the 'collision zone' in front of the triangle.
///
/// This is used to resolve collisions between the player or enemies and stage triangles.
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

/// Returns `true` if the point p lies within the frustum defined by the edges of the triangle a/b/c and the direction norm.
///
/// This is used to determine whether a triangle might be a candidate for collision resolution for a point.
#[inline]
pub fn inside_tri(p: Vec3<F32>, [a, b, c]: [Vec3<F32>; 3], norm: Vec3<F32>) -> bool {
    norm.cross(a - c).dot(a - p) >= F32::zero()
        && norm.cross(b - a).dot(b - p) >= F32::zero()
        && norm.cross(c - b).dot(c - p) >= F32::zero()
}
