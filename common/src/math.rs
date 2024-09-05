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
