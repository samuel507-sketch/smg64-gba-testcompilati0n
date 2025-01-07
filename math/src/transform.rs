use super::*;

#[derive(Copy, Clone, Default)]
pub struct Transform {
    pub mat: vek::row_major::Mat3<F32>,
    pub offs: Vec3<F32>,
}

impl Transform {
    #[inline]
    pub fn identity() -> Self {
        Self {
            mat: vek::row_major::Mat3::identity(),
            offs: Vec3::zero(),
        }
    }

    #[inline]
    pub fn with_offset(mut self, pos: Vec3<F32>) -> Self {
        self.offs += pos;
        self
    }

    #[inline]
    pub fn with_scale(mut self, pos: Vec3<F32>) -> Self {
        self.mat = self.mat.scaled_3d(pos);
        self
    }

    #[inline]
    pub fn with_rotation(mut self, rot: Vec3<F32>) -> Self {
        self.mat = self.mat.rotated_x(rot.y).rotated_y(rot.z).rotated_z(rot.x);
        self
    }

    #[inline]
    pub fn with_rotation_z(mut self, rot: F32) -> Self {
        self.mat = self.mat.rotated_z(rot);
        self
    }

    #[inline(always)]
    pub fn transform_fast(&self, v: &Vec3<F32>, out: &mut Vec3<F32>) {
        *out = self.transform(*v);
        // unsafe {
        //     let (mut ox, mut oy, mut oz) = util::load_slot0(&self.offs as *const _ as _);
        //     let (x, y, z) = util::load_slot1(v as *const _ as _);
        //     let (mxx, mxy, mxz) = util::load_slot2(&self.mat.rows.x as *const _ as _);
        //     ox = ((mxx * x + mxy * y + mxz * z) >> F32::FRAC) + ox;
        //     let (myx, myy, myz) = util::load_slot2(&self.mat.rows.y as *const _ as _);
        //     oy = ((myx * x + myy * y + myz * z) >> F32::FRAC) + oy;
        //     let (mzx, mzy, mzz) = util::load_slot2(&self.mat.rows.z as *const _ as _);
        //     oz = ((mzx * x + mzy * y + mzz * z) >> F32::FRAC) + oz;
        //     util::store_slot0(out as *mut _ as _, ox, oy, oz);
        // }
    }

    #[inline(always)]
    pub fn transform_with_clip_fast(&self, v: &Vec3<F32>, out: &mut (Vec3<F32>, u8)) {
        self.transform_fast(v, &mut out.0);
        out.1 = view_clip(Vec3::new(out.0.x, out.0.y, out.0.z));
    }

    #[inline]
    pub fn transform(&self, v: Vec3<F32>) -> Vec3<F32> {
        Vec3::new(
            self.offs.x
                + F32::from_raw::<{ F32::FRAC }>(
                    (self.mat.rows.x.x.to_raw::<{ F32::FRAC }>() * v.x.to_raw::<{ F32::FRAC }>()
                        + self.mat.rows.x.y.to_raw::<{ F32::FRAC }>()
                            * v.y.to_raw::<{ F32::FRAC }>()
                        + self.mat.rows.x.z.to_raw::<{ F32::FRAC }>()
                            * v.z.to_raw::<{ F32::FRAC }>())
                        >> F32::FRAC,
                ),
            self.offs.y
                + F32::from_raw::<{ F32::FRAC }>(
                    (self.mat.rows.y.x.to_raw::<{ F32::FRAC }>() * v.x.to_raw::<{ F32::FRAC }>()
                        + self.mat.rows.y.y.to_raw::<{ F32::FRAC }>()
                            * v.y.to_raw::<{ F32::FRAC }>()
                        + self.mat.rows.y.z.to_raw::<{ F32::FRAC }>()
                            * v.z.to_raw::<{ F32::FRAC }>())
                        >> F32::FRAC,
                ),
            self.offs.z
                + F32::from_raw::<{ F32::FRAC }>(
                    (self.mat.rows.z.x.to_raw::<{ F32::FRAC }>() * v.x.to_raw::<{ F32::FRAC }>()
                        + self.mat.rows.z.y.to_raw::<{ F32::FRAC }>()
                            * v.y.to_raw::<{ F32::FRAC }>()
                        + self.mat.rows.z.z.to_raw::<{ F32::FRAC }>()
                            * v.z.to_raw::<{ F32::FRAC }>())
                        >> F32::FRAC,
                ),
        )
    }

    #[inline]
    pub fn transform_with_clip(&self, v: Vec3<F32>) -> (Vec3<F32>, u8) {
        let pos = self.transform(v);
        let code = view_clip(pos);
        (pos, code)
    }

    #[inline]
    pub fn transform_dir(&self, v: Vec3<F32>) -> Vec3<F32> {
        Vec3::new(
            self.mat.rows.x.x * v.x + self.mat.rows.x.y * v.y + self.mat.rows.x.z * v.z,
            self.mat.rows.y.x * v.x + self.mat.rows.y.y * v.y + self.mat.rows.y.z * v.z,
            self.mat.rows.z.x * v.x + self.mat.rows.z.y * v.y + self.mat.rows.z.z * v.z,
        )
    }

    #[inline]
    pub fn transform_dir_rev(&self, v: Vec3<F32>) -> Vec3<F32> {
        let mat = self.mat.transposed();
        Vec3::new(
            mat.rows.x.x * v.x + mat.rows.x.y * v.y + mat.rows.x.z * v.z,
            mat.rows.y.x * v.x + mat.rows.y.y * v.y + mat.rows.y.z * v.z,
            mat.rows.z.x * v.x + mat.rows.z.y * v.y + mat.rows.z.z * v.z,
        )
    }

    #[inline]
    pub fn apply(&self, t: &Transform) -> Self {
        Self {
            mat: t.mat * self.mat,
            offs: t.offs + t.mat * self.offs,
        }
    }
}

#[track_caller]
#[inline]
pub unsafe fn recip_clamped<const NUMERATOR: i32, const LIM: usize>(x: i32) -> F32
where
    [(); LIM * 2]:,
{
    recip::<NUMERATOR, LIM>(x.clamp(-((LIM - 1) as i32), (LIM - 1) as i32))
}

#[track_caller]
#[inline]
pub unsafe fn recip<const NUMERATOR: i32, const LIM: usize>(x: i32) -> F32
where
    [(); LIM * 2]:,
{
    #[cfg(not(feature = "gotta_go_fast"))]
    assert!(
        (-(LIM as i32)..LIM as i32).contains(&x),
        "{LIM:?} does not contain {x}"
    );

    const fn generate_lut<const NUMERATOR: i32, const LIM: usize>() -> [F32; LIM * 2] {
        let mut arr = [F32::zero(); LIM * 2];
        let mut i = 0;
        while i < LIM * 2 {
            let x = if i as i32 - LIM as i32 == 0 {
                1
            } else {
                i as i32 - LIM as i32
            };
            let res = NUMERATOR as f32 / x as f32;
            arr[i] = F32::from_f32(res);
            i += 1;
        }
        arr
    }

    let lut = const { generate_lut::<NUMERATOR, LIM>() };

    *lut.get_unchecked((x + LIM as i32) as usize)
}

#[inline]
pub fn view_clip<T: Copy + Ord + core::ops::Neg<Output = T>>(v: Vec3<T>) -> u8 {
    // Generate clip code
    let mut code = 0;
    if -v.x > v.z {
        code |= 0b0010
    }
    if v.x > v.z {
        code |= 0b0001
    }
    if -v.y > v.z {
        code |= 0b0100
    }
    if v.y > v.z {
        code |= 0b1000
    }
    code
}

#[derive(Copy, Clone, Debug)]
pub struct Plane {
    pub pos: Vec3<F32>,
    pub dir: Vec3<F32>,
}

#[derive(Copy, Clone, Debug)]
pub struct Vertex<P, A> {
    pub pos: P,
    pub attr: A,
}

impl<A> Vertex<Vec3<F32>, A> {
    #[inline]
    pub fn is_clipped_by(&self, plane: &Plane) -> bool {
        (self.pos - plane.pos).dot(plane.dir) < F32::zero()
    }
}

impl<P, A, Factor> vek::Lerp<Factor> for Vertex<P, A>
where
    P: Lerp<Factor, Output = P>,
    A: Lerp<Factor, Output = A>,
    Factor: Clone,
{
    type Output = Self;
    #[inline]
    fn lerp_unclamped(from: Self, to: Self, factor: Factor) -> Self::Output {
        Self {
            pos: Lerp::lerp_unclamped(from.pos, to.pos, factor.clone()),
            attr: Lerp::lerp_unclamped(from.attr, to.attr, factor),
        }
    }
}

#[derive(Copy, Clone)]
pub struct Edge<P, A> {
    pub a: Vertex<P, A>,
    pub b: Vertex<P, A>,
}

impl<P, A> Edge<P, A> {
    #[inline]
    pub fn new(a: Vertex<P, A>, b: Vertex<P, A>) -> Self {
        Self { a, b }
    }
}
