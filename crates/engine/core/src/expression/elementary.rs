//! Exponential, logarithms and powers of one double, each as an interval
//! holding the exact value.
//!
//! **No library function.** The standard library leaves the precision of
//! `exp`, `ln`, `log10` and `powf` unspecified, and it differs between
//! platforms and releases, so no widening of their results could be proven.
//! They are computed here from the operations IEEE 754 rounds correctly
//! (`+`, `−`, `×`, `÷`, `sqrt` and the fused multiply-add `mul_add`), which
//! the standard library guarantees everywhere: every platform gives the
//! same bits.
//!
//! **The bound.** With `u = 2⁻⁵³`, a [`Double`] is an unevaluated sum of two
//! doubles. Joldes, Muller and Popescu (*Tight and rigorous error bounds for
//! basic building blocks of double-word arithmetic*, 2017) prove the relative
//! error of the algorithms used below at most `3u² + 13u³` for a sum,
//! `6u²` for a product and `15u² + 56u³` for a quotient, away from underflow.
//! The quotient here takes its inner product by the general algorithm, at
//! most `4u²` worse than the paper's, so it stays below `25u²`.
//!
//! - *Logarithm.* `x = m·2ᵏ` with `m` in `[√½, √2]`, so
//!   `z = (m − 1)/(m + 1)` is at most 0.1716 in size and
//!   `ln m = 2z(1 + z²/3 + z⁴/5 + …)`. The [`LN_TERMS`] terms leave out less
//!   than `z⁵²/53 < 2⁻¹³⁶` of 1. In Horner's scheme each step's error is
//!   scaled by `z² < 0.03` in the next, so the sum is off by less than `30u²`,
//!   `ln m` by less than `60u²`, and `ln x = k·ln 2 + ln m` by less than
//!   `200u²`: for `k ≠ 0` the sum is no smaller than half its greater part.
//! - *Exponential.* `p = k·ln 2 + r` with `|r| ≤ 0.35`, and `eʳ` by
//!   [`EXP_TERMS`] terms of its series, leaving out less than
//!   `0.35³⁰/30! < 2⁻¹⁵⁰`. The reduction is off by less than
//!   `1075·ln 2·10u² < 2⁻⁹³` and the scheme by less than `30u²`.
//! - *Power.* `xʸ = e^(y·ln x)`, where `|y·ln x| < 746`: the logarithm's
//!   error makes at most `746·210u² < 2⁻⁸⁸`.
//!
//! Every result is so within a relative `2⁻⁸⁷` of the exact value. The
//! intervals allow `2⁻⁸⁰` ([`ERROR`]), over a hundred times that, and carry
//! each bound outward to a double. A result a double holds exactly is
//! recognised by exact arithmetic and stays a point.
use super::interval::{Interval, div_bounds};

/// How far a computed result may be off, relative to it, doubled for the
/// rounding of this allowance itself: twice `2⁻⁸⁰`.
const ERROR: f64 = power_of_two(-79);

/// The size below which an exponent is as good as zero: `eᵖ` is then nearer
/// to 1 than any other double.
const NEGLIGIBLE: f64 = power_of_two(-60);

/// Terms of the logarithm's series.
const LN_TERMS: u32 = 26;

/// Terms of the exponential's series.
const EXP_TERMS: u32 = 30;

/// `ln 2`, to within `u²`.
const LN_2: Double = Double {
    high: std::f64::consts::LN_2,
    low: 2.319_046_813_846_299_6e-17,
};

/// `ln 10`, to within `u²`.
const LN_10: Double = Double {
    high: std::f64::consts::LN_10,
    low: -2.170_756_223_382_249_4e-16,
};

/// The unevaluated sum of two doubles, `low` at most half a unit in the last
/// place of `high`.
#[derive(Clone, Copy)]
struct Double {
    high: f64,
    low: f64,
}

/// `a + b` exactly (Knuth's two-sum).
fn two_sum(a: f64, b: f64) -> Double {
    let high = a + b;
    let b_virtual = high - a;
    Double {
        high,
        low: (a - (high - b_virtual)) + (b - b_virtual),
    }
}

/// `a + b` exactly, for `|a| ≥ |b|` (Dekker's fast two-sum).
fn fast_two_sum(a: f64, b: f64) -> Double {
    let high = a + b;
    Double {
        high,
        low: b - (high - a),
    }
}

/// `a · b` exactly.
fn two_product(a: f64, b: f64) -> Double {
    let high = a * b;
    Double {
        high,
        low: a.mul_add(b, -high),
    }
}

impl Double {
    const ONE: Self = Self::of(1.0);

    const fn of(value: f64) -> Self {
        Self {
            high: value,
            low: 0.0,
        }
    }

    /// The paper's `AccurateDWPlusDW`.
    fn plus(self, other: Self) -> Self {
        let high = two_sum(self.high, other.high);
        let low = two_sum(self.low, other.low);
        let sum = fast_two_sum(high.high, high.low + low.high);
        fast_two_sum(sum.high, low.low + sum.low)
    }

    /// The paper's `DWTimesDW2`.
    fn times(self, other: Self) -> Self {
        let product = two_product(self.high, other.high);
        let cross = self.low.mul_add(other.high, self.high * other.low);
        fast_two_sum(product.high, product.low + cross)
    }

    /// The paper's `DWDivDW2`, its inner product by [`Self::times`].
    fn divided_by(self, other: Self) -> Self {
        let quotient = self.high / other.high;
        let back = other.times(Self::of(quotient));
        let rest = (self.high - back.high) + (self.low - back.low);
        fast_two_sum(quotient, rest / other.high)
    }

    /// The doubles around every value within [`ERROR`] of this one.
    fn enclosed(self) -> Interval {
        let error = self.high.abs() * ERROR;
        Interval {
            lower: if self.low - error < 0.0 {
                self.high.next_down()
            } else {
                self.high
            },
            upper: if self.low + error > 0.0 {
                self.high.next_up()
            } else {
                self.high
            },
        }
    }
}

/// `2ᵏ` for a normal power of two.
const fn power_of_two(k: i32) -> f64 {
    debug_assert!(-1022 <= k && k <= 1023);
    #[allow(clippy::cast_sign_loss)]
    f64::from_bits(((k + 1023) as u64) << 52)
}

/// `value · 2ᵏ`, carried outward where it is too small to be exact.
fn scaled(value: Interval, k: i32) -> Interval {
    let (first, second) = (power_of_two(k / 2), power_of_two(k - k / 2));
    // About 1 times a normal power is exact; only the second factor may
    // leave the normal range.
    let by = |bound: f64| bound * first * second;
    let (lower, upper) = (by(value.lower), by(value.upper));
    Interval {
        // At the least normal number it may have been rounded up to it.
        lower: if lower <= f64::MIN_POSITIVE {
            lower.next_down().max(0.0)
        } else {
            lower
        },
        upper: if upper < f64::MIN_POSITIVE {
            upper.next_up()
        } else {
            upper
        },
    }
}

/// `ln x` for a finite `x > 0`.
fn logarithm(x: f64) -> Double {
    // A subnormal is made normal by an exact power of two.
    let (x, shift) = if x < f64::MIN_POSITIVE {
        (x * power_of_two(64), -64)
    } else {
        (x, 0)
    };
    let bits = x.to_bits();
    #[allow(clippy::cast_possible_truncation)] // Eleven bits.
    let mut k = (bits >> 52) as i32 - 1023 + shift;
    let mut m = f64::from_bits((bits & ((1 << 52) - 1)) | (1023 << 52));
    if m > std::f64::consts::SQRT_2 {
        m /= 2.0;
        k += 1;
    }
    // m − 1 is exact, both lying within a factor of two.
    let z = Double::of(m - 1.0).divided_by(two_sum(m, 1.0));
    let square = z.times(z);
    let mut sum = Double::of(0.0);
    for term in (0..LN_TERMS).rev() {
        let coefficient = Double::ONE.divided_by(Double::of(f64::from(2 * term + 1)));
        sum = sum.times(square).plus(coefficient);
    }
    let of_m = z.times(sum);
    let of_m = Double {
        high: 2.0 * of_m.high,
        low: 2.0 * of_m.low,
    };
    if k == 0 {
        of_m
    } else {
        LN_2.times(Double::of(f64::from(k))).plus(of_m)
    }
}

/// `eᵖ`: infinite where no double is as great, from 0 where none is as small.
fn exponential(p: Double) -> Interval {
    if p.high > 710.0 {
        return Interval::point(f64::INFINITY);
    }
    if p.high < -746.0 {
        return Interval {
            lower: 0.0,
            upper: f64::from_bits(1),
        };
    }
    // Within 2⁻⁵⁹ of 1, and no product below underflows.
    if p.high.abs() < NEGLIGIBLE {
        return Interval {
            lower: 1.0_f64.next_down(),
            upper: 1.0_f64.next_up(),
        };
    }
    let k = (p.high / LN_2.high).round();
    let r = p.plus(LN_2.times(Double::of(-k)));
    let mut sum = Double::ONE;
    for term in (1..EXP_TERMS).rev() {
        sum = r
            .divided_by(Double::of(f64::from(term)))
            .times(sum)
            .plus(Double::ONE);
    }
    #[allow(clippy::cast_possible_truncation)] // At most 1077 in size.
    scaled(sum.enclosed(), k as i32)
}

/// `eˣ`.
pub(super) fn exp(x: f64) -> Interval {
    if x == 0.0 {
        return Interval::point(1.0);
    }
    exponential(Double::of(x))
}

/// `ln x` for a finite `x > 0`.
#[allow(clippy::float_cmp)]
pub(super) fn ln(x: f64) -> Interval {
    if x == 1.0 {
        return Interval::point(0.0);
    }
    logarithm(x).enclosed()
}

/// `log₁₀ x` for a finite `x > 0`.
#[allow(clippy::float_cmp)]
pub(super) fn log10(x: f64) -> Interval {
    // 10²² is the greatest power of ten a double holds exactly, and so is
    // every smaller one, reached by exact products.
    let mut power = 1.0;
    for exponent in 0..=22 {
        if x == power {
            return Interval::point(f64::from(exponent));
        }
        power *= 10.0;
    }
    logarithm(x).divided_by(LN_10).enclosed()
}

/// `xʸ` for finite `x ≥ 0` and `y`, `y ≥ 0` where `x` is 0; infinite where no
/// double is as great.
#[allow(clippy::float_cmp)]
pub(super) fn power(x: f64, y: f64) -> Interval {
    if y == 0.0 || x == 1.0 {
        return Interval::point(1.0);
    }
    if x == 0.0 {
        return Interval::point(0.0);
    }
    if y == 1.0 {
        return Interval::point(x);
    }
    if let Some(exact) = exact_power(x, y.abs()) {
        return if y > 0.0 {
            Interval::point(exact)
        } else {
            div_bounds(1.0, exact)
        };
    }
    let ln = logarithm(x);
    let size = ln.high * y;
    // Beyond these the exact product is out of range too, and it may
    // overflow; below, its error term would underflow.
    if size.abs() > 750.0 || size.abs() < NEGLIGIBLE {
        return exponential(Double::of(size));
    }
    exponential(ln.times(Double::of(y)))
}

/// `xʸ` where a double holds it exactly, for `x, y > 0`; `None` where it does
/// not or this does not tell.
///
/// Halves of the exponent are taken as square roots of `x`, then the whole
/// power as products. A root or a product is exact where the error `mul_add`
/// gives is zero, which holds as long as that error cannot underflow: values
/// far below 1 are left to the general case.
fn exact_power(x: f64, y: f64) -> Option<f64> {
    const LEAST: f64 = 1e-270;
    if x < LEAST {
        return None;
    }
    let (mut root, mut whole) = (x, y);
    for _ in 0..8 {
        if whole.fract() == 0.0 {
            break;
        }
        let half = root.sqrt();
        if half.mul_add(half, -root) != 0.0 {
            return None;
        }
        root = half;
        whole *= 2.0;
    }
    // 2¹⁰²³ is the greatest power of a double other than 1 that is exact.
    if whole.fract() != 0.0 || whole > 1023.0 {
        return None;
    }
    let mut product = 1.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    for _ in 0..whole as u32 {
        let next = product * root;
        if next < LEAST || !next.is_finite() || product.mul_add(root, -next) != 0.0 {
            return None;
        }
        product = next;
    }
    Some(product)
}
