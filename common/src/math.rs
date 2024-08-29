use super::*;
use derive_more as dm;
use gba::prelude::Fixed;

type FixedInner<const B: u32> = Fixed<i32, B>;

#[derive(
    Copy,
    Clone,
    Default,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    dm::Add,
    dm::AddAssign,
    dm::Sub,
    dm::SubAssign,
    dm::Mul,
    dm::MulAssign,
    dm::Neg,
    dm::Constructor,
    dm::Div,
    dm::BitOr,
)]
#[mul(forward)]
#[div(forward)]
#[mul_assign(forward)]
#[repr(transparent)]
pub struct Fp<const B: u32 = 8>(FixedInner<B>);

unsafe impl<const B: u32> bytemuck::Pod for Fp<B> {}
unsafe impl<const B: u32> bytemuck::Zeroable for Fp<B> {}

impl<const B: u32> Fp<B> {
    pub const FRAC: u32 = B;

    #[inline(always)]
    pub const fn zero() -> Self {
        Self::from_i32(0)
    }
    #[inline(always)]
    pub const fn one() -> Self {
        Self::from_i32(1)
    }

    #[inline(always)]
    pub const fn from_f32(x: f32) -> Self {
        Self(FixedInner::from_raw((x * (1 << B) as f32) as i32))
    }
    #[inline(always)]
    pub const fn to_f32(&self) -> f32 {
        self.0.into_raw() as f32 * const { 1.0 / (1 << B) as f32 }
    }
    #[inline(always)]
    pub const fn from_i32(x: i32) -> Self {
        Self(FixedInner::wrapping_from(x))
    }
    #[inline(always)]
    pub const fn from_raw(x: i32) -> Self {
        Self(FixedInner::from_raw(x))
    }
    #[inline(always)]
    pub const fn to_raw(&self) -> i32 {
        self.0.into_raw()
    }
    #[inline(always)]
    pub const fn int(self) -> i32 {
        self.0.into_raw() >> B
    }
    #[inline(always)]
    pub fn abs(self) -> Self {
        if self < Fp::zero() {
            -self
        } else {
            self
        }
    }
    #[inline(always)]
    pub const fn shl(self, rhs: u32) -> Self {
        Self(self.0.shl(rhs))
    }
    #[inline(always)]
    pub const fn shr(self, rhs: u32) -> Self {
        Self(self.0.shr(rhs))
    }
    #[inline(always)]
    pub const fn conv<const B2: u32>(self) -> Fp<B2> {
        if B2 > B {
            Fp::from_raw(self.to_raw() << (B2 - B))
        } else {
            Fp::from_raw(self.to_raw() >> (B - B2))
        }
    }
    #[inline(always)]
    pub const fn fract(self) -> Self {
        Self(self.0.fract())
    }
}

impl<const B: u32> vek::Clamp for Fp<B> {
    fn clamped(self, lower: Self, upper: Self) -> Self {
        self.max(lower).min(upper)
    }
}

impl<const B: u32> vek::num_traits::Zero for Fp<B> {
    #[inline(always)]
    fn zero() -> Self {
        Self::zero()
    }
    #[inline(always)]
    fn is_zero(&self) -> bool {
        *self == Self::zero()
    }
}

impl<const B: u32> vek::num_traits::One for Fp<B> {
    #[inline(always)]
    fn one() -> Self {
        Self::one()
    }
    #[inline(always)]
    fn is_one(&self) -> bool {
        *self == Self::one()
    }
}

impl<const B: u32> core::ops::Rem for Fp<B> {
    type Output = Self;
    #[inline(always)]
    fn rem(self, other: Self) -> Self::Output {
        Self(self.0.rem(other.0))
    }
}

impl<const B: u32> vek::num_traits::Num for Fp<B> {
    type FromStrRadixErr = ();
    fn from_str_radix(s: &str, radix: u32) -> Result<Self, Self::FromStrRadixErr> {
        todo!()
    }
}

impl<const B: u32> vek::num_traits::NumCast for Fp<B> {
    fn from<N: vek::num_traits::ToPrimitive>(n: N) -> Option<Self> {
        n.to_f32().map(Self::from_f32)
    }
}

impl<const B: u32> vek::num_traits::ToPrimitive for Fp<B> {
    fn to_i64(&self) -> Option<i64> {
        Some(self.int() as i64)
    }
    fn to_u64(&self) -> Option<u64> {
        Some(self.int() as u64)
    }
}

impl<const B: u32> vek::num_traits::Float for Fp<B> {
    #[inline]
    fn nan() -> Self {
        panic!("Fixed-point numbers cannot represent NaN")
    }
    #[inline]
    fn infinity() -> Self {
        panic!("Fixed-point numbers cannot represent infinity")
    }
    #[inline]
    fn neg_infinity() -> Self {
        panic!("Fixed-point numbers cannot represent negative infinity")
    }
    #[inline]
    fn neg_zero() -> Self {
        Self::zero()
    }
    #[inline]
    fn min_value() -> Self {
        Self::from_raw(i32::MIN)
    }
    #[inline]
    fn max_value() -> Self {
        Self::from_raw(i32::MAX)
    }
    #[inline]
    fn min_positive_value() -> Self {
        Self::from_raw(1)
    }
    #[inline]
    fn is_nan(self) -> bool {
        false
    }
    #[inline]
    fn is_infinite(self) -> bool {
        false
    }
    #[inline]
    fn is_finite(self) -> bool {
        true
    }
    #[inline]
    fn is_normal(self) -> bool {
        true
    }
    #[inline]
    fn floor(self) -> Self {
        Self::from_i32(self.to_raw().div_euclid(const { 1 << B }))
    }
    #[inline]
    fn ceil(self) -> Self {
        Self::from_i32((self.to_raw() + const { (1 << B) - 1 }).div_euclid(const { 1 << B }))
    }
    #[inline]
    fn classify(self) -> core::num::FpCategory {
        if self == Self::zero() {
            core::num::FpCategory::Zero
        } else {
            core::num::FpCategory::Normal
        }
    }
    #[inline]
    fn mul_add(self, x: Self, y: Self) -> Self {
        MulAdd::mul_add(self, x, y)
    }
    #[inline]
    fn max(self, other: Self) -> Self {
        core::cmp::Ord::max(self, other)
    }
    #[inline]
    fn min(self, other: Self) -> Self {
        core::cmp::Ord::min(self, other)
    }

    #[inline]
    fn sin(self) -> Self {
        Self::from_f32(micromath::F32Ext::sin(self.to_f32()))
    }
    #[inline]
    fn cos(self) -> Self {
        Self::from_f32(micromath::F32Ext::cos(self.to_f32()))
    }
    #[inline]
    fn tan(self) -> Self {
        Self::from_f32(micromath::F32Ext::tan(self.to_f32()))
    }

    #[inline]
    fn round(self) -> Self {
        todo!()
    }
    #[inline]
    fn trunc(self) -> Self {
        todo!()
    }
    #[inline]
    fn fract(self) -> Self {
        todo!()
    }
    #[inline]
    fn abs(self) -> Self {
        todo!()
    }
    #[inline]
    fn signum(self) -> Self {
        if self >= Fp::zero() {
            self
        } else {
            -self
        }
    }
    #[inline]
    fn is_sign_positive(self) -> bool {
        todo!()
    }
    #[inline]
    fn is_sign_negative(self) -> bool {
        todo!()
    }
    #[inline]
    fn recip(self) -> Self {
        todo!()
    }
    #[inline]
    fn powi(self, _: i32) -> Self {
        todo!()
    }
    #[inline]
    fn powf(self, _: Self) -> Self {
        todo!()
    }
    #[inline]
    fn sqrt(self) -> Self {
        Self::from_f32(micromath::F32Ext::sqrt(self.to_f32()))
    }
    #[inline]
    fn exp(self) -> Self {
        todo!()
    }
    #[inline]
    fn exp2(self) -> Self {
        todo!()
    }
    #[inline]
    fn ln(self) -> Self {
        todo!()
    }
    #[inline]
    fn log(self, _: Self) -> Self {
        todo!()
    }
    #[inline]
    fn log2(self) -> Self {
        todo!()
    }
    #[inline]
    fn log10(self) -> Self {
        todo!()
    }
    #[inline]
    fn abs_sub(self, _: Self) -> Self {
        todo!()
    }
    #[inline]
    fn cbrt(self) -> Self {
        todo!()
    }
    #[inline]
    fn hypot(self, _: Self) -> Self {
        todo!()
    }
    #[inline]
    fn asin(self) -> Self {
        todo!()
    }
    #[inline]
    fn acos(self) -> Self {
        todo!()
    }
    #[inline]
    fn atan(self) -> Self {
        todo!()
    }
    #[inline]
    fn atan2(self, _: Self) -> Self {
        todo!()
    }
    #[inline]
    fn sin_cos(self) -> (Self, Self) {
        todo!()
    }
    #[inline]
    fn exp_m1(self) -> Self {
        todo!()
    }
    #[inline]
    fn ln_1p(self) -> Self {
        todo!()
    }
    #[inline]
    fn sinh(self) -> Self {
        todo!()
    }
    #[inline]
    fn cosh(self) -> Self {
        todo!()
    }
    #[inline]
    fn tanh(self) -> Self {
        todo!()
    }
    #[inline]
    fn asinh(self) -> Self {
        todo!()
    }
    #[inline]
    fn acosh(self) -> Self {
        todo!()
    }
    #[inline]
    fn atanh(self) -> Self {
        todo!()
    }
    #[inline]
    fn integer_decode(self) -> (u64, i16, i8) {
        todo!()
    }
}

impl<const B: u32> core::ops::Mul<i32> for Fp<B> {
    type Output = Self;
    fn mul(self, other: i32) -> Self::Output {
        Self::from_raw(self.to_raw() * other)
    }
}

impl<const B: u32> core::ops::Div<i32> for Fp<B> {
    type Output = Self;
    fn div(self, other: i32) -> Self::Output {
        Self::from_raw(self.to_raw() / other)
    }
}

impl<const B: u32> core::ops::Shr<i32> for Fp<B> {
    type Output = Self;
    fn shr(self, other: i32) -> Self::Output {
        Self::from_raw(self.to_raw() >> other)
    }
}

impl<const B: u32> core::ops::Shl<i32> for Fp<B> {
    type Output = Self;
    fn shl(self, other: i32) -> Self::Output {
        Self::from_raw(self.to_raw() << other)
    }
}

impl<const B: u32> vek::ops::MulAdd for Fp<B> {
    type Output = Self;

    #[inline]
    fn mul_add(self, x: Self, y: Self) -> Self {
        // self * x + y
        Self::from_raw(self.to_raw().mul_add(x.to_raw(), y.to_raw() << B) >> B)
    }
}

impl<const B: u32, const C: u32> vek::Lerp<Fp<C>> for Fp<B> {
    type Output = Self;
    #[inline]
    fn lerp_unclamped(from: Self, to: Self, factor: Fp<C>) -> Self::Output {
        Self::mul_add(factor.conv(), to - from, from)
    }
}

#[derive(Copy, Clone, Default)]
pub struct Transform<const B: u32 = 8> {
    pub mat: vek::row_major::Mat3<Fp<B>>,
    pub offs: Vec3<Fp<B>>,
}

impl<const B: u32> Transform<B> {
    #[inline]
    pub fn identity() -> Self {
        Self {
            mat: vek::row_major::Mat3::identity(),
            offs: Vec3::zero(),
        }
    }

    pub fn with_offset(mut self, pos: Vec3<Fp<B>>) -> Self {
        self.offs += pos;
        self
    }

    pub fn with_scale(mut self, pos: Vec3<Fp<B>>) -> Self {
        self.mat = self.mat.scaled_3d(pos);
        self
    }

    pub fn with_rotation_z(mut self, rot: Fp<B>) -> Self {
        self.mat = self.mat.rotated_z(rot);
        self
    }

    #[inline(always)]
    pub fn transform_fast(&self, v: &Vec3<Fp<B>>, out: &mut Vec3<Fp<B>>) {
        unsafe {
            let (mut ox, mut oy, mut oz) = util::load_slot0(&self.offs as *const _ as _);
            let (x, y, z) = util::load_slot1(v as *const _ as _);
            let (mxx, mxy, mxz) = util::load_slot2(&self.mat.rows.x as *const _ as _);
            ox = ((mxx * x + mxy * y + mxz * z) >> B) + ox;
            let (myx, myy, myz) = util::load_slot2(&self.mat.rows.y as *const _ as _);
            oy = ((myx * x + myy * y + myz * z) >> B) + oy;
            let (mzx, mzy, mzz) = util::load_slot2(&self.mat.rows.z as *const _ as _);
            oz = ((mzx * x + mzy * y + mzz * z) >> B) + oz;
            util::store_slot0(out as *mut _ as _, ox, oy, oz);
        }
    }

    #[inline(always)]
    pub fn transform_with_clip_fast(&self, v: &Vec3<Fp<B>>, out: &mut (Vec3<Fp<B>>, u8)) {
        self.transform_fast(v, &mut out.0);
        out.1 = view_clip(Vec3::new(out.0.x, out.0.y, out.0.z));
    }

    #[inline]
    pub fn transform(&self, v: Vec3<Fp<B>>) -> Vec3<Fp<B>> {
        Vec3::new(
            self.offs.x
                + Fp::from_raw(
                    (self.mat.rows.x.x.to_raw() * v.x.to_raw()
                        + self.mat.rows.x.y.to_raw() * v.y.to_raw()
                        + self.mat.rows.x.z.to_raw() * v.z.to_raw())
                        >> B,
                ),
            self.offs.y
                + Fp::from_raw(
                    (self.mat.rows.y.x.to_raw() * v.x.to_raw()
                        + self.mat.rows.y.y.to_raw() * v.y.to_raw()
                        + self.mat.rows.y.z.to_raw() * v.z.to_raw())
                        >> B,
                ),
            self.offs.z
                + Fp::from_raw(
                    (self.mat.rows.z.x.to_raw() * v.x.to_raw()
                        + self.mat.rows.z.y.to_raw() * v.y.to_raw()
                        + self.mat.rows.z.z.to_raw() * v.z.to_raw())
                        >> B,
                ),
        )
    }

    #[inline]
    pub fn transform_with_clip(&self, v: Vec3<Fp<B>>) -> (Vec3<Fp<B>>, u8) {
        let pos = self.transform(v);
        let code = view_clip(pos);
        (pos, code)
    }

    #[inline]
    pub fn transform_dir(&self, v: Vec3<Fp<B>>) -> Vec3<Fp<B>> {
        Vec3::new(
            self.mat.rows.x.x * v.x + self.mat.rows.x.y * v.y + self.mat.rows.x.z * v.z,
            self.mat.rows.y.x * v.x + self.mat.rows.y.y * v.y + self.mat.rows.y.z * v.z,
            self.mat.rows.z.x * v.x + self.mat.rows.z.y * v.y + self.mat.rows.z.z * v.z,
        )
    }

    #[inline]
    pub fn transform_dir_rev(&self, v: Vec3<Fp<B>>) -> Vec3<Fp<B>> {
        let mat = self.mat.transposed();
        Vec3::new(
            mat.rows.x.x * v.x + mat.rows.x.y * v.y + mat.rows.x.z * v.z,
            mat.rows.y.x * v.x + mat.rows.y.y * v.y + mat.rows.y.z * v.z,
            mat.rows.z.x * v.x + mat.rows.z.y * v.y + mat.rows.z.z * v.z,
        )
    }

    #[inline]
    pub fn apply(&self, t: &Transform<B>) -> Self {
        Self {
            mat: t.mat * self.mat,
            offs: t.offs + t.mat * self.offs,
        }
    }
}

#[track_caller]
pub unsafe fn recip_clamped<const NUMERATOR: i32, const LIM: usize>(x: i32) -> Fp
where
    [(); LIM * 2]:,
{
    recip::<NUMERATOR, LIM>(x.clamp(-((LIM - 1) as i32), (LIM - 1) as i32))
}

#[track_caller]
#[inline]
pub unsafe fn recip<const NUMERATOR: i32, const LIM: usize>(x: i32) -> Fp
where
    [(); LIM * 2]:,
{
    #[cfg(not(feature = "gotta_go_fast"))]
    assert!(
        (-(LIM as i32)..LIM as i32).contains(&x),
        "{LIM:?} does not contain {x}"
    );

    const fn generate_lut<const NUMERATOR: i32, const LIM: usize>() -> [Fp; LIM * 2] {
        let mut arr = [Fp::zero(); LIM * 2];
        let mut i = 0;
        while i < LIM * 2 {
            let res = NUMERATOR as f32 / ((i as i32 - LIM as i32) as f32);
            arr[i] = Fp::from_f32(res);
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
    pub pos: Vec3<Fp>,
    pub dir: Vec3<Fp>,
}

#[derive(Copy, Clone, Debug)]
pub struct Vertex<P, A> {
    pub pos: P,
    pub attr: A,
}

impl<A> Vertex<Vec3<Fp>, A> {
    #[inline(always)]
    pub fn is_clipped_by(&self, plane: &Plane) -> bool {
        (self.pos - plane.pos).dot(plane.dir) < Fp::zero()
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
