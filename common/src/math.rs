use super::*;
use derive_more as dm;
use gba::prelude::Fixed;

type FixedInner = Fixed<i32, 8>;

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
)]
#[mul(forward)]
#[div(forward)]
#[mul_assign(forward)]
#[repr(transparent)]
pub struct Fp(FixedInner);

unsafe impl bytemuck::Pod for Fp {}
unsafe impl bytemuck::Zeroable for Fp {}

impl Fp {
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
        Self(FixedInner::from_raw((x * 256.0) as i32))
    }
    #[inline(always)]
    pub const fn to_f32(&self) -> f32 {
        self.0.into_raw() as f32 * const { 1.0 / 256.0 }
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
        self.0.into_raw() / 256
    }
    #[inline(always)]
    pub fn abs(self) -> Self {
        if self < Fp::zero() {
            -self
        } else {
            self
        }
    }
}

impl vek::num_traits::Zero for Fp {
    #[inline(always)]
    fn zero() -> Self {
        Self::zero()
    }
    #[inline(always)]
    fn is_zero(&self) -> bool {
        *self == Self::zero()
    }
}

impl vek::num_traits::One for Fp {
    #[inline(always)]
    fn one() -> Self {
        Self::one()
    }
    #[inline(always)]
    fn is_one(&self) -> bool {
        *self == Self::one()
    }
}

#[inline]
pub fn normalize(v: Vec3<Fp>) -> Vec3<Fp> {
    use micromath::F32Ext;
    let scale = Fp::from_f32(v.magnitude_squared().to_f32().invsqrt());
    v * scale
}

#[inline]
pub fn normalize2(v: Vec2<Fp>) -> Vec2<Fp> {
    use micromath::F32Ext;
    let scale = Fp::from_f32(v.magnitude_squared().to_f32().invsqrt());
    v * scale
}

pub struct Transform {
    pub offs: Vec3<Fp>,
    pub dx: Vec3<Fp>,
    pub dy: Vec3<Fp>,
    pub dz: Vec3<Fp>,
}

impl Transform {
    #[inline]
    pub fn transform(&self, v: Vec3<Fp>) -> Vec3<Fp> {
        let v = v + self.offs;
        Vec3::new(
            self.dx.x * v.x + self.dy.x * v.y + self.dz.x * v.z,
            self.dx.y * v.x + self.dy.y * v.y + self.dz.y * v.z,
            self.dx.z * v.x + self.dy.z * v.y + self.dz.z * v.z,
        )
    }
}

pub unsafe fn recip<const NUMERATOR: i32>(x: i32) -> Fp {
    const RANGE: core::ops::Range<i32> = -2048..2048;
    const SIZE: usize = (RANGE.end - RANGE.start) as usize;

    // TODO: Remove when we're sure everything is fine
    assert!(RANGE.contains(&x), "{RANGE:?} does not contain {x}");

    const fn generate_lut<const NUMERATOR: i32>() -> [Fp; SIZE] {
        let mut arr = [Fp::zero(); SIZE];
        let mut i = 0;
        while i < SIZE {
            let res = NUMERATOR as f32 / ((RANGE.start + i as i32) as f32);
            arr[i] = Fp::from_f32(res);
            i += 1;
        }
        arr
    }

    let lut = const { generate_lut::<NUMERATOR>() };

    *lut.get_unchecked((x - RANGE.start) as usize)
}
