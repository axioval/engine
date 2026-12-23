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

use axioval_ir::QuantityDimension;

use crate::comparison::{Order, SURFACE_ROUNDING, Tolerance};
use crate::expression::Unit;

/// How far a measured length may be off: its two ends each lie on a surface.
pub const LENGTH: f64 = 2.0 * SURFACE_ROUNDING;

/// The largest rounding a ratio or an angle in radians is judged within as if
/// it were met, a share of it above one: a thousandth of what a finding shows
/// of one. A slope reaches
/// it on a run of about 2 mm. Beyond it the geometry is too small to tell the
/// value, and near a limit it is undecided.
pub const LARGEST: f64 = 1e-6;

/// How far `numerator / denominator` may lie from the exact quotient `value`
/// where they are off by the given roundings: with `n` and `d` off by `a` and
/// `b`, `(n + a)/(d - b) - n/d = (a + b·n/d)/(d - b)`, more than what the
/// opposite signs leave below. Unbounded where the denominator may be zero.
#[must_use]
pub fn of_quotient(value: f64, numerator: f64, (denominator, off): (f64, f64)) -> f64 {
    if denominator > off {
        (numerator + value.abs() * off) / (denominator - off)
    } else {
        f64::MAX
    }
}

/// [`of_quotient`] of a ratio known within `ratio`, of a denominator known
/// within `denominator`: at its upper end, where it is largest, or at its
/// lower where the denominator may be zero and nothing bounds the ratio above.
#[must_use]
pub fn of_ratio(ratio: (f64, f64), numerator: f64, denominator: (f64, f64), off: f64) -> f64 {
    if ratio.1.is_finite() {
        of_quotient(ratio.1, numerator, (denominator.0, off))
    } else {
        of_quotient(ratio.0, numerator, (denominator.1, off))
    }
}

/// Whether `rounding` is too large for a value of `size` to call what lies
/// within it equal ([`LARGEST`]).
#[must_use]
pub fn swamps(rounding: f64, size: f64) -> bool {
    rounding > LARGEST * size.abs().max(1.0)
}

/// How far the rounding of the area `whole` was measured from may move the
/// share a part of it takes: that of the area on either side of the quotient
/// ([`Tolerance::measured`]), since the outline of a part is no longer than
/// it takes for the whole's.
///
/// The rounding an area alone tells is that of a strip 2,500 times as long as
/// it is wide, dozens of times what a compact one has: it is taken as no more
/// than [`LARGEST`] unless the whole is less than a square centimetre, on
/// which a nanometre around it does move a share by that.
#[must_use]
pub fn of_area_share(whole: (f64, f64)) -> f64 {
    of_share(whole, QuantityDimension::Area, 1e-4)
}

/// [`of_area_share`] of a part of a measured volume, of a cubic centimetre
/// or more.
#[must_use]
pub fn of_volume_share(whole: (f64, f64)) -> f64 {
    of_share(whole, QuantityDimension::Volume, 1e-6)
}

/// [`of_area_share`] of a part of a measured length, whose rounding is its
/// own however long it is.
#[must_use]
pub fn of_length_share(whole: (f64, f64)) -> f64 {
    of_share(whole, QuantityDimension::Length, f64::INFINITY)
}

fn of_share(whole: (f64, f64), dimension: QuantityDimension, compact: f64) -> f64 {
    let unit = Unit::of(Some(dimension)).of_measured();
    let off = Tolerance::measured(&unit).rounding_of(whole.1);
    // A share is at most the whole.
    let moved = of_quotient(1.0, off, (whole.0, off));
    if whole.0 >= compact {
        moved.min(LARGEST)
    } else {
        moved
    }
}

/// The tolerance of a plain number off by no more than `rounding`.
#[must_use]
pub fn within(rounding: f64) -> Tolerance {
    Tolerance::measured(&Unit::NONE.within(rounding))
}

/// Whether a value measured as `lower` at least surely reaches `minimum`,
/// where its rounding moves it by no more than `rounding`: one within it
/// does, unless the rounding is too large to tell ([`LARGEST`]).
#[must_use]
pub fn reaches(lower: f64, minimum: f64, rounding: f64) -> bool {
    crate::comparison::numbers(
        Order::GreaterOrEqual,
        (lower, lower),
        (minimum, minimum),
        &within(rounding),
    ) == Ok(true)
}

/// Whether a value measured as `upper` at most surely misses `minimum`.
#[must_use]
pub fn misses(upper: f64, minimum: f64, rounding: f64) -> bool {
    crate::comparison::numbers(
        Order::GreaterOrEqual,
        (upper, upper),
        (minimum, minimum),
        &within(rounding),
    ) == Ok(false)
}

/// `[lower, upper]`, never negative, as it is judged, and the allowance it is
/// judged within: its rounding, or none and the interval widened by it where
/// the rounding is too large to call values within it equal ([`LARGEST`]).
#[must_use]
pub fn judged((lower, upper): (f64, f64), rounding: f64) -> ((f64, f64), f64) {
    if swamps(rounding, if upper.is_finite() { upper } else { lower }) {
        (((lower - rounding).max(0.0), upper + rounding), 0.0)
    } else {
        ((lower, upper), rounding)
    }
}

#[cfg(test)]
mod tests {
    use super::{LARGEST, LENGTH, judged, misses, of_area_share, of_quotient, of_ratio, reaches};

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

    #[test]
    fn a_share_is_off_by_more_the_smaller_the_whole() {
        assert!(of_area_share((100.0, 100.0)) < 3e-8);
        assert!(of_area_share((0.09, 0.09)) > 1e-7);
        assert!((of_area_share((4e-4, 4e-4)) - LARGEST).abs() < f64::EPSILON);
        assert!(of_area_share((1e-6, 1e-6)) > 1e-4);
        assert!(of_area_share((0.0, 1.0)) > 1.0);
    }

    #[test]
    fn a_value_within_its_rounding_reaches_a_minimum_unless_that_swamps_it() {
        assert!(reaches(0.5 - 5e-7, 0.5, 1e-6) && !misses(0.5 - 5e-7, 0.5, 1e-6));
        assert!(misses(0.5 - 2e-6, 0.5, 1e-6) && !reaches(0.5 - 2e-6, 0.5, 1e-6));
        // Neither, where nothing tells it from the minimum.
        assert!(!reaches(0.5, 0.5, 1e-3) && !misses(0.5 - 5e-4, 0.5, 1e-3));
        assert!(reaches(0.6, 0.5, 1e-3) && misses(0.4, 0.5, 1e-3));
    }
}
