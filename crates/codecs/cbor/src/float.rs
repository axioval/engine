//! The shortest floating-point form that keeps a value (RFC 8949, 4.2.1).

/// `value` as the bits of the shortest of the three widths holding it.
pub(crate) enum Shortest {
    Half(u16),
    Single(u32),
    Double(u64),
}

/// The shortest form of a finite `value`.
#[expect(clippy::cast_possible_truncation, reason = "the round trip is checked")]
pub(crate) fn shortest(value: f64) -> Shortest {
    let single = value as f32;
    if f64::from(single).to_bits() != value.to_bits() {
        return Shortest::Double(value.to_bits());
    }
    match half(single.to_bits()) {
        Some(half) => Shortest::Half(half),
        None => Shortest::Single(single.to_bits()),
    }
}

/// The half-precision bits of the same finite value, when there are any.
fn half(single: u32) -> Option<u16> {
    let sign = (single >> 16) & 0x8000;
    let exponent = (single >> 23) & 0xff;
    let mantissa = single & 0x007f_ffff;
    let bits = match exponent {
        0 if mantissa == 0 => sign,
        // Normal: 2^-14 to 2^15, ten bits of mantissa.
        113..=142 if mantissa.trailing_zeros() >= 13 => {
            sign | ((exponent - 112) << 10) | (mantissa >> 13)
        }
        // Subnormal: a multiple of 2^-24 below 2^-14.
        103..=112 => {
            let shift = 126 - exponent;
            let whole = mantissa | 0x0080_0000;
            if whole.trailing_zeros() < shift {
                return None;
            }
            sign | (whole >> shift)
        }
        _ => return None,
    };
    u16::try_from(bits).ok()
}

/// The value of half-precision `bits`; `None` when it is not finite.
pub(crate) fn from_half(bits: u16) -> Option<f64> {
    let exponent = i32::from((bits >> 10) & 0x1f);
    let mantissa = f64::from(bits & 0x03ff);
    let magnitude = match exponent {
        0 => mantissa * 2f64.powi(-24),
        31 => return None,
        _ => (1024.0 + mantissa) * 2f64.powi(exponent - 25),
    };
    Some(if bits & 0x8000 == 0 {
        magnitude
    } else {
        -magnitude
    })
}

#[cfg(test)]
mod tests {
    use super::{Shortest, from_half, half, shortest};

    #[test]
    fn every_half_is_its_own_shortest_form() {
        for bits in 0..=u16::MAX {
            let Some(value) = from_half(bits) else {
                continue;
            };
            assert!(
                matches!(shortest(value), Shortest::Half(back) if back == bits),
                "{bits:#06x} {value}"
            );
        }
    }

    #[test]
    fn only_halves_are_written_as_halves() {
        // Every single whose mantissa has a bit below a half's, about the
        // edges of the exponents, against the conversion back.
        for exponent in 0..=254u32 {
            for mantissa in [
                0, 1, 0x1000, 0x1fff, 0x2000, 0x2001, 0x40_0000, 0x7f_e000, 0x7f_ffff,
            ] {
                let bits = (exponent << 23) | mantissa;
                let value = f64::from(f32::from_bits(bits));
                match half(bits) {
                    Some(half) => assert_eq!(from_half(half), Some(value)),
                    None => assert!(
                        !(0..0x7c00).any(|half| from_half(half) == Some(value)),
                        "{value}"
                    ),
                }
            }
        }
    }
}
