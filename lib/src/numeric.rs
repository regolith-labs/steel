use std::{
    cmp::Ordering,
    ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Sub, SubAssign},
};

use fixed::types::I80F48;
use serde::{Deserialize, Serialize};

use crate::{Pod, Zeroable};

/// A fixed-point number with 80 bits for the integer part and 48 bits for the fractional part.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, Serialize, Deserialize)]
pub struct Numeric {
    bits: [u8; 16],
}

impl Numeric {
    /// The zero value.
    pub const ZERO: Self = Numeric {
        bits: I80F48::ZERO.to_bits().to_le_bytes(),
    };

    /// The one value.
    pub const ONE: Self = Numeric {
        bits: I80F48::ONE.to_bits().to_le_bytes(),
    };

    /// Creates a new `Numeric` from a `u64`.
    pub fn from_u64(value: u64) -> Self {
        let i = I80F48::from_num(value);
        Self::from_i80f48(i)
    }

    /// Returns the `Numeric` as a `u64`.
    ///
    /// Panics if the value is negative or does not fit in `u64`. `fixed`'s
    /// `to_num` panics only when debug assertions are on, and wraps in release.
    pub fn to_u64(&self) -> u64 {
        self.floor()
            .to_i80f48()
            .checked_to_num::<u64>()
            .expect("Numeric::to_u64 out of range")
    }

    /// Creates a new `Numeric` from a `i64`.
    pub fn from_i64(value: i64) -> Self {
        let i = I80F48::from_num(value);
        Self::from_i80f48(i)
    }

    /// Returns the `Numeric` as a `i64`.
    ///
    /// Panics if the value does not fit in `i64`. See [`Numeric::to_u64`].
    pub fn to_i64(&self) -> i64 {
        self.floor()
            .to_i80f48()
            .checked_to_num::<i64>()
            .expect("Numeric::to_i64 out of range")
    }

    /// Creates a new `Numeric` from an `I80F48`.
    pub fn from_i80f48(value: I80F48) -> Self {
        Self {
            bits: value.to_bits().to_le_bytes(),
        }
    }

    /// Returns the `Numeric` as an `I80F48`.
    pub fn to_i80f48(&self) -> I80F48 {
        I80F48::from_bits(i128::from_le_bytes(self.bits))
    }

    /// Creates a new `Numeric` from a fraction.
    ///
    /// Panics if `denominator` is zero or the quotient overflows.
    pub fn from_fraction(numerator: u64, denominator: u64) -> Self {
        let f = I80F48::from_num(numerator)
            .checked_div(I80F48::from_num(denominator))
            .expect("Numeric::from_fraction division by zero or overflow");
        Self::from_i80f48(f)
    }

    /// Returns the ceiling of the `Numeric`.
    pub fn ceil(&self) -> Self {
        Self::from_i80f48(self.to_i80f48().ceil())
    }

    /// Returns the floor of the `Numeric`.
    pub fn floor(&self) -> Self {
        Self::from_i80f48(self.to_i80f48().floor())
    }

    /// Returns the absolute value of the `Numeric`.
    pub fn abs(&self) -> Self {
        Self::from_i80f48(self.to_i80f48().abs())
    }

    /// Returns the square root of the `Numeric`.
    pub fn sqrt(&self) -> Self {
        Self::from_i80f48(self.to_i80f48().sqrt())
    }

    /// Returns true if the `Numeric` is negative.
    pub fn is_negative(&self) -> bool {
        self.to_i80f48().is_negative()
    }

    /// Returns true if the `Numeric` is positive.
    pub fn is_positive(&self) -> bool {
        self.to_i80f48().is_positive()
    }
}

impl Add for Numeric {
    type Output = Numeric;

    fn add(self, other: Numeric) -> Numeric {
        // `I80F48`'s `+` wraps in release (`debug_assertions` off). Checked ops
        // abort the transaction instead, independent of the caller's Cargo profile.
        Numeric::from_i80f48(
            self.to_i80f48()
                .checked_add(other.to_i80f48())
                .expect("Numeric addition overflow"),
        )
    }
}

impl Sub for Numeric {
    type Output = Numeric;

    fn sub(self, other: Numeric) -> Numeric {
        Numeric::from_i80f48(
            self.to_i80f48()
                .checked_sub(other.to_i80f48())
                .expect("Numeric subtraction overflow"),
        )
    }
}

impl Mul for Numeric {
    type Output = Numeric;

    fn mul(self, other: Numeric) -> Numeric {
        Numeric::from_i80f48(
            self.to_i80f48()
                .checked_mul(other.to_i80f48())
                .expect("Numeric multiplication overflow"),
        )
    }
}

impl Div for Numeric {
    type Output = Numeric;

    fn div(self, other: Numeric) -> Numeric {
        Numeric::from_i80f48(
            self.to_i80f48()
                .checked_div(other.to_i80f48())
                .expect("Numeric division by zero or overflow"),
        )
    }
}

impl AddAssign for Numeric {
    fn add_assign(&mut self, other: Numeric) {
        *self = *self + other;
    }
}

impl SubAssign for Numeric {
    fn sub_assign(&mut self, other: Numeric) {
        *self = *self - other;
    }
}

impl MulAssign for Numeric {
    fn mul_assign(&mut self, other: Numeric) {
        *self = *self * other;
    }
}

impl DivAssign for Numeric {
    fn div_assign(&mut self, other: Numeric) {
        *self = *self / other;
    }
}

impl PartialEq for Numeric {
    fn eq(&self, other: &Self) -> bool {
        self.to_i80f48() == other.to_i80f48()
    }
}

impl PartialOrd for Numeric {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.to_i80f48().partial_cmp(&other.to_i80f48())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_numeric_add() {
        let a = Numeric::from_i80f48(fixed::types::I80F48::from_num(5));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        let result = a + b;
        assert_eq!(result.to_i80f48(), fixed::types::I80F48::from_num(8));
    }

    #[test]
    fn test_numeric_sub() {
        let a = Numeric::from_i80f48(fixed::types::I80F48::from_num(5));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        let result = a - b;
        assert_eq!(result.to_i80f48(), fixed::types::I80F48::from_num(2));
    }

    #[test]
    fn test_numeric_mul() {
        let a = Numeric::from_i80f48(fixed::types::I80F48::from_num(5));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        let result = a * b;
        assert_eq!(result.to_i80f48(), fixed::types::I80F48::from_num(15));
    }

    #[test]
    fn test_numeric_div() {
        let a = Numeric::from_i80f48(fixed::types::I80F48::from_num(15));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        let result = a / b;
        assert_eq!(result.to_i80f48(), fixed::types::I80F48::from_num(5));
    }

    #[test]
    fn test_numeric_add_assign() {
        let mut a = Numeric::from_i80f48(fixed::types::I80F48::from_num(5));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        a += b;
        assert_eq!(a.to_i80f48(), fixed::types::I80F48::from_num(8));
    }

    #[test]
    fn test_numeric_sub_assign() {
        let mut a = Numeric::from_i80f48(fixed::types::I80F48::from_num(5));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        a -= b;
        assert_eq!(a.to_i80f48(), fixed::types::I80F48::from_num(2));
    }

    #[test]
    fn test_numeric_mul_assign() {
        let mut a = Numeric::from_i80f48(fixed::types::I80F48::from_num(5));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        a *= b;
        assert_eq!(a.to_i80f48(), fixed::types::I80F48::from_num(15));
    }

    #[test]
    fn test_numeric_div_assign() {
        let mut a = Numeric::from_i80f48(fixed::types::I80F48::from_num(15));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        a /= b;
        assert_eq!(a.to_i80f48(), fixed::types::I80F48::from_num(5));
    }

    #[test]
    fn test_numeric_comparison() {
        let a = Numeric::from_i80f48(fixed::types::I80F48::from_num(5));
        let b = Numeric::from_i80f48(fixed::types::I80F48::from_num(3));
        let c = Numeric::from_i80f48(fixed::types::I80F48::from_num(5));

        assert!(a > b);
        assert!(b < a);
        assert!(a >= c);
        assert!(c <= a);
        assert_eq!(a, c);
        assert!(a != b);
    }

    #[test]
    #[should_panic(expected = "Numeric::to_u64 out of range")]
    fn to_u64_rejects_negative() {
        // (1 - 2) is negative. Release builds of `fixed::to_num` wrap that to
        // u64::MAX; debug builds panic, which is why a debug-only test hides it.
        let wrapped = Numeric::from_u64(1) - Numeric::from_u64(2);
        let _ = wrapped.to_u64();
    }

    #[test]
    #[should_panic(expected = "Numeric addition overflow")]
    fn add_rejects_overflow() {
        let max = Numeric::from_i80f48(I80F48::MAX);
        let _ = max + Numeric::ONE;
    }
}
