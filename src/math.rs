use super::*;

use derive_more as dm;

type FixedInner = Fixed<i32, 8>;

#[derive(
    Copy,
    Clone,
    Default,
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

impl Fp {
    #[inline(always)]
    pub const fn zero() -> Self {
        Self(FixedInner::from_raw(0))
    }
    #[inline(always)]
    pub const fn one() -> Self {
        Self(FixedInner::from_raw(256))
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
}

#[derive(
    Copy,
    Clone,
    Default,
    dm::Add,
    dm::AddAssign,
    dm::Sub,
    dm::SubAssign,
    dm::Mul,
    dm::Neg,
    dm::MulAssign,
)]
#[mul(forward)]
pub struct Vec3 {
    pub x: Fp,
    pub y: Fp,
    pub z: Fp,
}

impl Vec3 {
    #[inline(always)]
    pub const fn new(x: Fp, y: Fp, z: Fp) -> Self {
        Self { x, y, z }
    }
    #[inline(always)]
    pub const fn splat(e: Fp) -> Self {
        Self::new(e, e, e)
    }
    #[inline(always)]
    pub const fn zero() -> Self {
        Self::new(Fp::zero(), Fp::zero(), Fp::zero())
    }
    #[inline(always)]
    pub const fn unit_x() -> Self {
        Self::new(Fp::one(), Fp::zero(), Fp::zero())
    }
    #[inline(always)]
    pub const fn unit_y() -> Self {
        Self::new(Fp::zero(), Fp::one(), Fp::zero())
    }
    #[inline(always)]
    pub const fn unit_z() -> Self {
        Self::new(Fp::zero(), Fp::zero(), Fp::one())
    }

    #[inline]
    pub fn dot(self, other: Self) -> Fp {
        (self * other).sum()
    }
    #[inline(always)]
    pub const fn sum(self) -> Fp {
        Fp::from_raw(self.x.0.into_raw() + self.y.0.into_raw() + self.z.0.into_raw())
    }
    #[inline]
    pub fn apply(self, t: &Transform) -> Vec3 {
        let this = self + t.offs;
        Vec3::new(
            t.dx.x * this.x + t.dy.x * this.y + t.dz.x * this.z,
            t.dx.y * this.x + t.dy.y * this.y + t.dz.y * this.z,
            t.dx.z * this.x + t.dy.z * this.y + t.dz.z * this.z,
        )
    }
    #[inline]
    pub fn magnitude_sq(self) -> Fp {
        self.dot(self)
    }
    #[inline]
    pub fn normalized(self) -> Self {
        use micromath::F32Ext;
        let scale = Fp::from_f32(self.magnitude_sq().to_f32().invsqrt());
        self * Vec3::splat(scale)
    }
}

pub struct Transform {
    pub offs: Vec3,
    pub dx: Vec3,
    pub dy: Vec3,
    pub dz: Vec3,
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
