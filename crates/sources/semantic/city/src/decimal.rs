//! Vertices as the file states them: integers times a decimal scale plus a
//! decimal translation, computed exactly and rounded once.
//!
//! `translate + v * scale` in floating point rounds three times, at the
//! magnitude of the map coordinate: about 1e-9 m at 5,600 km. The numbers
//! are decimals, so the sum is computed on integers instead, less a base
//! point the caller names (the origin it measures about), and only the
//! result is rounded. A number of the file is taken as the shortest decimal
//! that reads back as the same floating-point number, which is the one
//! written wherever it was written with at most 15 significant digits.

/// `mantissa * 10^exponent`, exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Decimal {
    mantissa: i128,
    exponent: i32,
}

impl Decimal {
    /// The shortest decimal reading back as `value`; `None` when it is not
    /// finite.
    pub(crate) fn of(value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }
        let text = format!("{value:e}");
        let (digits, exponent) = text.split_once('e')?;
        let mut exponent: i32 = exponent.parse().ok()?;
        let mantissa = match digits.split_once('.') {
            Some((whole, fraction)) => {
                exponent -= i32::try_from(fraction.len()).ok()?;
                format!("{whole}{fraction}").parse().ok()?
            }
            None => digits.parse().ok()?,
        };
        Some(Self { mantissa, exponent })
    }

    /// This less `base`, rounded once; `None` when it does not fit 128 bits.
    pub(crate) fn less(self, base: Self) -> Option<f64> {
        difference([self, NOTHING], base)
    }

    /// The mantissa at the finer `exponent`; `None` past 128 bits.
    fn at(self, exponent: i32) -> Option<i128> {
        if self.mantissa == 0 {
            return Some(0);
        }
        let power = u32::try_from(self.exponent.checked_sub(exponent)?).ok()?;
        self.mantissa.checked_mul(10_i128.checked_pow(power)?)
    }
}

/// `mantissa * 10^exponent`, rounded once to the nearest number.
#[allow(clippy::cast_precision_loss)] // Below 2^53 the conversion is exact.
fn rounded(mantissa: i128, exponent: i32) -> f64 {
    // Both operands are exact, so the one division rounds correctly.
    if mantissa.unsigned_abs() < 1 << 53 && (-22..=0).contains(&exponent) {
        return mantissa as f64 / 10_f64.powi(-exponent);
    }
    // The standard library parses decimals with correct rounding.
    format!("{mantissa}e{exponent}")
        .parse()
        .unwrap_or(f64::INFINITY)
}

/// One axis of the file's vertex transform.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Axis {
    scale: Decimal,
    translate: Decimal,
}

impl Axis {
    pub(crate) fn new(scale: f64, translate: f64) -> Option<Self> {
        (scale > 0.0).then_some(())?;
        Some(Self {
            scale: Decimal::of(scale)?,
            translate: Decimal::of(translate)?,
        })
    }

    /// `vertex * scale + translate - base`, rounded once; `None` when it
    /// does not fit 128 bits, far beyond any place on Earth.
    pub(crate) fn coordinate(&self, vertex: i64, base: Decimal) -> Option<f64> {
        let scaled = Decimal {
            mantissa: i128::from(vertex).checked_mul(self.scale.mantissa)?,
            exponent: self.scale.exponent,
        };
        difference([scaled, self.translate], base)
    }
}

const NOTHING: Decimal = Decimal {
    mantissa: 0,
    exponent: 0,
};

/// The sum of `terms` less `base`, rounded once.
fn difference(terms: [Decimal; 2], base: Decimal) -> Option<f64> {
    let [first, second] = terms;
    let exponent = [first, second, base]
        .iter()
        .filter(|term| term.mantissa != 0)
        .map(|term| term.exponent)
        .min()
        .unwrap_or(0);
    let sum = first
        .at(exponent)?
        .checked_add(second.at(exponent)?)?
        .checked_sub(base.at(exponent)?)?;
    let value = rounded(sum, exponent);
    value.is_finite().then_some(value)
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // The point is that nothing rounds but once.
mod tests {
    use super::*;

    #[test]
    fn a_vertex_is_its_decimal_rounded_once() {
        let axis = Axis::new(0.001, 5_482_614.692).unwrap();
        let zero = Decimal::of(0.0).unwrap();
        assert_eq!(axis.coordinate(0, zero), Some(5_482_614.692));
        assert_eq!(axis.coordinate(8, zero), Some(5_482_614.7));
        // Less a base the difference is the decimal one, where floating
        // point leaves 1e-9 m.
        let base = Decimal::of(5_482_600.1).unwrap();
        assert_eq!(axis.coordinate(9, base), Some(14.601));
        assert_ne!(5_482_614.692 + 9.0 * 0.001 - 5_482_600.1, 14.601);
        assert_eq!(axis.coordinate(-592, base), Some(14.0));
    }

    #[test]
    fn a_written_coordinate_less_a_base_is_the_decimal_difference() {
        let less = |a: f64, b: f64| Decimal::of(a).unwrap().less(Decimal::of(b).unwrap());
        assert_eq!(less(5_482_614.701, 5_482_600.1), Some(14.601));
        assert_eq!(less(7.0, 7.0), Some(0.0));
        assert_eq!(less(1e300, 1e-300), None);
    }

    #[test]
    fn scales_and_magnitudes_out_of_range_are_refused() {
        assert!(Axis::new(0.0, 0.0).is_none());
        assert!(Axis::new(-0.001, 0.0).is_none());
        assert!(Axis::new(f64::NAN, 0.0).is_none());
        assert!(Axis::new(1.0, f64::INFINITY).is_none());
        let axis = Axis::new(1e300, 1e-300).unwrap();
        assert_eq!(axis.coordinate(1, Decimal::of(0.0).unwrap()), None);
    }

    #[test]
    fn every_double_is_read_back_as_itself() {
        for value in [0.1, -0.001, 1e22, 123_456_789.123_456_78, 5e-324, 1.0] {
            let decimal = Decimal::of(value).unwrap();
            assert_eq!(rounded(decimal.mantissa, decimal.exponent), value);
        }
    }
}
