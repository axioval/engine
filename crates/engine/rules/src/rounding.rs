//! How far the rounding of measured lengths moves what is computed from
//! several of them (#560).
//!
//! The rounding every measured value is judged within (#369) goes by the
//! value's dimension alone. For a ratio or an angle that is a share of the
//! value, which is right only where the lengths it was computed from are long
//! enough: a slope is a rise over a length, and a length of 0.15 m off by
//! 2 nm moves it by more than `1e-8` however gentle it is. Where the lengths
//! are at hand, their rounding is carried through the computation and takes
//! the place of that share.

use axioval_engine::comparison::SURFACE_ROUNDING;

/// How far a measured length may be off: its two ends each lie on a surface.
pub(crate) const LENGTH: f64 = 2.0 * SURFACE_ROUNDING;

/// The largest rounding a ratio or an angle in radians is judged within as if
/// it were met, a share of it above one: a thousandth of what a finding shows
/// of one. A slope reaches
/// it on a run of about 2 mm. Beyond it the geometry is too small to tell the
/// value, and near a limit it is undecided.
const LARGEST: f64 = 1e-6;

/// How far `numerator / denominator` may lie from the exact quotient `value`
/// where they are off by the given roundings: with `n` and `d` off by `a` and
/// `b`, `(n + a)/(d - b) - n/d = (a + b·n/d)/(d - b)`, more than what the
/// opposite signs leave below. Unbounded where the denominator may be zero.
pub(crate) fn of_quotient(value: f64, numerator: f64, (denominator, off): (f64, f64)) -> f64 {
    if denominator > off {
        (numerator + value.abs() * off) / (denominator - off)
    } else {
        f64::MAX
    }
}

/// [`of_quotient`] of a ratio known within `ratio`, of a denominator known
/// within `denominator`: at its upper end, where it is largest, or at its
/// lower where the denominator may be zero and nothing bounds the ratio above.
pub(crate) fn of_ratio(
    ratio: (f64, f64),
    numerator: f64,
    denominator: (f64, f64),
    off: f64,
) -> f64 {
    if ratio.1.is_finite() {
        of_quotient(ratio.1, numerator, (denominator.0, off))
    } else {
        of_quotient(ratio.0, numerator, (denominator.1, off))
    }
}

/// `[lower, upper]`, never negative, as it is judged, and the allowance it is
/// judged within: its rounding, or none and the interval widened by it where
/// the rounding is too large to call values within it equal ([`LARGEST`]).
pub(crate) fn judged((lower, upper): (f64, f64), rounding: f64) -> ((f64, f64), f64) {
    let size = if upper.is_finite() { upper } else { lower };
    if rounding <= LARGEST * size.max(1.0) {
        ((lower, upper), rounding)
    } else {
        (((lower - rounding).max(0.0), upper + rounding), 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{LENGTH, judged, of_quotient, of_ratio};

    #[test]
    fn a_quotient_moves_no_farther_than_its_rounding() {
        for (n, d) in [(0.01, 0.15), (0.5, 6.0), (3.0, 0.2), (0.0, 1.0)] {
            let bound = of_quotient(n / d, LENGTH, (d, LENGTH));
            for (a, b) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                let moved = (n + a * LENGTH) / (d + b * LENGTH);
                assert!((moved - n / d).abs() <= bound * (1.0 + 1e-6), "{n}/{d}");
            }
        }
        assert!(of_quotient(0.1, LENGTH, (LENGTH, LENGTH)) > 1e300);
    }

    #[test]
    fn a_rounding_too_large_widens_instead_of_allowing() {
        assert_eq!(judged((0.1, 0.1), 1e-7), ((0.1, 0.1), 1e-7));
        assert_eq!(judged((0.1, 0.1), 0.5), ((0.0, 0.6), 0.0));
        assert_eq!(judged((100.0, 100.0), 1e-5), ((100.0, 100.0), 1e-5));
    }

    /// A denominator that may be zero bounds the ratio below only, and the
    /// rounding of that end is what it is judged within.
    #[test]
    fn a_ratio_without_an_upper_bound_keeps_its_lower_end() {
        let ratio = (2.0, f64::INFINITY);
        let moved = of_ratio(ratio, 1e-7, (0.0, 1.0), 1e-7);
        assert!(moved < 4e-7, "{moved}");
        assert_eq!(judged(ratio, moved), (ratio, moved));
    }
}
