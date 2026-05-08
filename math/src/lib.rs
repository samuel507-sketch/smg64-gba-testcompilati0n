#![feature(
    generic_const_exprs,
    inline_const,
    const_fn_floating_point_arithmetic,
    const_trait_impl,
    generic_const_items,
    core_intrinsics
)]
#![allow(incomplete_features, internal_features)]
#![cfg_attr(not(test), no_std)]

pub mod transform;

use core::{f32::consts::TAU, intrinsics::likely};
use num_traits::cast;
use serde::{Deserialize, Serialize};
use vek::{approx::AbsDiffEq, *};

pub use vek;

pub const trait FixedRepr:
    Sized
    + Copy
    + core::ops::Add<Self, Output = Self>
    + core::ops::Sub<Self, Output = Self>
    + core::ops::Mul<Self, Output = Self>
    + core::ops::Div<Self, Output = Self>
    + core::ops::Rem<Self, Output = Self>
    + core::ops::Shl<i64, Output = Self>
    + core::ops::Shr<i64, Output = Self>
    + core::ops::Neg<Output = Self>
    + PartialEq
    + Eq
{
    const ZERO: Self;
    const ONE: Self;
    const BITS: i64;
    type Bits: Copy;

    fn shr_const<const N: i64>(self) -> Self;
    fn to_bits(self) -> Self::Bits;
    fn from_bits(bits: Self::Bits) -> Self;

    fn div<const N: i64, const M: i64>(x: F<Self, N>, y: F<Self, M>) -> F<Self, N>;
    fn div_euclid<const N: i64, const M: i64>(x: F<Self, N>, y: F<Self, M>) -> F<Self, N>;
}

const fn generate_sincos_lut<const SIZE: usize>() -> [Vec2<i16>; 1 << SIZE]
where
    [(); 1 << SIZE]:,
{
    let mut arr = [Vec2::new(0, 0); 1 << SIZE];
    let mut i = 0;
    while i < 1 << SIZE {
        const fn sincos(is_sin: bool, x: f32) -> f32 {
            let (mut fraction, mut current_fac) = if is_sin { (x, 1.0) } else { (1.0, 0.0) };

            let neg_x_squared = -(x * x);

            let mut sum = 0.0;
            let mut i = 0;
            while i < 25 {
                let calculated = fraction;
                fraction *= neg_x_squared;
                fraction /= (current_fac + 1.0) * (current_fac + 2.0);
                current_fac += 2.0;
                sum += calculated;
                i += 1;
            }
            sum
        }

        arr[i] = Vec2::new(
            (sincos(true, i as f32 / (1 << SIZE) as f32 * TAU) * (1 << 8) as f32) as i16,
            (sincos(false, i as f32 / (1 << SIZE) as f32 * TAU) * (1 << 8) as f32) as i16,
        );
        i += 1;
    }
    arr
}

macro_rules! impl_fixed_repr {
    ($ty:ty, $bits:ty, $BITS:expr, $high_ty:ty) => {
        impl const FixedRepr for $ty {
            const ZERO: Self = 0;
            const ONE: Self = 1;
            const BITS: i64 = $BITS;
            type Bits = $bits;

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

            #[inline]
            fn div<const N: i64, const M: i64>(x: F<Self, N>, y: F<Self, M>) -> F<Self, N> {
                x.div(y)
            }
            #[inline]
            fn div_euclid<const N: i64, const M: i64>(x: F<Self, N>, y: F<Self, M>) -> F<Self, N> {
                x.div_euclid(y)
            }
        }

        impl<const N: i64> F<$ty, N> {
            #[inline]
            pub const fn zero() -> Self {
                Self(0 << N)
            }

            #[inline]
            pub const fn one() -> Self {
                Self(1 << N)
            }

            #[inline]
            pub const fn from_degrees(x: f32) -> Self {
                Self::from_f32(x * const { 1.0 / 360.0 })
            }
            #[inline]
            pub const fn from_radians(x: f32) -> Self {
                Self::from_f32(x * const { 1.0 / TAU })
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
            pub const fn from_int(x: $ty) -> Self {
                Self(x << N)
            }

            #[inline]
            pub const fn int(self) -> $ty {
                self.0 >> N
            }

            #[inline]
            pub const fn to_bits(self) -> $bits {
                <$bits>::from_le_bytes(self.0.to_le_bytes())
            }

            #[inline]
            pub const fn from_raw<const M: i64>(x: $ty) -> Self {
                if const { N > M } {
                    Self(x << (N - M))
                } else if const { N < M } {
                    Self(x >> (M - N))
                } else {
                    Self(x)
                }
            }

            #[inline]
            pub const fn to_raw<const M: i64>(self) -> $ty {
                if const { N > M } {
                    self.0 >> (N - M)
                } else if const { N < M } {
                    self.0 << (M - N)
                } else {
                    self.0
                }
            }

            #[inline]
            #[track_caller]
            pub const fn shl(self, n: i64) -> Self {
                Self(self.0 << n)
            }
            #[inline]
            #[track_caller]
            pub const fn shr(self, n: i64) -> Self {
                Self(self.0 >> n)
            }

            #[inline]
            pub const fn min_value() -> Self {
                F(<$ty>::MIN)
            }
            #[inline]
            pub const fn max_value() -> Self {
                F(<$ty>::MAX)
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
            pub const fn floor(self) -> Self {
                F(self.0 >> N << N)
            }
            #[inline]
            pub const fn ceil(self) -> Self {
                F((self.0 + ((1 << N) - 1)) >> N << N)
            }
            #[inline]
            pub const fn trunc(self) -> Self {
                F((self.0 + if self.0 < 0 { ((1 << N) - 1) } else { 0 }) >> N << N)
            }
            #[inline]
            pub const fn fract(self) -> Self {
                F(self.0 % (1 << N))
            }

            #[inline]
            pub const fn round(self) -> Self {
                // let frac = ((self.0.to_bits().rotate_left(1) ^ 1) & ((1 << (N + 1)) - 1));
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

            #[inline]
            pub const fn abs(self) -> Self {
                if self.0 < 0 {
                    Self(-self.0)
                } else {
                    self
                }
            }

            #[inline]
            pub const fn signum(self) -> Self {
                if self.0 > 0 {
                    Self::one()
                } else if self.0 < 0 {
                    Self(-Self::one().0)
                } else {
                    Self::zero()
                }
            }

            const fn generate_recip_lut<const M: i64, const SIZE: usize>() -> [F<$ty, M>; 2 << SIZE]
            where
                [(); 2 << SIZE]:,
            {
                let mut arr = [F(0); 2 << SIZE];
                let mut i = 0;
                while i < 2 << SIZE {
                    arr[i] = F::<$ty, M>::from_f32(
                        (1 << N) as f32 / (i as f32 - (1 << SIZE) as f32),
                    );
                    i += 1;
                }
                arr
            }

            #[inline]
            #[track_caller]
            pub const fn recip_prec<const M: i64, const SIZE: usize>(self) -> F<$ty, M>
            where
                [(); 2 << SIZE]:,
            {
                if self.0 <= -(1 << SIZE) || self.0 >= (1 << SIZE) {
                    F(0)
                } else {
                    let offset = ((1 << SIZE) + self.0 as isize) as usize;
                    let lut = const { Self::generate_recip_lut::<M, SIZE>() };
                    lut[offset]
                }
            }

            #[inline]
            #[track_caller]
            pub unsafe fn recip_prec_unchecked<const M: i64, const SIZE: usize>(self) -> F<$ty, M>
            where
                [(); 2 << SIZE]:,
            {
                let offset = ((1 << SIZE) + self.0 as isize) as usize;
                let lut = const { Self::generate_recip_lut::<M, SIZE>() };
                *lut.get_unchecked(offset)
            }

            #[inline]
            #[track_caller]
            pub const fn recip(self) -> Self {
                self.recip_prec::<N, 14>()
            }

            #[inline]
            pub const fn add(self, other: Self) -> Self {
                F(self.0 + other.0)
            }

            #[inline]
            pub const fn mul<const M: i64>(self, other: F<$ty, M>) -> Self {
                F((self.0 * other.0) >> M)
            }

            // Perform a multiplication, but pre-shift the lhs to avoid overflows at the cost of precision.
            #[inline]
            pub const fn mul_pre_shift<const M: i64>(self, other: F<$ty, M>) -> Self {
                F((self.0 >> M) * other.0)
            }

            #[inline]
            #[track_caller]
            pub const fn div<const M: i64>(self, other: F<$ty, M>) -> Self {
                // `div_euclid` is used here because it's faster
                F(self.shl(M).0.div_euclid(other.0))
            }

            #[inline]
            #[track_caller]
            pub const fn div_euclid<const M: i64>(self, other: F<$ty, M>) -> Self {
                F(self.0.div_euclid(other.0)).shl(M)
            }

            #[inline]
            #[track_caller]
            pub const fn rem_euclid(self, other: Self) -> Self {
                F(self.0.rem_euclid(other.0))
            }

            /// Perform a multiplication, with `O` extra bits of range at the cost of precision.
            #[inline]
            pub const fn mul_extend<const M: i64, const O: i64>(self, other: F<$ty, M>) -> Self {
                const fn check<const O: i64>() {
                    assert!(O % 2 == 0, "extra range bits must be divisible by 2");
                }
                let _ = const { check::<O>() };

                let lhs = self.0 >> (O / 2);
                let rhs = other.0 >> (O / 2);
                F(lhs * rhs).shr(const { M - O })
            }

            /// Perform a division, with `M` extra bits of range at the cost of precision.
            #[inline]
            #[track_caller]
            pub const fn div_extend<const M: i64>(self, other: Self) -> Self {
                const fn check<const M: i64>() {
                    assert!(M % 2 == 0, "extra range bits must be divisible by 2");
                }
                let _ = const { check::<M>() };

                let lhs = self.0 << (M / 2);
                let rhs = other.0 >> (M / 2);
                F(lhs / rhs).shl(const { N - M })
            }

            /// Perform a euclidean division, with `M` extra bits of range at the cost of precision.
            #[inline]
            #[track_caller]
            pub const fn div_euclid_extend<const M: i64>(self, other: Self) -> Self {
                const fn check<const M: i64>() {
                    assert!(M % 2 == 0, "extra range bits must be divisible by 2");
                }
                let _ = const { check::<M>() };

                let lhs = self.0 << (M / 2);
                let rhs = other.0 >> (M / 2);
                F(lhs.div_euclid(rhs)).shl(const { N - M })
            }

            #[inline]
            pub const fn mul_add(self, a: Self, b: Self) -> Self {
                self.mul(a).add(b)
            }

            #[inline]
            #[track_caller]
            pub const fn powi(self, mut x: i32) -> Self {
                if likely(x >= 0) {
                    let mut acc = Self::one();
                    while x != 0 {
                        acc = acc.mul(self);
                        x -= 1;
                    }
                    acc
                } else {
                    let mut acc = Self::one();
                    while x != 0 {
                        acc = acc.mul(self);
                        x += 1;
                    }
                    acc.recip()
                }
            }

            #[inline]
            #[track_caller]
            pub fn sqrt_fast(self) -> F<$ty, N> {
                #[repr(align(4))]
                pub struct Align<T>(pub T);
                const LUT: Align<[u8; 8192]> = Align(*include_bytes!("../lut_sqrt.data"));
                const _: () = assert!(core::mem::size_of::<[i16; 4096]>() == LUT.0.len());

                let lut = bytemuck::try_from_bytes::<[i16; 4096]>(&LUT.0[..])
                    .unwrap_or_else(|_| unsafe { core::hint::unreachable_unchecked() });

                let mut scale = 0;
                let mut x = if self.0 < 0 {
                    panic!("square root of negative number ({})", self.0);
                } else {
                    self.0
                };
                while x >= lut.len() as $ty {
                    x >>= 4;
                    scale += 2;
                }

                Self(lut[x as usize] as $ty << scale << const { N / 2 } >> 8)
            }

            #[inline]
            #[track_caller]
            pub fn sqrt(self) -> Self {
                self.sqrt_fast()
                // // TODO: Make this faster
                // use num_traits::Float;
                // Self::from_f32(self.to_f32().sqrt())
            }

            #[inline]
            pub const fn sin_cos(self) -> Vec2<Self> {
                const SIZE: usize = 10;
                const PREC: i64 = 6;
                let scale = F::<$ty, { SIZE as i64 }>::from_f32(
                    const { (1 << SIZE) as f32 / (1 << N) as f32 * (1 << PREC) as f32 / TAU },
                );
                let offset = (self.mul(scale).shr(PREC).0.to_bits() as usize).rem_euclid(1 << SIZE);
                // TODO: Why can't we use `SIZE` here too?
                let lut = const {
                    generate_sincos_lut::<10 /*SIZE*/>()
                };
                let out = lut[offset];
                Vec2::new(
                    Self((out.x as $ty) << (N - 8)),
                    Self((out.y as $ty) << (N - 8)),
                )
            }

            #[inline]
            pub const fn sin(self) -> Self {
                self.sin_cos().x
            }

            #[inline]
            pub const fn cos(self) -> Self {
                self.sin_cos().y
            }

            #[inline]
            pub fn atan2(self, y: Self) -> Self {
                // self.atan2_fast(y)
                // TODO: Make this faster
                use num_traits::Float;
                Self::from_f32(self.to_f32().atan2(y.to_f32()))
            }

            #[inline]
            pub fn powf(self, x: Self) -> Self {
                // (x * self.ln()).exp()
                // TODO: Make this faster
                use num_traits::Float;
                Self::from_f32(self.to_f32().powf(x.to_f32()))
            }

            #[inline]
            pub fn atan2_fast(self, y: Self) -> Self {
                #[repr(align(4))]
                pub struct Align<T>(pub T);
                const LUT: Align<[u8; 8192]> = Align(*include_bytes!("../lut_atan2.data"));
                const _: () = assert!(core::mem::size_of::<[[i16; 64]; 64]>() == LUT.0.len());

                let lut = bytemuck::try_from_bytes::<[[i16; 64]; 64]>(&LUT.0[..])
                    .unwrap_or_else(|_| unsafe { core::hint::unreachable_unchecked() });

                let mut scale = self.0.abs().max(y.0.abs());
                let (mut x, mut y) = (self.0, y.0);

                while scale >= 32 {
                    x >>= 1;
                    y >>= 1;
                    scale >>= 1;
                }

                Self(unsafe { *lut.get_unchecked((x + 32) as usize).get_unchecked((y + 32) as usize) as $ty << (N - 12) })
            }
        }

        impl<const N: i64> From<$ty> for F<$ty, N> {
            #[inline]
            fn from(x: $ty) -> Self {
                Self::from_int(x)
            }
        }

        impl<const N: i64> From<f32> for F<$ty, N> {
            #[inline]
            fn from(x: f32) -> Self {
                Self::from_f32(x)
            }
        }
        impl<const N: i64> From<F<$ty, N>> for f32 {
            #[inline]
            fn from(x: F<$ty, N>) -> Self {
                F::<$ty, N>::to_f32(x)
            }
        }

        impl<const N: i64> approx::AbsDiffEq for F<$ty, N> {
            type Epsilon = Self;
            fn default_epsilon() -> Self::Epsilon { Self(3) }
            fn abs_diff_eq(&self, other: &Self, epsilon: Self::Epsilon) -> bool {
                (*self - *other).abs() <= epsilon
            }
        }

        impl<const N: i64> approx::RelativeEq for F<$ty, N> {
            fn default_max_relative() -> Self::Epsilon {
                Self::default_epsilon()
            }
            fn relative_eq(
                &self,
                other: &Self,
                epsilon: Self::Epsilon,
                max_relative: Self::Epsilon,
            ) -> bool {
                self.abs_diff_eq(other, max_relative)
            }
        }

        impl<const N: i64> core::ops::Mul<$ty> for F<$ty, N> {
            type Output = Self;
            #[inline]
            fn mul(self, other: $ty) -> Self::Output {
                F(self.0 * other)
            }
        }

        impl<const N: i64> core::ops::MulAssign<$ty> for F<$ty, N> {
            #[inline]
            fn mul_assign(&mut self, other: $ty) {
                *self = *self * other;
            }
        }

        impl<const N: i64> core::ops::Div<$ty> for F<$ty, N> {
            type Output = Self;
            #[inline]
            #[track_caller]
            fn div(self, other: $ty) -> Self::Output {
                F(self.0.div_euclid(other))
            }
        }

        impl<const N: i64> core::ops::DivAssign<$ty> for F<$ty, N> {
            #[inline]
            #[track_caller]
            fn div_assign(&mut self, other: $ty) {
                *self = *self / other;
            }
        }

        impl<const N: i64> core::ops::Shl<i64> for F<$ty, N> {
            type Output = Self;
            #[inline]
            #[track_caller]
            fn shl(self, other: i64) -> Self::Output {
                F(self.0 << other)
            }
        }

        impl<const N: i64> core::ops::Shr<i64> for F<$ty, N> {
            type Output = Self;
            #[inline]
            #[track_caller]
            fn shr(self, other: i64) -> Self::Output {
                F(self.0 >> other)
            }
        }

        impl<const N: i64> Lerp<Self> for F<$ty, N> {
            type Output = Self;
            #[inline]
            fn lerp_unclamped(from: Self, to: Self, factor: Self) -> Self::Output {
                Self::mul_add(factor, to - from, from)
            }
        }

        impl<const N: i64> cast::ToPrimitive for F<$ty, N> {
            #[inline]
            fn to_i64(&self) -> Option<i64> {
                self.int().to_i64()
            }
            #[inline]
            fn to_u64(&self) -> Option<u64> {
                self.int().to_u64()
            }
        }

        impl<const N: i64> num_traits::Num for F<$ty, N> {
            type FromStrRadixErr = ();
            fn from_str_radix(_s: &str, _radix: u32) -> Result<Self, Self::FromStrRadixErr> {
                todo!()
            }
        }

        impl<const N: i64> cast::NumCast for F<$ty, N> {
            #[inline]
            fn from<T: cast::ToPrimitive>(x: T) -> Option<Self> {
                x.to_f32().map(Self::from_f32)
            }
        }

        impl<const N: i64> num_traits::Euclid for F<$ty, N> {
            #[inline]
            #[track_caller]
            fn div_euclid(&self, other: &Self) -> Self {
                (*self).div_euclid(*other)
            }
            #[inline]
            #[track_caller]
            fn rem_euclid(&self, other: &Self) -> Self {
                (*self).rem_euclid(*other)
            }
        }

        impl<const N: i64> num_traits::MulAdd for F<$ty, N> {
            type Output = Self;
            #[inline]
            fn mul_add(self, a: Self, b: Self) -> Self {
                self.mul_add(a, b)
            }
        }

        impl<const N: i64> num_traits::real::Real for F<$ty, N> {
            #[inline]
            fn min_value() -> Self {
                F(<$ty>::min_value())
            }
            #[inline]
            fn min_positive_value() -> Self {
                F(1)
            }
            #[inline]
            fn max_value() -> Self {
                Self::max_value()
            }
            #[inline]
            fn floor(self) -> Self {
                self.floor()
            }
            #[inline]
            fn ceil(self) -> Self {
                self.ceil()
            }
            #[inline]
            fn trunc(self) -> Self {
                self.trunc()
            }
            #[inline]
            fn fract(self) -> Self {
                self.fract()
            }
            fn epsilon() -> Self {
                Self::min_positive_value()
            }
            #[inline]
            fn round(self) -> Self {
                self.round()
            }
            #[inline]
            fn abs(self) -> Self {
                self.abs()
            }
            #[inline]
            fn signum(self) -> Self {
                self.signum()
            }
            #[inline]
            fn is_sign_positive(self) -> bool {
                self.0 >= 0
            }
            #[inline]
            fn is_sign_negative(self) -> bool {
                self.0 <= 0
            }
            #[inline]
            fn mul_add(self, a: Self, b: Self) -> Self {
                self.mul_add(a, b)
            }
            #[inline]
            #[track_caller]
            fn recip(self) -> Self {
                self.recip()
            }
            #[inline]
            #[track_caller]
            fn powi(self, x: i32) -> Self {
                self.powi(x)
            }
            #[inline]
            #[track_caller]
            fn powf(self, x: Self) -> Self { self.powf(x) }
            #[inline]
            fn max(self, rhs: Self) -> Self {
                Ord::max(self, rhs)
            }
            #[inline]
            fn min(self, rhs: Self) -> Self {
                Ord::min(self, rhs)
            }
            #[inline]
            #[track_caller]
            fn sin(self) -> Self {
                self.sin()
            }
            #[inline]
            #[track_caller]
            fn cos(self) -> Self {
                self.cos()
            }
            #[inline]
            #[track_caller]
            fn sqrt(self) -> Self {
                self.sqrt()
            }
            #[inline]
            #[track_caller]
            fn atan2(self, y: Self) -> Self { self.atan2(y) }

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
            fn abs_sub(self, _: Self) -> Self {
                todo!()
            }
            fn cbrt(self) -> Self {
                todo!()
            }
            fn hypot(self, _: Self) -> Self {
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

impl_fixed_repr!(i16, u16, 16, i32);
impl_fixed_repr!(i32, u32, 32, i64);
impl_fixed_repr!(i64, u64, 64, i128);

#[derive(
    Copy,
    Clone,
    Default,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    bytemuck::Pod,
    bytemuck::Zeroable,
    Serialize,
    Deserialize,
)]
#[serde(
    bound = "T: Clone, F<T, N>: From<f32>, f32: From<F<T, N>>",
    from = "f32",
    into = "f32"
)]
#[repr(transparent)]
pub struct F<T = i32, const N: i64 = 8>(T);

pub type F32 = F<i32>;
pub type F16 = F<i16>;

impl<T: FixedRepr, const N: i64> F<T, N> {
    pub const FRAC: i64 = N;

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
    pub fn conv<const M: i64>(self) -> F<T, M> {
        F(if N > M {
            self.0.shr(N - M)
        } else if M > N {
            self.0.shl(M - N)
        } else {
            self.0
        })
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
    #[track_caller]
    pub fn div_raw<const M: i64>(self, other: F<T, M>) -> F<T, { N - M }>
    where
        [(); (N - M) as usize]:,
    {
        F(self.0 / other.0)
    }
}

impl<T: FixedRepr, const N: i64> num_traits::Zero for F<T, N> {
    #[inline]
    fn zero() -> Self {
        Self(T::ZERO << N)
    }
    #[inline]
    fn is_zero(&self) -> bool {
        self.0 == T::ZERO.shr_const::<N>()
    }
}

impl<T: FixedRepr, const N: i64> num_traits::One for F<T, N> {
    #[inline]
    fn one() -> Self {
        Self(T::ONE << N)
    }
}

impl<T: FixedRepr, const N: i64> core::ops::Neg for F<T, N> {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self::Output {
        F(-self.0)
    }
}

impl<T: FixedRepr, const N: i64> core::ops::Add for F<T, N> {
    type Output = Self;
    #[track_caller]
    #[inline]
    fn add(self, other: Self) -> Self::Output {
        F(self.0 + other.0)
    }
}

impl<T: FixedRepr, const N: i64> core::ops::AddAssign for F<T, N> {
    #[track_caller]
    #[inline]
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl<T: FixedRepr, const N: i64> core::ops::RemAssign for F<T, N> {
    #[track_caller]
    #[inline]
    fn rem_assign(&mut self, other: Self) {
        *self = *self % other;
    }
}

impl<T: FixedRepr, const N: i64> core::ops::Sub for F<T, N> {
    type Output = Self;
    #[track_caller]
    #[inline]
    fn sub(self, other: Self) -> Self::Output {
        F(self.0 - other.0)
    }
}

impl<T: FixedRepr, const N: i64> core::ops::SubAssign for F<T, N> {
    #[track_caller]
    #[inline]
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
    }
}

impl<T: FixedRepr, const N: i64, const M: i64> core::ops::Mul<F<T, M>> for F<T, N> {
    type Output = Self;
    #[track_caller]
    #[inline]
    fn mul(self, other: F<T, M>) -> Self::Output {
        F((self.0 * other.0).shr(M))
    }
}

impl<T: FixedRepr, const N: i64, const M: i64> core::ops::MulAssign<F<T, M>> for F<T, N> {
    #[track_caller]
    #[inline]
    fn mul_assign(&mut self, other: F<T, M>) {
        *self = *self * other;
    }
}

impl<T: FixedRepr, const N: i64, const M: i64> core::ops::Div<F<T, M>> for F<T, N> {
    type Output = Self;
    #[track_caller]
    #[inline]
    fn div(self, other: F<T, M>) -> Self::Output {
        <T as FixedRepr>::div(self, other)
    }
}

impl<T: FixedRepr, const N: i64> core::ops::Rem for F<T, N> {
    type Output = Self;
    #[track_caller]
    #[inline]
    fn rem(self, other: Self) -> Self::Output {
        F(self.0 % other.0)
    }
}

impl<T: FixedRepr + Ord, const N: i64> Clamp for F<T, N> {
    #[inline]
    fn clamped(self, lower: Self, upper: Self) -> Self {
        self.max(lower).min(upper)
    }
}

impl<T: core::ops::BitOr<Output = T>, const N: i64> core::ops::BitOr for F<T, N> {
    type Output = Self;
    #[track_caller]
    #[inline]
    fn bitor(self, other: Self) -> Self::Output {
        F(self.0 | other.0)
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

    #[track_caller]
    fn test_unary(
        f: impl Fn(F32) -> F32,
        g: impl Fn(f32) -> f32,
        cases: &[f32],
        check: impl Fn(f32, f32) -> bool,
    ) {
        for case in cases {
            let lhs = f(F32::from(*case)).to_f32();
            let rhs = g(F32::from(*case).to_f32());
            assert!(
                check(lhs, rhs),
                "input {case} resulted in outputs {lhs} and {rhs}"
            );
        }
    }

    fn equal(x: f32, y: f32) -> bool {
        x == y
    }
    fn close(frac: f32, epsilon: f32) -> impl Fn(f32, f32) -> bool {
        move |x, y| (x - y).abs() <= x.abs().max(y.abs()) * frac + epsilon
    }

    const TRUNC_CASES: &[f32] = &[
        2.0, -2.0, 2.25, -2.25, 2.75, -2.75, 3.0, -3.0, 2.515625, -2.515625, 2.484375, -2.484375,
        2.5, -2.5,
    ];

    #[test]
    fn trunc() {
        test_unary(F32::trunc, f32::trunc, TRUNC_CASES, equal)
    }
    #[test]
    fn fract() {
        test_unary(F32::fract, f32::fract, TRUNC_CASES, equal)
    }
    #[test]
    fn floor() {
        test_unary(F32::floor, f32::floor, TRUNC_CASES, equal)
    }
    #[test]
    fn ceil() {
        test_unary(F32::ceil, f32::ceil, TRUNC_CASES, equal)
    }
    #[test]
    fn round() {
        test_unary(F32::round, f32::round, TRUNC_CASES, equal)
    }
    #[test]
    fn trunc_euclid() {
        test_unary(F32::trunc_euclid, |x| x.div_euclid(1.0), TRUNC_CASES, equal)
    }
    #[test]
    fn fract_euclid() {
        test_unary(F32::fract_euclid, |x| x.rem_euclid(1.0), TRUNC_CASES, equal)
    }

    #[test]
    fn recip() {
        let cases = (0..1000_000)
            .map(|x| (x as f32 / 1000.0).recip())
            .flat_map(|x| [x, -x])
            .collect::<Vec<_>>();
        test_unary(F32::recip, f32::recip, &cases, close(0.01, 0.015))
    }

    #[test]
    fn sin() {
        let cases = (0..10000)
            .map(|x| x as f32 / 10000.0 * TAU * 30.0)
            .flat_map(|x| [x, -x])
            .collect::<Vec<_>>();
        test_unary(F32::sin, f32::sin, &cases, close(0.01, 0.025))
    }

    #[test]
    fn cos() {
        let cases = (0..10000)
            .map(|x| x as f32 / 10000.0 * TAU * 30.0)
            .flat_map(|x| [x, -x])
            .collect::<Vec<_>>();
        test_unary(F32::cos, f32::cos, &cases, close(0.01, 0.025))
    }

    #[test]
    fn sqrt() {
        let cases = [
            3_373_000.0,
            81_435.7,
            5000.0,
            1000.0,
            256.0,
            13.0,
            16.0,
            10.0,
            1.0,
            0.1,
            0.05,
            0.01,
            0.001,
            0.0001,
        ];

        test_unary(F32::sqrt_fast, f32::sqrt, &cases, close(0.01, 0.002))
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
                g(F32::from(case0).to_f32(), F32::from(case1).to_f32()),
                "input: {case0}, {case1}"
            );
        }
    }

    #[test]
    fn div_euclid() {
        test_binary(F32::div_euclid, f32::div_euclid)
    }
    #[test]
    fn rem_euclid() {
        test_binary(F32::rem_euclid, f32::rem_euclid)
    }
}

/*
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
pub fn powi(x: F32, y: i32) -> F32 {
    x.powi(3)
}

#[no_mangle]
pub fn recip(x: F32) -> F32 {
    x.recip()
}

#[no_mangle]
pub fn sin(x: F32) -> F32 {
    x.sin()
}

#[no_mangle]
pub fn atan2(x: F32, y: F32) -> F32 {
    x.atan2(y)
}

#[no_mangle]
pub fn mul(x: F32, y: F32) -> F32 {
    x.mul_extend::<8, 4>(y)
}

#[no_mangle]
pub fn div(x: F32) -> F32 {
    x / F32::from(8.0)
}

#[no_mangle]
pub fn div_euclid(x: F32, y: F32) -> F32 {
    // x.div_euclid_extend::<2>(F32::from(8.0))
    x.div_euclid(F32::from(8.0))
    // x.div_euclid(&y)
}

#[no_mangle]
pub fn rem(x: F32) -> F32 {
    x % F32::from(8.0)
}

#[no_mangle]
pub fn abs(x: F32) -> F32 {
    x.abs()
}

#[no_mangle]
pub fn rem_euclid(x: F32) -> F32 {
    x.rem_euclid(F32::from(8.0))
}

#[no_mangle]
pub fn sqrt(x: F32) -> F32 {
    x.sqrt_fast()
}
*/
