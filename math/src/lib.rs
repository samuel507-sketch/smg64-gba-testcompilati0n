#![feature(
    generic_const_exprs,
    inline_const,
    const_fn_floating_point_arithmetic,
    const_trait_impl,
    effects
)]
#![allow(incomplete_features)]
#![cfg_attr(not(test), no_std)]

use core::ops::{Add, Div, Mul, Neg, Rem, Sub};
use num_traits::{cast, real::Real, Euclid, Num, One, Zero};

pub trait FixedRepr:
    Sized
    + Copy
    + Add<Self, Output = Self>
    + Sub<Self, Output = Self>
    + Mul<Self, Output = Self>
    + Div<Self, Output = Self>
    + Rem<Self, Output = Self>
    + Neg<Output = Self>
    + PartialEq
    + Eq
{
    const ZERO: Self;
    const ONE: Self;
    const BITS: i64;
    type Bits: Copy;

    fn shl(self, n: i64) -> Self;
    fn shr(self, n: i64) -> Self;
    fn shr_const<const N: i64>(self) -> Self;
    fn to_bits(self) -> Self::Bits;
    fn from_bits(bits: Self::Bits) -> Self;
}

macro_rules! impl_fixed_repr {
    ($ty:ty, $bits:ty, $BITS:expr) => {
        impl FixedRepr for $ty {
            const ZERO: Self = 0;
            const ONE: Self = 1;
            const BITS: i64 = $BITS;
            type Bits = $bits;

            #[inline]
            fn shl(self, n: i64) -> Self {
                self << n
            }
            #[inline]
            fn shr(self, n: i64) -> Self {
                self >> n
            }
            #[inline]
            fn shr_const<const N: i64>(self) -> Self {
                if const { N > 0 } {
                    self >> N
                } else if const { N < 0 } {
                    self << -N
                } else {
                    self
                }
            }
            #[inline]
            fn to_bits(self) -> Self::Bits {
                <$bits>::from_le_bytes(self.to_le_bytes())
            }
            #[inline]
            fn from_bits(bits: Self::Bits) -> Self {
                <$ty>::from_le_bytes(bits.to_le_bytes())
            }
        }

        impl<const N: i64> F<$ty, N> {
            #[inline]
            pub const fn from_degrees(x: f32) -> Self {
                Self::from_f32(x * const { 1.0 / 360.0 })
            }
            #[inline]
            pub const fn from_radians(x: f32) -> Self {
                Self::from_f32(x * const { 1.0 / core::f32::consts::TAU })
            }

            // Cast a 32-bit floating-point number to a fixed-point number.
            #[inline]
            pub const fn from_f32(x: f32) -> Self {
                F((x * (1 << N) as f32) as $ty)
            }

            // Cast a fixed-point number to a 32-bit floating-point number.
            #[inline]
            pub const fn to_f32(self) -> f32 {
                self.0 as f32 * const { 1.0 / (1 << N) as f32 }
            }

            #[inline]
            pub const fn trunc_euclid(self) -> Self {
                F(self.int() << N)
            }
            #[inline]
            pub const fn fract_euclid(self) -> Self {
                F(<$ty>::from_bits(self.0.to_bits() % (1 << N)))
            }

            #[inline]
            pub const fn div_euclid_l2(self, div: u32) -> Self {
                F(self.0 >> div)
            }
        }

        impl<const N: i64> From<f32> for F<$ty, N> {
            fn from(x: f32) -> Self {
                Self::from_f32(x)
            }
        }
        impl<const N: i64> From<F<$ty, N>> for f32 {
            fn from(x: F<$ty, N>) -> Self {
                F::<$ty, N>::to_f32(x)
            }
        }

        impl<const N: i64> cast::ToPrimitive for F<$ty, N> {
            fn to_i64(&self) -> Option<i64> {
                self.int().to_i64()
            }
            fn to_u64(&self) -> Option<u64> {
                self.int().to_u64()
            }
        }

        impl<const N: i64> Num for F<$ty, N> {
            type FromStrRadixErr = ();
            fn from_str_radix(_s: &str, _radix: u32) -> Result<Self, Self::FromStrRadixErr> {
                todo!()
            }
        }

        impl<const N: i64> cast::NumCast for F<$ty, N> {
            fn from<T: cast::ToPrimitive>(x: T) -> Option<Self> {
                x.to_f32().map(Self::from_f32)
            }
        }

        impl<const N: i64> Euclid for F<$ty, N> {
            fn div_euclid(&self, other: &Self) -> Self {
                F(self.0.div_euclid(other.0).shl(N))
            }
            fn rem_euclid(&self, other: &Self) -> Self {
                F(self.0.rem_euclid(other.0))
            }
        }

        impl<const N: i64> Real for F<$ty, N> {
            fn min_value() -> Self {
                F(<$ty>::min_value())
            }
            fn min_positive_value() -> Self {
                F(1)
            }
            fn max_value() -> Self {
                F(<$ty>::max_value())
            }
            fn floor(self) -> Self {
                F(self.0 >> N << N)
            }
            fn ceil(self) -> Self {
                F((self.0 + ((1 << N) - 1)) >> N << N)
            }
            fn trunc(self) -> Self {
                F((self.0 + if self.0 < 0 { ((1 << N) - 1) } else { 0 }) >> N << N)
            }
            fn fract(self) -> Self {
                F(self.0 % (1 << N))
            }
            fn epsilon() -> Self {
                Self::min_positive_value()
            }
            fn round(self) -> Self {
                let frac = ((self.0.to_bits().rotate_left(1) ^ 1) & ((1 << (N + 1)) - 1));

                // println!("Mask = {:b}", ((1 << (N + 1)) - 1));
                // println!("Test = {:b}", (1 << (N + 1) - 1));
                // println!("frac = {:b}", frac);
                // if frac > (1 << (N + 1) - 1) {
                //     self.ceil()
                // } else {
                //     self.floor()
                // }

                let frac = self.0.to_bits() & ((1 << N) - 1);
                let sign = self.0.to_bits() >> (<$ty>::BITS - 1);
                if frac >= (1 << N - 1) + sign {
                    self.ceil()
                } else {
                    self.floor()
                }
            }

            fn abs(self) -> Self {
                todo!()
            }
            fn signum(self) -> Self {
                todo!()
            }
            fn is_sign_positive(self) -> bool {
                self.0 >= 0
            }
            fn is_sign_negative(self) -> bool {
                self.0 <= 0
            }
            fn mul_add(self, _: Self, _: Self) -> Self {
                todo!()
            }
            fn recip(self) -> Self {
                todo!()
            }
            fn powi(self, _: i32) -> Self {
                todo!()
            }
            fn powf(self, _: Self) -> Self {
                todo!()
            }
            fn sqrt(self) -> Self {
                todo!()
            }
            fn exp(self) -> Self {
                todo!()
            }
            fn exp2(self) -> Self {
                todo!()
            }
            fn ln(self) -> Self {
                todo!()
            }
            fn log(self, _: Self) -> Self {
                todo!()
            }
            fn log2(self) -> Self {
                todo!()
            }
            fn log10(self) -> Self {
                todo!()
            }
            fn to_degrees(self) -> Self {
                todo!()
            }
            fn to_radians(self) -> Self {
                todo!()
            }
            fn max(self, _: Self) -> Self {
                todo!()
            }
            fn min(self, _: Self) -> Self {
                todo!()
            }
            fn abs_sub(self, _: Self) -> Self {
                todo!()
            }
            fn cbrt(self) -> Self {
                todo!()
            }
            fn hypot(self, _: Self) -> Self {
                todo!()
            }
            fn sin(self) -> Self {
                todo!()
            }
            fn cos(self) -> Self {
                todo!()
            }
            fn tan(self) -> Self {
                todo!()
            }
            fn asin(self) -> Self {
                todo!()
            }
            fn acos(self) -> Self {
                todo!()
            }
            fn atan(self) -> Self {
                todo!()
            }
            fn atan2(self, _: Self) -> Self {
                todo!()
            }
            fn sin_cos(self) -> (Self, Self) {
                todo!()
            }
            fn exp_m1(self) -> Self {
                todo!()
            }
            fn ln_1p(self) -> Self {
                todo!()
            }
            fn sinh(self) -> Self {
                todo!()
            }
            fn cosh(self) -> Self {
                todo!()
            }
            fn tanh(self) -> Self {
                todo!()
            }
            fn asinh(self) -> Self {
                todo!()
            }
            fn acosh(self) -> Self {
                todo!()
            }
            fn atanh(self) -> Self {
                todo!()
            }
        }
    };
}

impl_fixed_repr!(i16, u16, 16);
impl_fixed_repr!(i32, u32, 32);
impl_fixed_repr!(i64, u64, 64);

pub type F32 = F<i32>;
pub type F16 = F<i16>;

#[derive(Copy, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct F<T = i32, const N: i64 = 8>(T);

impl<T: FixedRepr, const N: i64> F<T, N> {
    /// Cast this fixed-point number to another representation using the same number of fractional bits.
    #[inline]
    pub fn cast<U>(self) -> F<U, N>
    where
        T: Copy + cast::AsPrimitive<U>,
        U: Copy + 'static,
    {
        F(self.0.clone().as_())
    }

    #[inline]
    pub fn conv<const M: i64>(self) -> F<T, M>
    where
        [(); { N - M } as usize]:,
    {
        F(self.0.shr_const::<{ N - M }>())
    }

    /// Multiply two fixed-point numbers together *without* shifting the result's fractional bits.
    #[inline]
    pub fn mul_raw<const M: i64>(self, other: F<T, M>) -> F<T, { N + M }>
    where
        [(); (N + M) as usize]:,
    {
        F(self.0 * other.0)
    }

    /// Divide two fixed-point numbers together *without* shifting the result's fractional bits.
    #[inline]
    pub fn div_raw<const M: i64>(self, other: F<T, M>) -> F<T, { N - M }>
    where
        [(); (N - M) as usize]:,
    {
        F(self.0 / other.0)
    }

    #[inline]
    pub const fn int(self) -> T {
        self.0.shr_const::<N>()
    }
}

impl<T: FixedRepr, const N: i64> Zero for F<T, N> {
    fn zero() -> Self {
        Self(T::ZERO.shl(N))
    }
    fn is_zero(&self) -> bool {
        self.0 == T::ZERO.shr_const::<N>()
    }
}

impl<T: FixedRepr, const N: i64> One for F<T, N> {
    fn one() -> Self {
        Self(T::ONE.shl(N))
    }
}

impl<T: FixedRepr, const N: i64> Neg for F<T, N> {
    type Output = Self;
    fn neg(self) -> Self::Output {
        F(-self.0)
    }
}

impl<T: FixedRepr, const N: i64> Add for F<T, N> {
    type Output = Self;
    fn add(self, other: Self) -> Self::Output {
        F(self.0 + other.0)
    }
}

impl<T: FixedRepr, const N: i64> Sub for F<T, N> {
    type Output = Self;
    fn sub(self, other: Self) -> Self::Output {
        F(self.0 - other.0)
    }
}

impl<T: FixedRepr, const N: i64, const M: i64> Mul<F<T, M>> for F<T, N> {
    type Output = Self;
    fn mul(self, other: F<T, M>) -> Self::Output {
        F((self.0 * other.0).shr(M))
    }
}

impl<T: FixedRepr, const N: i64, const M: i64> Div<F<T, M>> for F<T, N> {
    type Output = Self;
    fn div(self, other: F<T, M>) -> Self::Output {
        F((self.0 / other.0).shl(M))
    }
}

impl<T: FixedRepr, const N: i64> Rem for F<T, N> {
    type Output = Self;
    fn rem(self, other: Self) -> Self::Output {
        F(self.0 % other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        let x = F32::from(1.5);
        let y = F16::from(3.5);
        let z = (x * y.cast().conv::<1>()).to_f32();
        assert_eq!(z, 5.25);
    }

    fn test_unary(f: impl Fn(F32) -> F32, g: impl Fn(f32) -> f32) {
        let cases = [
            2.0, -2.0, 2.25, -2.25, 2.75, -2.75, 3.0, -3.0, 2.515625, -2.515625, 2.484375,
            -2.484375, 2.5, -2.5,
        ];
        for case in cases {
            assert_eq!(f(F32::from(case)).to_f32(), g(case), "input: {case}");
        }
    }

    #[test]
    fn trunc() {
        test_unary(F32::trunc, f32::trunc)
    }
    #[test]
    fn fract() {
        test_unary(F32::fract, f32::fract)
    }
    #[test]
    fn floor() {
        test_unary(F32::floor, f32::floor)
    }
    #[test]
    fn ceil() {
        test_unary(F32::ceil, f32::ceil)
    }
    #[test]
    fn round() {
        test_unary(F32::round, f32::round)
    }

    #[test]
    fn trunc_euclid() {
        test_unary(F32::trunc_euclid, |x| x.div_euclid(1.0))
    }
    #[test]
    fn fract_euclid() {
        test_unary(F32::fract_euclid, |x| x.rem_euclid(1.0))
    }

    fn test_binary(f: impl Fn(F32, F32) -> F32, g: impl Fn(f32, f32) -> f32) {
        let cases = [
            (3.0, 1.0),
            (3.0, 2.0),
            (3.0, 2.25),
            (3.25, 2.0),
            (3.25, 2.25),
            (-3.0, 1.0),
            (-3.0, 2.0),
            (-3.0, 2.25),
            (-3.25, 2.0),
            (-3.25, 2.25),
        ];
        for (case0, case1) in cases {
            assert_eq!(
                f(F32::from(case0), F32::from(case1)).to_f32(),
                g(case0, case1),
                "input: {case0}, {case1}"
            );
        }
    }

    #[test]
    fn div_euclid() {
        test_binary(|x, y| x.div_euclid(&y), f32::div_euclid)
    }
    #[test]
    fn rem_euclid() {
        test_binary(|x, y| x.rem_euclid(&y), f32::rem_euclid)
    }
}

#[no_mangle]
pub fn round(x: F32) -> F32 {
    x.round()
}

#[no_mangle]
pub fn fract(x: F32) -> F32 {
    x.fract()
}

#[no_mangle]
pub fn trunc_euclid(x: F32) -> F32 {
    x.trunc_euclid()
}

#[no_mangle]
pub fn fract_euclid(x: F32) -> F32 {
    x.fract_euclid()
}

#[no_mangle]
pub fn div(x: F32) -> F32 {
    x / F32::from(8.0)
}

#[no_mangle]
pub fn div_euclid(x: F32) -> F32 {
    x.div_euclid(&F32::from(8.0))
}

#[no_mangle]
pub fn div_euclid_l2(x: F32) -> F32 {
    x.div_euclid_l2(3)
}

#[no_mangle]
pub fn rem(x: F32) -> F32 {
    x % F32::from(8.0)
}

#[no_mangle]
pub fn rem_euclid(x: F32) -> F32 {
    x.rem_euclid(&F32::from(8.0))
}
