//! A measured value against a limit a rule states.
//!
//! No verdict rests on the last digits of a measured value (#369): a body
//! moved or turned has other ones. Every comparison of a measure with a
//! parameter goes through here, or through the engine's
//! [`axioval_engine::comparison::numbers`] with a measured tolerance; a bare
//! `<` or `>` decides by where the model stands. `scripts/architecture.py`
//! refuses one beside a certified bound.
//!
//! Each answer is of every value the measure may have: `Some` where all of
//! them answer alike, `None` where the interval straddles the limit.

use axioval_engine::comparison::{Order, SURFACE_ROUNDING, Tolerance, numbers};
use axioval_engine::expression::Unit;
use axioval_ir::QuantityDimension;

/// How much farther a search for what may lie within a limit looks than the
/// limit: both boxes are off by the rounding of their coordinates, and a
/// distance within its own rounding of the limit is at it.
pub(crate) const SEARCH: f64 = 4.0 * SURFACE_ROUNDING;

/// The rounding a value measured in `dimension` is judged within.
fn rounding(dimension: QuantityDimension) -> Tolerance {
    Tolerance::measured(&Unit::of(Some(dimension)).of_measured())
}

/// Whether a value measured in `dimension` is more than `limit`.
pub(crate) fn more(span: (f64, f64), limit: f64, dimension: QuantityDimension) -> Option<bool> {
    numbers(Order::Greater, span, (limit, limit), &rounding(dimension)).ok()
}

/// Whether an area known to be at least `value` is surely more than `limit`.
pub(crate) fn more_area(value: f64, limit: f64) -> bool {
    more((value, value), limit, QuantityDimension::Area) == Some(true)
}

/// Whether an area known to be at most `value` is surely less than `limit`.
pub(crate) fn less_area(value: f64, limit: f64) -> bool {
    less((value, value), limit, QuantityDimension::Area) == Some(true)
}

/// Whether a value measured in `dimension` is less than `limit`.
pub(crate) fn less(span: (f64, f64), limit: f64, dimension: QuantityDimension) -> Option<bool> {
    numbers(Order::Less, span, (limit, limit), &rounding(dimension)).ok()
}

/// Whether a measured length in metres is more than `limit`.
pub(crate) fn longer(span: (f64, f64), limit: f64) -> Option<bool> {
    more(span, limit, QuantityDimension::Length)
}

/// Whether a measured length in metres is less than a limit known within
/// `limit`.
pub(crate) fn shorter_than(span: (f64, f64), limit: (f64, f64)) -> Option<bool> {
    numbers(
        Order::Less,
        span,
        limit,
        &rounding(QuantityDimension::Length),
    )
    .ok()
}

/// Whether a measured length in metres is less than `limit`.
pub(crate) fn shorter(span: (f64, f64), limit: f64) -> Option<bool> {
    shorter_than(span, (limit, limit))
}

/// Whether a measured angle or ratio is more than `limit`, both in one unit.
pub(crate) fn wider(span: (f64, f64), limit: f64) -> Option<bool> {
    more(span, limit, QuantityDimension::PlaneAngle)
}

/// Whether a measured angle is less than `limit`, both in one unit.
pub(crate) fn narrower(span: (f64, f64), limit: f64) -> Option<bool> {
    less(span, limit, QuantityDimension::PlaneAngle)
}

/// Whether a length known to be at least `value` is surely more than `limit`.
pub(crate) fn surely_longer(value: f64, limit: f64) -> bool {
    longer((value, value), limit) == Some(true)
}

/// Whether a length known to be at most `value` is surely less than `limit`.
pub(crate) fn surely_shorter(value: f64, limit: f64) -> bool {
    shorter((value, value), limit) == Some(true)
}

/// Whether a length the source states, scaled to metres, is less than
/// `limit`: exactly, up to the binary rounding of the scale.
pub(crate) fn stated_shorter(value: f64, limit: f64) -> bool {
    let scaled = Tolerance::unit_conversion();
    numbers(Order::Less, (value, value), (limit, limit), &scaled) == Ok(true)
}

/// How far apart values measured in `dimension`, none of them larger than
/// `magnitude`, are by their rounding alone: both ends of the difference.
pub(crate) fn spread(magnitude: f64, dimension: Option<QuantityDimension>) -> f64 {
    let measured = Tolerance::measured(&Unit::of(dimension).of_measured());
    2.0 * measured.rounding_of(magnitude)
}

/// How many times `each` goes into the measured area `area`, rounded up: an
/// area within its rounding of a whole number of times is that number.
pub(crate) fn times_rounded_up(area: f64, each: f64) -> f64 {
    let whole = (area / each).round();
    let at = whole * each;
    let rounding = rounding(QuantityDimension::Area);
    if numbers(Order::Equal, (area, area), (at, at), &rounding) == Ok(true) {
        whole
    } else {
        (area / each).ceil()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_within_its_rounding_of_a_limit_is_at_it() {
        for off in [-1.9e-9, -1e-13, 0.0, 1e-13, 1.9e-9] {
            let span = (0.05 + off, 0.05 + off);
            assert_eq!(longer(span, 0.05), Some(false), "{off}");
            assert_eq!(shorter(span, 0.05), Some(false), "{off}");
        }
        assert_eq!(longer((0.050_000_01, 0.06), 0.05), Some(true));
        assert_eq!(shorter((0.04, 0.049_999_99), 0.05), Some(true));
        // What reaches past the rounding on both sides straddles.
        assert_eq!(longer((0.04, 0.06), 0.05), None);
        assert_eq!(shorter((0.04, 0.06), 0.05), None);
        assert_eq!(longer((0.04, f64::INFINITY), 0.05), None);
        assert_eq!(shorter_than((0.9, 0.9), (0.8, 1.0)), None);
    }

    #[test]
    fn a_stated_length_is_exact_up_to_its_scale() {
        assert!(!stated_shorter(1005.0 * 0.001, 1.005));
        assert!(stated_shorter(1.004_999_999, 1.005));
    }

    #[test]
    fn an_area_a_rounding_past_a_whole_number_of_times_takes_no_more() {
        for (area, times) in [
            (100.0, 10.0),
            (100.0 + 1e-10, 10.0),
            (100.0 - 1e-10, 10.0),
            (100.001, 11.0),
            (99.999, 10.0),
            (0.5, 1.0),
        ] {
            assert!((times_rounded_up(area, 10.0) - times).abs() < 0.5, "{area}");
        }
    }
}
