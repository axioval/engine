//! Powers, exponentials and logarithms against independently computed
//! values: `fixtures/elementary.txt` holds operand intervals, a point in
//! each, and the doubles around the function's exact value there, computed
//! with 300-bit arithmetic.
#![allow(missing_docs, clippy::float_cmp)]
use axioval_engine::expression::{Interval, IntervalFailure, IntervalResult};

fn of(function: &str, x: Interval, y: Interval) -> IntervalResult {
    match function {
        "exp" => x.exp(),
        "ln" => x.ln(),
        "log10" => x.log10(),
        _ => x.power(y),
    }
}

#[test]
fn results_hold_the_exact_value_of_every_sampled_point() {
    // A longer sweep may be named instead of the kept one.
    let samples = std::env::var("AXIOVAL_ELEMENTARY_SAMPLES").map_or_else(
        |_| include_str!("fixtures/elementary.txt").to_owned(),
        |path| std::fs::read_to_string(path).unwrap(),
    );
    let mut exact = 0;
    let mut checked = 0;
    for line in samples.lines().filter(|line| !line.starts_with('#')) {
        let mut fields = line.split(' ');
        let function = fields.next().unwrap();
        let numbers: Vec<f64> = fields.map(|field| field.parse().unwrap()).collect();
        let [x_lower, x_upper, y_lower, y_upper, x, y, down, up] = numbers[..] else {
            panic!("{line}");
        };
        let across = Interval::new(x_lower, x_upper).unwrap();
        let through = Interval::new(y_lower, y_upper).unwrap();
        assert!(across.contains(x) && through.contains(y), "{line}");
        // At the point: the exact value, and little beside it.
        let at = of(function, Interval::point(x), Interval::point(y)).unwrap();
        assert!(at.lower <= down && up <= at.upper, "{at:?}: {line}");
        if down == up {
            assert!(at.is_point(), "{at:?} is exact: {line}");
            exact += 1;
        }
        assert!(
            at.lower >= down.next_down() && at.upper <= up.next_up(),
            "{at:?} is loose: {line}"
        );
        // Over the intervals: the values at every point within.
        let over = of(function, across, through).unwrap();
        assert!(over.lower <= down && up <= over.upper, "{over:?}: {line}");
        checked += 1;
    }
    assert!(checked >= 1000 && exact >= 30, "{checked}, {exact}");
}

#[test]
fn what_has_no_value_is_refused_by_its_own_reason() {
    use IntervalFailure as F;
    let interval = |lower: f64, upper: f64| Interval::new(lower, upper).unwrap();
    let point = Interval::point;
    for (lower, upper) in [(0.0, 1.0), (-1.0, 2.0), (-2.0, -1.0), (0.0, 0.0)] {
        assert_eq!(interval(lower, upper).ln(), Err(F::LogarithmNotPositive));
        assert_eq!(interval(lower, upper).log10(), Err(F::LogarithmNotPositive));
    }
    for base in [interval(-1.0, 2.0), point(-8.0)] {
        for exponent in [point(0.5), interval(2.0, 3.0), point(1.0 / 3.0)] {
            assert_eq!(base.power(exponent), Err(F::NegativeBase));
        }
    }
    for base in [interval(0.0, 2.0), interval(-1.0, 1.0)] {
        assert_eq!(base.power(point(-1.0)), Err(F::ZeroDivisor));
    }
    assert_eq!(point(709.79).exp(), Err(F::Overflow));
    assert_eq!(point(1e300).exp(), Err(F::Overflow));
    assert_eq!(point(10.0).power(point(309.0)), Err(F::Overflow));
    assert_eq!(point(-10.0).power(point(309.0)), Err(F::Overflow));
    assert_eq!(point(2.0).power(point(1e300)), Err(F::Overflow));
    assert_eq!(point(1e-300).power(point(-1.1)), Err(F::Overflow));
    // Too small for a double is not too great: it is above zero, if barely.
    let least = f64::from_bits(1);
    assert_eq!(point(-1e300).exp(), Ok(interval(0.0, least)));
    assert_eq!(point(10.0).power(point(-400.0)), Ok(interval(0.0, least)));
}

#[test]
fn powers_across_zero_reach_their_extremes() {
    let interval = |lower: f64, upper: f64| Interval::new(lower, upper).unwrap();
    let point = Interval::point;
    let across = interval(-2.0, 3.0);
    assert_eq!(across.power(point(2.0)), Ok(interval(0.0, 9.0)));
    assert_eq!(across.power(point(3.0)), Ok(interval(-8.0, 27.0)));
    assert_eq!(across.power(point(0.0)), Ok(point(1.0)));
    let below = interval(-4.0, -2.0);
    assert_eq!(below.power(point(-1.0)), Ok(interval(-0.5, -0.25)));
    assert_eq!(below.power(point(-2.0)), Ok(interval(0.0625, 0.25)));
    // 0^0 is 1 and every other power of 0 is 0.
    let from_zero = interval(0.0, 0.25);
    assert_eq!(from_zero.power(interval(0.0, 1.0)), Ok(interval(0.0, 1.0)));
    assert_eq!(from_zero.power(point(0.5)), Ok(interval(0.0, 0.5)));
    // Below 1 a greater exponent gives a smaller power, above 1 a greater.
    let around_one = interval(0.5, 2.0);
    assert_eq!(
        around_one.power(interval(-2.0, 2.0)),
        Ok(interval(0.25, 4.0))
    );
}
