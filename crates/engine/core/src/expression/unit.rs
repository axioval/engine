//! Units of measure: exponents of the SI base units and the radian, with
//! at most one currency, and their parsing from written symbols.
//!
//! One unit algebra serves every computed value: expressions and takeoff
//! columns check and combine units here.

use axioval_ir::QuantityDimension;

/// The base units an exponent counts: the seven SI base units, then the
/// radian, which SI counts dimensionless but a plane angle is never
/// compared with a plain number.
const BASES: [&str; 8] = ["m", "kg", "s", "A", "K", "mol", "cd", "rad"];
/// The radian's place in [`BASES`].
const RADIAN: usize = 7;

/// The kelvin's place in [`BASES`].
const KELVIN: usize = 4;

/// A unit: exponents of the SI base units and the radian, and of at most
/// one currency.
///
/// A value in kelvin also carries how it was come by: a temperature stated
/// in a unit with an offset (`20 °C`) is a point on the scale, and what a
/// subtraction leaves is a difference of two. Both are of the unit `K`, and
/// equal units compare equal whichever they carry, but the operations that
/// would take one for the other (comparing, adding, subtracting, scaling)
/// refuse, naming `K`: `5 °C` read
/// as a difference would be 273.15 K wrong.
///
/// It carries alike whether the value was measured from placed geometry
/// ([`Unit::of_measured`]), whose coordinates' rounding a comparison
/// allows for ([`crate::comparison::Tolerance::measured`], #369).
#[derive(Clone, Debug)]
pub struct Unit {
    exponents: [i8; 8],
    currency: Option<(Code, i8)>,
    /// A level in decibels, which is of no base unit and is part of no
    /// other unit.
    level: bool,
    reading: Reading,
    /// Whether the value was measured from geometry, or computed from one
    /// that was ([`Unit::of_measured`]), and how far that may be off.
    measured: Measured,
}

/// Whether a value was measured from geometry, and how far its coordinates'
/// rounding may move it.
#[derive(Clone, Copy, Debug)]
enum Measured {
    /// Not: a value as stated.
    No,
    /// As its dimension allows ([`crate::comparison::Tolerance::measured`]).
    ByDimension,
    /// By no more than this ([`Unit::within`]).
    Within(f64),
}

impl Measured {
    /// The mark of a value taken from this one or `other`.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Within(own), Self::Within(other)) => Self::Within(own.max(other)),
            (Self::Within(own), _) | (_, Self::Within(own)) => Self::Within(own),
            (Self::ByDimension, _) | (_, Self::ByDimension) => Self::ByDimension,
            (Self::No, Self::No) => Self::No,
        }
    }
}

/// A currency's three capital letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Code([u8; 3]);

impl Code {
    /// The code `text` writes, if it is three capital letters.
    fn parse(text: &str) -> Option<Self> {
        let letters: [u8; 3] = text.as_bytes().try_into().ok()?;
        letters
            .iter()
            .all(u8::is_ascii_uppercase)
            .then_some(Self(letters))
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0
            .iter()
            .try_for_each(|letter| write!(f, "{}", char::from(*letter)))
    }
}

/// How a value in kelvin was come by; [`Reading::Stated`] in any other unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// As stated, in kelvin or by a source: a temperature or a difference.
    Stated,
    /// Stated in a unit with an offset: a temperature.
    Point,
    /// Left by a subtraction: a difference of temperatures, or a
    /// temperature less a difference; no one can tell.
    Difference,
}

impl PartialEq for Unit {
    /// The same base units and currency, or both a level, however the
    /// values were come by.
    fn eq(&self, other: &Self) -> bool {
        self.exponents == other.exponents
            && self.currency == other.currency
            && self.level == other.level
    }
}

impl Eq for Unit {}

impl Unit {
    /// A plain number.
    pub const NONE: Self = Self {
        exponents: [0; 8],
        currency: None,
        level: false,
        reading: Reading::Stated,
        measured: Measured::No,
    };

    /// The radian, the unit of a plane angle.
    pub const RADIAN: Self = Self {
        exponents: [0, 0, 0, 0, 0, 0, 0, 1],
        currency: None,
        level: false,
        reading: Reading::Stated,
        measured: Measured::No,
    };

    /// The decibel, the unit of a level.
    pub const DECIBEL: Self = Self {
        exponents: [0; 8],
        currency: None,
        level: true,
        reading: Reading::Stated,
        measured: Measured::No,
    };

    /// Whether it is a plain number's: no base unit, no currency and no
    /// level.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::NONE
    }

    /// The unit whose square this is, if every exponent is even.
    #[must_use]
    pub fn sqrt(&self) -> Option<Self> {
        if self.level {
            return None;
        }
        let mut exponents = self.exponents;
        for exponent in &mut exponents {
            if *exponent % 2 != 0 {
                return None;
            }
            *exponent /= 2;
        }
        let currency = match &self.currency {
            None => None,
            Some((code, exponent)) if exponent % 2 == 0 => Some((*code, exponent / 2)),
            Some(_) => return None,
        };
        Some(Self {
            exponents,
            currency,
            level: false,
            reading: Reading::Stated,
            measured: self.measured,
        })
    }

    /// The unit of a value of this unit raised to the literal `exponent`;
    /// a plain number keeps none whatever the exponent.
    ///
    /// # Errors
    ///
    /// A quantity raised to no literal (`None`) or to one that leaves no
    /// whole unit exponents, or a value no product takes.
    pub(crate) fn raised(&self, exponent: Option<f64>) -> Result<Self, String> {
        if self.is_plain() {
            return Ok(Self::NONE.marked_with(self));
        }
        self.scaled()?;
        let Some(exponent) = exponent else {
            return Err(message!(
                "a value in {self} is raised only to a constant exponent",
                self
            ));
        };
        let whole = |own: i8| {
            let product = f64::from(own) * exponent;
            // Whole as computed and exactly, not only to the double.
            #[allow(clippy::cast_possible_truncation)]
            let raised = (product.fract() == 0.0
                && f64::from(own).mul_add(exponent, -product) == 0.0
                && product.abs() <= f64::from(i8::MAX))
            .then_some(product as i8);
            raised.ok_or_else(|| {
                message!(
                    "{self} raised to {exponent} leaves no whole unit exponents",
                    self,
                    exponent
                )
            })
        };
        let mut exponents = self.exponents;
        for own in &mut exponents {
            *own = whole(*own)?;
        }
        let currency = match self.currency {
            Some((code, own)) => Some((code, whole(own)?)).filter(|(_, raised)| *raised != 0),
            None => None,
        };
        Ok(Self {
            exponents,
            currency,
            level: false,
            reading: Reading::Stated,
            measured: self.measured,
        })
    }

    /// The unit of `dimension`, or of a plain number.
    pub fn of(dimension: Option<QuantityDimension>) -> Self {
        if dimension == Some(QuantityDimension::Level) {
            return Self::DECIBEL;
        }
        let mut exponents = [0; 8];
        match dimension {
            None | Some(QuantityDimension::Level) => {}
            Some(QuantityDimension::Length) => exponents[0] = 1,
            Some(QuantityDimension::Area) => exponents[0] = 2,
            Some(QuantityDimension::Volume) => exponents[0] = 3,
            Some(QuantityDimension::PlaneAngle) => exponents[RADIAN] = 1,
            Some(QuantityDimension::Other { exponents: si }) => {
                exponents[..7].copy_from_slice(&si);
            }
        }
        Self {
            exponents,
            currency: None,
            level: false,
            reading: Reading::Stated,
            measured: Measured::No,
        }
    }

    /// The unit of a value measured from placed geometry, or computed from
    /// one. Arithmetic on the value keeps the mark, and a unit is equal to
    /// itself with it or without.
    #[must_use]
    pub fn of_measured(self) -> Self {
        Self {
            measured: self.measured.or(Measured::ByDimension),
            ..self
        }
    }

    /// The unit of a value measured from placed geometry whose coordinates'
    /// rounding moves it by no more than `rounding`: what the measurement
    /// states where the value does not tell, such as a ratio of short
    /// lengths (#560), in place of what its dimension allows.
    #[must_use]
    pub fn within(self, rounding: f64) -> Self {
        Self {
            measured: Measured::Within(rounding),
            ..self
        }
    }

    /// The rounding stated ([`Self::within`]), if one is.
    #[must_use]
    pub fn stated_rounding(&self) -> Option<f64> {
        match self.measured {
            Measured::Within(rounding) => Some(rounding),
            Measured::No | Measured::ByDimension => None,
        }
    }

    /// Whether the value is marked measured ([`Self::of_measured`]).
    #[must_use]
    pub fn is_measured(&self) -> bool {
        !matches!(self.measured, Measured::No)
    }

    /// This unit, marked measured where `other` is.
    pub(crate) fn marked_with(self, other: &Self) -> Self {
        Self {
            measured: self.measured.or(other.measured),
            ..self
        }
    }

    /// The exponent of a unit of the metre alone (1 a length, 2 an area, 3
    /// a volume); `None` for any other, a plain number included.
    pub(crate) fn metres(&self) -> Option<i8> {
        let mut metre = Self::NONE;
        metre.exponents[0] = self.exponents[0];
        (self.exponents[0] != 0 && *self == metre).then_some(self.exponents[0])
    }

    /// The dimension a quantity of this unit is reported in: `Ok(None)`
    /// for a plain number or an amount of a currency, refused for a mix of
    /// a plane angle and another unit, which no dimension names.
    pub fn dimension(&self) -> Result<Option<QuantityDimension>, String> {
        if self.level {
            return Ok(Some(QuantityDimension::Level));
        }
        if self.currency.is_some() {
            return Ok(None);
        }
        let mut si = [0; 7];
        si.copy_from_slice(&self.exponents[..7]);
        match self.exponents[RADIAN] {
            0 => Ok(QuantityDimension::from_exponents(si)),
            1 if si == [0; 7] => Ok(Some(QuantityDimension::PlaneAngle)),
            _ => Err(message!(
                "{self} names no dimension a takeoff reports",
                self
            )),
        }
    }

    /// Whether a plain number is a value of this unit: a dimensionless one,
    /// or one counting a currency.
    pub fn takes_plain_numbers(&self) -> bool {
        self.currency.is_some() || self.is_plain()
    }

    /// Whether a quantity of `dimension` is a value of this unit.
    pub fn takes(&self, dimension: QuantityDimension) -> bool {
        self.currency.is_none() && *self == Self::of(Some(dimension))
    }

    /// Whether it counts a currency, so a column of it is a number column
    /// labelled with its unit.
    pub fn counts_currency(&self) -> bool {
        self.currency.is_some()
    }

    /// The unit however its value was come by: what a declaration of a
    /// dimension, not a value, states.
    #[must_use]
    pub(crate) fn dimensional(self) -> Self {
        Self {
            reading: Reading::Stated,
            measured: Measured::No,
            ..self
        }
    }

    fn reading(&self, reading: Reading) -> Self {
        Self {
            reading,
            ..self.clone()
        }
    }

    /// This unit where values of it and of the equal unit `other` are
    /// compared, or one of them is taken.
    ///
    /// # Errors
    ///
    /// A temperature stated with an offset beside a difference.
    pub(crate) fn compared(&self, other: &Self) -> Result<Self, String> {
        match (self.reading, other.reading) {
            (Reading::Point, Reading::Difference) | (Reading::Difference, Reading::Point) => {
                Err(message!(
                    "a temperature stated in {OFFSET} is compared with what a subtraction leaves, which may be a difference of temperatures; state the limit in `K`",
                    OFFSET
                ))
            }
            (Reading::Stated, reading) | (reading, _) => {
                Ok(self.reading(reading).marked_with(other))
            }
        }
    }

    /// This unit where a value of the equal unit `other` is added.
    ///
    /// # Errors
    ///
    /// A level, which is logarithmic; or a temperature stated with an offset added to anything but a
    /// difference: the amount added is a difference, stated in `K`.
    pub(crate) fn added(&self, other: &Self) -> Result<Self, String> {
        use Reading::{Difference, Point, Stated};
        self.logarithmic()?;
        let reading = match (self.reading, other.reading) {
            (Point, Difference) | (Difference, Point) => Point,
            (Point, _) | (_, Point) => {
                return Err(message!(
                    "a temperature stated in {OFFSET} is no amount to add; state both in `K`",
                    OFFSET
                ));
            }
            (Difference, Difference) => Difference,
            _ => Stated,
        };
        Ok(self.reading(reading).marked_with(other))
    }

    /// This unit where a value of the equal unit `other` is subtracted.
    ///
    /// # Errors
    ///
    /// A level, or a temperature stated with an offset subtracted from a difference.
    pub(crate) fn subtracted(&self, other: &Self) -> Result<Self, String> {
        use Reading::{Difference, Point, Stated};
        self.logarithmic()?;
        let reading = match (self.reading, other.reading) {
            (Difference, Point) => {
                return Err(message!(
                    "a temperature stated in {OFFSET} is subtracted from a difference of temperatures; state the amount in `K`",
                    OFFSET
                ));
            }
            (reading @ (Point | Stated), Difference) => reading,
            _ if self.is_kelvin() => Difference,
            _ => Stated,
        };
        Ok(self.reading(reading).marked_with(other))
    }

    /// Refuses a value of this unit in a product, a quotient, a sum over
    /// members or a negation, whose outcome depends on where the scale has
    /// its zero.
    ///
    /// # Errors
    ///
    /// A level, or a temperature stated with an offset.
    pub(crate) fn scaled(&self) -> Result<(), String> {
        self.logarithmic()?;
        self.rounded()
    }

    /// Refuses rounding a value of this unit to a multiple of a step.
    ///
    /// # Errors
    ///
    /// A temperature stated with an offset: its steps would be the
    /// kelvin's.
    pub(crate) fn rounded(&self) -> Result<(), String> {
        if self.reading == Reading::Point {
            return Err(message!(
                "a temperature stated in {OFFSET} is not scaled, summed or rounded, since its zero is not the kelvin's; state it in `K`",
                OFFSET
            ));
        }
        Ok(())
    }

    /// Refuses a mean of values of this unit, or a value interpolated
    /// between two: a weighted sum of them.
    ///
    /// # Errors
    ///
    /// A level: the mean of two levels is not the level of the mean.
    pub(crate) fn logarithmic(&self) -> Result<(), String> {
        if self.level {
            return Err(
                "a level in `dB` is logarithmic, so it is never added, scaled or averaged".into(),
            );
        }
        Ok(())
    }

    fn is_kelvin(&self) -> bool {
        let mut kelvin = Self::NONE;
        kelvin.exponents[KELVIN] = 1;
        *self == kelvin
    }

    /// This unit times `other` raised to `sign` (1 multiplies, -1 divides).
    ///
    /// # Errors
    ///
    /// An exponent overflowing, two different currencies, or a value no
    /// product takes, such as a temperature stated in `°C`.
    pub fn times(&self, other: &Self, sign: i8) -> Result<Self, String> {
        self.scaled()?;
        other.scaled()?;
        let mut exponents = self.exponents;
        for (exponent, added) in exponents.iter_mut().zip(other.exponents) {
            *exponent = added
                .checked_mul(sign)
                .and_then(|added| exponent.checked_add(added))
                .ok_or_else(|| "a unit exponent overflows".to_owned())?;
        }
        let currency = match (&self.currency, &other.currency) {
            (None, None) => None,
            (Some(own), None) => Some(*own),
            (None, Some((code, exponent))) => Some((*code, exponent * sign)),
            (Some((code, own)), Some((other_code, exponent))) if code == other_code => {
                Some((*code, own + exponent * sign))
            }
            (Some((code, _)), Some((other_code, _))) => {
                return Err(message!(
                    "it mixes the currencies {code} and {other_code}",
                    code,
                    other_code
                ));
            }
        };
        Ok(Self {
            exponents,
            currency: currency.filter(|(_, exponent)| *exponent != 0),
            level: false,
            // A share of a difference is one.
            reading: match (self.is_plain(), other.is_plain()) {
                (false, true) => self.reading,
                (true, false) if sign == 1 => other.reading,
                _ => Reading::Stated,
            },
            measured: self.measured.or(other.measured),
        })
    }
}

impl std::fmt::Display for Unit {
    /// `m²`, `EUR·m⁻²`, `1` for a plain number.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = Vec::new();
        if let Some((code, exponent)) = &self.currency {
            parts.push(power(&code.to_string(), *exponent));
        }
        for (base, exponent) in BASES.iter().zip(self.exponents) {
            if exponent != 0 {
                parts.push(power(base, exponent));
            }
        }
        if self.level {
            f.write_str("dB")
        } else if parts.is_empty() {
            f.write_str("1")
        } else {
            f.write_str(&parts.join("·"))
        }
    }
}

fn power(base: &str, exponent: i8) -> String {
    if exponent == 1 {
        return base.to_owned();
    }
    let digits: String = exponent
        .to_string()
        .chars()
        .map(|digit| match digit {
            '-' => '⁻',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            _ => '⁰',
        })
        .collect();
    format!("{base}{digits}")
}

/// One unit symbol a written unit may use: its scale to the coherent unit
/// and its exponents of the SI base units and the radian.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitSymbol {
    pub symbol: &'static str,
    /// Other spellings of the same symbol.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub aliases: &'static [&'static str],
    /// The factor to the coherent unit (`mm` is `0.001` m).
    pub scale: f64,
    /// What is added after scaling (`°C` is 273.15 K more). A unit with an
    /// offset is only the whole unit of a literal, a table cell or a
    /// catalogue column ([`parse_whole_unit`]), never part of one.
    #[serde(skip_serializing_if = "is_zero")]
    pub offset: f64,
    /// Exponents of `m`, `kg`, `s`, `A`, `K`, `mol`, `cd` and `rad`.
    pub exponents: [i8; 8],
    /// Whether it states a level (`dB`), a dimension of its own beside the
    /// base units: such a symbol is a whole unit, never part of one, and
    /// its values are never compared with a plain number.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub level: bool,
    pub label: &'static [axioval_ir::measured::LocalizedText],
}

#[allow(clippy::trivially_copy_pass_by_ref)] // As serde calls it.
fn is_zero(offset: &f64) -> bool {
    *offset == 0.0
}

/// The units with an offset, for refusals.
const OFFSET: &str = "`°C`";

const fn e(m: i8, kg: i8, s: i8, a: i8, k: i8, rad: i8) -> [i8; 8] {
    [m, kg, s, a, k, 0, 0, rad]
}

/// Every unit symbol a written unit may use, in a stable order; a factor
/// may raise it to a power, and a currency (three capital letters) or `1`
/// stands beside them.
pub const UNIT_SYMBOLS: &[UnitSymbol] = &[
    UnitSymbol {
        symbol: "m",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(1, 0, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("metre", "Meter"),
    },
    UnitSymbol {
        symbol: "cm",
        aliases: &[],
        scale: 1e-2,
        offset: 0.0,
        exponents: e(1, 0, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("centimetre", "Zentimeter"),
    },
    UnitSymbol {
        symbol: "mm",
        aliases: &[],
        scale: 1e-3,
        offset: 0.0,
        exponents: e(1, 0, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("millimetre", "Millimeter"),
    },
    UnitSymbol {
        symbol: "km",
        aliases: &[],
        scale: 1e3,
        offset: 0.0,
        exponents: e(1, 0, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("kilometre", "Kilometer"),
    },
    UnitSymbol {
        symbol: "l",
        aliases: &["L"],
        scale: 1e-3,
        offset: 0.0,
        exponents: e(3, 0, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("litre", "Liter"),
    },
    UnitSymbol {
        symbol: "g",
        aliases: &[],
        scale: 1e-3,
        offset: 0.0,
        exponents: e(0, 1, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("gram", "Gramm"),
    },
    UnitSymbol {
        symbol: "kg",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(0, 1, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("kilogram", "Kilogramm"),
    },
    UnitSymbol {
        symbol: "t",
        aliases: &[],
        scale: 1e3,
        offset: 0.0,
        exponents: e(0, 1, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("tonne", "Tonne"),
    },
    UnitSymbol {
        symbol: "s",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(0, 0, 1, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("second", "Sekunde"),
    },
    UnitSymbol {
        symbol: "min",
        aliases: &[],
        scale: 60.0,
        offset: 0.0,
        exponents: e(0, 0, 1, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("minute", "Minute"),
    },
    UnitSymbol {
        symbol: "h",
        aliases: &[],
        scale: 3600.0,
        offset: 0.0,
        exponents: e(0, 0, 1, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("hour", "Stunde"),
    },
    UnitSymbol {
        symbol: "A",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(0, 0, 0, 1, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("ampere", "Ampere"),
    },
    UnitSymbol {
        symbol: "K",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(0, 0, 0, 0, 1, 0),
        level: false,
        label: &axioval_ir::measured::en_de("kelvin", "Kelvin"),
    },
    UnitSymbol {
        symbol: "°C",
        aliases: &["degC"],
        scale: 1.0,
        offset: 273.15,
        exponents: e(0, 0, 0, 0, 1, 0),
        level: false,
        label: &axioval_ir::measured::en_de("degree Celsius", "Grad Celsius"),
    },
    UnitSymbol {
        symbol: "mol",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: [0, 0, 0, 0, 0, 1, 0, 0],
        level: false,
        label: &axioval_ir::measured::en_de("mole", "Mol"),
    },
    UnitSymbol {
        symbol: "cd",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: [0, 0, 0, 0, 0, 0, 1, 0],
        level: false,
        label: &axioval_ir::measured::en_de("candela", "Candela"),
    },
    // The steradian counts as 1, as SI counts it, so a luminous flux is
    // `cd` and an illuminance `cd/m²`, the dimension of a luminance.
    UnitSymbol {
        symbol: "lm",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: [0, 0, 0, 0, 0, 0, 1, 0],
        level: false,
        label: &axioval_ir::measured::en_de("lumen", "Lumen"),
    },
    UnitSymbol {
        symbol: "lx",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: [-2, 0, 0, 0, 0, 0, 1, 0],
        level: false,
        label: &axioval_ir::measured::en_de("lux", "Lux"),
    },
    UnitSymbol {
        symbol: "rad",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(0, 0, 0, 0, 0, 1),
        level: false,
        label: &axioval_ir::measured::en_de("radian", "Radiant"),
    },
    UnitSymbol {
        symbol: "deg",
        aliases: &["°"],
        scale: std::f64::consts::PI / 180.0,
        offset: 0.0,
        exponents: e(0, 0, 0, 0, 0, 1),
        level: false,
        label: &axioval_ir::measured::en_de("degree", "Grad"),
    },
    UnitSymbol {
        symbol: "N",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(1, 1, -2, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("newton", "Newton"),
    },
    UnitSymbol {
        symbol: "kN",
        aliases: &[],
        scale: 1e3,
        offset: 0.0,
        exponents: e(1, 1, -2, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("kilonewton", "Kilonewton"),
    },
    UnitSymbol {
        symbol: "Pa",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(-1, 1, -2, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("pascal", "Pascal"),
    },
    UnitSymbol {
        symbol: "kPa",
        aliases: &[],
        scale: 1e3,
        offset: 0.0,
        exponents: e(-1, 1, -2, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("kilopascal", "Kilopascal"),
    },
    UnitSymbol {
        symbol: "MPa",
        aliases: &[],
        scale: 1e6,
        offset: 0.0,
        exponents: e(-1, 1, -2, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("megapascal", "Megapascal"),
    },
    UnitSymbol {
        symbol: "J",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(2, 1, -2, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("joule", "Joule"),
    },
    UnitSymbol {
        symbol: "kWh",
        aliases: &[],
        scale: 3.6e6,
        offset: 0.0,
        exponents: e(2, 1, -2, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("kilowatt-hour", "Kilowattstunde"),
    },
    UnitSymbol {
        symbol: "W",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: e(2, 1, -3, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("watt", "Watt"),
    },
    UnitSymbol {
        symbol: "kW",
        aliases: &[],
        scale: 1e3,
        offset: 0.0,
        exponents: e(2, 1, -3, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("kilowatt", "Kilowatt"),
    },
    UnitSymbol {
        symbol: "%",
        aliases: &[],
        scale: 1e-2,
        offset: 0.0,
        exponents: e(0, 0, 0, 0, 0, 0),
        level: false,
        label: &axioval_ir::measured::en_de("percent", "Prozent"),
    },
    UnitSymbol {
        symbol: "dB",
        aliases: &[],
        scale: 1.0,
        offset: 0.0,
        exponents: [0; 8],
        level: true,
        label: &axioval_ir::measured::en_de("decibel", "Dezibel"),
    },
];

/// The unit symbol written `name`.
fn symbol(name: &str) -> Option<&'static UnitSymbol> {
    UNIT_SYMBOLS
        .iter()
        .find(|unit| unit.symbol == name || unit.aliases.contains(&name))
}

/// The whole unit a value is stated in: its unit, and how a value written
/// in it reads in the coherent unit.
#[derive(Clone, Debug, PartialEq)]
pub struct WrittenUnit {
    scale: f64,
    offset: f64,
    unit: Unit,
}

impl WrittenUnit {
    /// The coherent unit values are read in.
    #[must_use]
    pub fn unit(&self) -> &Unit {
        &self.unit
    }

    /// `value`, stated in this unit, in the coherent unit: the double
    /// nearest the decimal stated, the offset added
    /// ([`coherent_from`](crate::decimal::coherent_from)), so `20 °C` is
    /// the same double as `293.15 K`.
    #[must_use]
    pub fn coherent(&self, value: f64) -> f64 {
        crate::decimal::coherent_from(value, self.scale, self.offset)
    }
}

/// The whole unit of a quantity literal, a table cell or a catalogue
/// column: any [`parse_unit`] reads, or a symbol with an offset (`°C`,
/// written `degC` in ASCII) alone.
///
/// # Errors
///
/// As [`parse_unit`].
pub fn parse_whole_unit(text: &str) -> Result<WrittenUnit, String> {
    if let Some(symbol) = symbol(text.trim()).filter(|symbol| symbol.offset != 0.0) {
        return Ok(WrittenUnit {
            scale: symbol.scale,
            offset: symbol.offset,
            unit: Unit {
                exponents: symbol.exponents,
                currency: None,
                level: false,
                reading: Reading::Point,
                measured: Measured::No,
            },
        });
    }
    let (scale, unit) = parse_unit(text)?;
    Ok(WrittenUnit {
        scale,
        offset: 0.0,
        unit,
    })
}

/// A unit as written, such as `m2`, `m²`, `EUR/m²`, `W/(m·K)` or
/// `W/m²·K`, and its scale to the coherent unit: factors joined by `·` or
/// `*`, each a symbol with an optional exponent (`2`, `²`, `^-1`, `⁻¹`),
/// every factor after the one `/` dividing, whether or not parentheses
/// enclose them (`W/(m·K)` is `W/m·K`). A currency is three capital
/// letters (`EUR`); `1` is a plain number.
///
/// ```text
/// unit        := "1" | numerator [ "/" denominator ]
/// numerator   := "1" | product
/// denominator := product | "(" product ")"
/// product     := factor ( ( "·" | "*" ) factor )*
/// factor      := symbol [ exponent ]
/// ```
///
/// A level's unit (`dB`) is only a whole unit, since a level is logarithmic,
/// and a frequency weighting written after it (`dB(A)`) is no unit.
///
/// A unit with an offset is no scale and is refused, alone, in a compound
/// unit and in a power, naming the unit to write instead;
/// [`parse_whole_unit`] reads it where a value is stated.
///
/// A second `/`, a parenthesis anywhere but around the whole denominator,
/// a nested, unclosed or empty group, and anything after the closing
/// parenthesis are refused, naming the character's position (counted from
/// one, in the unit without surrounding blanks).
pub fn parse_unit(text: &str) -> Result<(f64, Unit), String> {
    let text = text.trim();
    if text == "1" {
        return Ok((1.0, Unit::NONE));
    }
    if let Some(symbol) = symbol(text).filter(|symbol| symbol.level) {
        return Ok((symbol.scale, Unit::DECIBEL));
    }
    if let Some(weighting) = weighting(text) {
        return Err(message!(
            "unit `{text}`: `{weighting}` is a frequency weighting, which says what was measured and is no part of a unit; write `dB`",
            text,
            weighting
        ));
    }
    let (numerator, denominator) =
        split_unit(text).map_err(|why| message!("unit `{text}`: {why}", text, why))?;
    let mut scale = 1.0;
    let mut unit = Unit::NONE;
    for (part, sign) in [(numerator, 1), (denominator.unwrap_or(""), -1)] {
        if sign == -1 && denominator.is_none() {
            continue;
        }
        if part.trim() == "1" && sign == 1 {
            continue;
        }
        for factor in part.split(['·', '*']) {
            let (factor_scale, factor_unit) = factor_unit(factor.trim())
                .map_err(|why| message!("unit `{text}`: {why}", text, why))?;
            scale = if sign == 1 {
                scale * factor_scale
            } else {
                scale / factor_scale
            };
            unit = unit
                .times(&factor_unit, sign)
                .map_err(|why| message!("unit `{text}`: {why}", text, why))?;
        }
    }
    Ok((scale, unit))
}

/// The frequency weighting written after a level's unit, as in `dB(A)`.
fn weighting(text: &str) -> Option<&str> {
    UNIT_SYMBOLS
        .iter()
        .filter(|symbol| symbol.level)
        .find_map(|symbol| text.strip_prefix(symbol.symbol))
        .map(str::trim)
        .filter(|rest| rest.starts_with('(') && rest.ends_with(')'))
}

/// A unit's numerator and, if it divides, its denominator, without the
/// parentheses that may enclose it.
fn split_unit(text: &str) -> Result<(&str, Option<&str>), String> {
    let mut solidus = None;
    // Each group end as its position (from one) and its byte index.
    let mut open: Option<(usize, usize)> = None;
    let mut close: Option<(usize, usize)> = None;
    for (position, (index, character)) in (1..).zip(text.char_indices()) {
        if let Some((closed, _)) = close
            && !character.is_whitespace()
        {
            return Err(message!(
                "`{character}` at character {position} follows the parenthesis closed at character {closed}; write every divisor inside it",
                character,
                position,
                closed
            ));
        }
        match character {
            '/' if solidus.is_some() => {
                return Err(message!(
                    "it divides twice, at character {position}; write every divisor after one `/`, in parentheses where there are several",
                    position
                ));
            }
            '/' => solidus = Some(index),
            '(' if open.is_some() => {
                return Err(message!(
                    "`(` at character {position} nests a group; write every divisor in one pair of parentheses",
                    position
                ));
            }
            '(' if solidus.is_some_and(|solidus| text[solidus + 1..index].trim().is_empty()) => {
                open = Some((position, index));
            }
            '(' => {
                return Err(message!(
                    "`(` at character {position} does not open the denominator; only the factors after `/` may be enclosed in parentheses",
                    position
                ));
            }
            ')' => match open {
                None => {
                    return Err(message!(
                        "`)` at character {position} closes no `(`",
                        position
                    ));
                }
                Some((opened, start)) => {
                    if text[start + 1..index].trim().is_empty() {
                        return Err(message!(
                            "the parentheses at character {opened} enclose no unit",
                            opened
                        ));
                    }
                    close = Some((position, index));
                }
            },
            _ => {}
        }
    }
    let Some(solidus) = solidus else {
        return Ok((text, None));
    };
    let denominator = match (open, close) {
        (None, _) => &text[solidus + 1..],
        (Some((opened, _)), None) => {
            return Err(message!(
                "`(` at character {opened} is never closed",
                opened
            ));
        }
        (Some((_, start)), Some((_, end))) => &text[start + 1..end],
    };
    Ok((&text[..solidus], Some(denominator)))
}

/// One factor of a unit: a symbol and its exponent.
fn factor_unit(factor: &str) -> Result<(f64, Unit), String> {
    let split = factor
        .char_indices()
        .find(|(_, character)| !(character.is_ascii_alphabetic() || matches!(character, '°' | '%')))
        .map_or(factor.len(), |(index, _)| index);
    let (name, exponent) = factor.split_at(split);
    if name.is_empty() {
        return Err(message!("`{factor}` names no unit", factor));
    }
    let exponent =
        exponent_of(exponent).ok_or_else(|| message!("`{factor}` has no exponent", factor))?;
    let (scale, exponents) = match symbol(name) {
        Some(found) if found.offset != 0.0 => {
            return Err(message!(
                "`{name}` has an offset, so it is only the whole unit of a literal, a table cell or a catalogue column; write `K` in a compound unit, a power, a conversion or for a difference",
                name
            ));
        }
        Some(found) if found.level => {
            return Err(message!(
                "`{name}` states a level, which is logarithmic, so it is only a whole unit, never part of one or raised to a power",
                name
            ));
        }
        Some(found) => (found.scale, found.exponents),
        None => {
            let code = Code::parse(name)
                .ok_or_else(|| message!("`{name}` is no unit symbol or currency code", name))?;
            let unit = Unit {
                currency: Some((code, 1)),
                ..Unit::NONE
            };
            return Ok((1.0, unit.pow(exponent)?));
        }
    };
    let unit = Unit {
        exponents,
        currency: None,
        level: false,
        reading: Reading::Stated,
        measured: Measured::No,
    }
    .pow(exponent)?;
    Ok((scale.powi(i32::from(exponent)), unit))
}

impl Unit {
    /// This unit raised to `exponent`.
    ///
    /// # Errors
    ///
    /// An exponent overflowing, or a value no product takes.
    pub fn pow(&self, exponent: i8) -> Result<Self, String> {
        self.scaled()?;
        let overflow = || "a unit exponent overflows".to_owned();
        let mut exponents = self.exponents;
        for value in &mut exponents {
            *value = value.checked_mul(exponent).ok_or_else(overflow)?;
        }
        let currency = match &self.currency {
            Some((code, own)) => Some((*code, own.checked_mul(exponent).ok_or_else(overflow)?)),
            None => None,
        };
        Ok(Self {
            exponents,
            currency,
            level: false,
            reading: Reading::Stated,
            measured: self.measured,
        })
    }
}

/// An exponent as written after a symbol: nothing (1), digits, `^` and
/// digits with an optional `-`, or superscripts.
fn exponent_of(text: &str) -> Option<i8> {
    if text.is_empty() {
        return Some(1);
    }
    let plain: String = text
        .trim_start_matches('^')
        .chars()
        .map(|character| match character {
            '⁻' => '-',
            '⁰' => '0',
            '¹' => '1',
            '²' => '2',
            '³' => '3',
            '⁴' => '4',
            '⁵' => '5',
            '⁶' => '6',
            '⁷' => '7',
            '⁸' => '8',
            '⁹' => '9',
            other => other,
        })
        .collect();
    plain.parse::<i8>().ok().filter(|exponent| *exponent != 0)
}

#[cfg(test)]
#[allow(clippy::float_cmp)]
mod tests {
    use super::{parse_unit, parse_whole_unit};
    use axioval_ir::QuantityDimension;

    #[test]
    fn units_parse_with_scales_exponents_and_currencies() {
        let (scale, unit) = parse_unit("EUR/m²").unwrap();
        assert_eq!(scale, 1.0);
        assert_eq!(unit.to_string(), "EUR·m⁻²");
        assert!(unit.dimension().unwrap().is_none());
        let (scale, unit) = parse_unit("cm2").unwrap();
        assert!((scale - 1e-4).abs() < 1e-18);
        assert_eq!(unit.dimension().unwrap(), Some(QuantityDimension::Area));
        let (_, unit) = parse_unit("W/m^2·K").unwrap();
        assert_eq!(unit.to_string(), "kg·s⁻³·K⁻¹");
        assert_eq!(parse_unit("m⁻¹").unwrap().1.to_string(), "m⁻¹");
        assert_eq!(parse_unit("1").unwrap().1.to_string(), "1");
        assert!(parse_unit("parsec").is_err());
        assert!(parse_unit("m/s/s").is_err());
        assert!(parse_unit("EUR·USD").is_err());
        assert!(parse_unit("rad·m").unwrap().1.dimension().is_err());
    }

    #[test]
    fn a_celsius_temperature_is_a_whole_unit_with_an_offset() {
        for text in ["°C", "degC", " °C "] {
            let celsius = parse_whole_unit(text).unwrap();
            assert_eq!(celsius.unit(), &parse_unit("K").unwrap().1);
            for (written, kelvin) in [
                (20.0, 293.15),
                (18.0, 291.15),
                (-273.15, 0.0),
                (0.0, 273.15),
                (-10.5, 262.65),
                (36.6, 309.75),
            ] {
                assert_eq!(celsius.coherent(written), kelvin, "{written}");
            }
            assert!(!celsius.coherent(f64::MAX * 2.0).is_finite());
        }
        for text in [
            "°C",
            "degC",
            "°C²",
            "degC2",
            "°C^-1",
            "W/(m²·°C)",
            "W/m²·degC",
            "1/°C",
            "°C·m",
        ] {
            let why = parse_unit(text).unwrap_err();
            assert!(why.contains("write `K`"), "{text}: {why}");
            if !["°C", "degC"].contains(&text) {
                assert_eq!(parse_whole_unit(text).unwrap_err(), why);
            }
        }
        // The degree of an angle stays one.
        assert_eq!(parse_unit("°").unwrap(), parse_unit("deg").unwrap());
        assert!(parse_unit("C").is_err());
        // Any other whole unit reads as before.
        assert_eq!(parse_whole_unit("mm").unwrap().coherent(950.0), 0.95);
    }

    /// A temperature stated in degrees Celsius is never taken for a
    /// difference, whichever way the two meet.
    #[test]
    fn a_celsius_temperature_meets_no_difference() {
        let kelvin = parse_unit("K").unwrap().1;
        let point = parse_whole_unit("°C").unwrap().unit().clone();
        let difference = kelvin.subtracted(&kelvin).unwrap();
        // All are kelvin.
        assert_eq!(point, kelvin);
        assert_eq!(point, difference);
        for (left, right, compared, added, subtracted) in [
            (&point, &kelvin, true, false, true),
            (&point, &point, true, false, true),
            (&point, &difference, false, true, true),
            (&kelvin, &point, true, false, true),
            (&kelvin, &difference, true, true, true),
            (&difference, &point, false, true, false),
            (&difference, &difference, true, true, true),
        ] {
            let case = format!("{left:?} {right:?}");
            assert_eq!(left.compared(right).is_ok(), compared, "compare {case}");
            assert_eq!(left.added(right).is_ok(), added, "add {case}");
            assert_eq!(
                left.subtracted(right).is_ok(),
                subtracted,
                "subtract {case}"
            );
        }
        // 25 °C less 20 °C is 5 K, compared with kelvin alone.
        let five = point.subtracted(&point).unwrap();
        assert!(five.compared(&kelvin).is_ok() && five.compared(&point).is_err());
        // Twice a difference is one; twice 20 °C is refused.
        let plain = super::Unit::NONE;
        assert!(five.times(&plain, 1).unwrap().compared(&point).is_err());
        assert!(point.times(&plain, 1).is_err() && plain.times(&point, -1).is_err());
        assert!(point.scaled().is_err());
        // Other units carry no reading.
        let metre = parse_unit("m").unwrap().1;
        let left = metre.subtracted(&metre).unwrap();
        assert!(left.compared(&metre).is_ok() && left.scaled().is_ok());
    }

    #[test]
    fn a_level_is_a_dimension_of_its_own() {
        let (scale, level) = parse_unit("dB").unwrap();
        assert_eq!((scale, &level), (1.0, &super::Unit::DECIBEL));
        assert_eq!(parse_whole_unit("dB").unwrap().coherent(52.5), 52.5);
        assert_eq!(level.to_string(), "dB");
        assert_eq!(level.dimension(), Ok(Some(QuantityDimension::Level)));
        assert_eq!(super::Unit::of(Some(QuantityDimension::Level)), level);
        assert!(level.takes(QuantityDimension::Level));
        // No plain number, ratio or percentage.
        let plain = super::Unit::NONE;
        assert_ne!(level, plain);
        assert_ne!(level, parse_unit("%").unwrap().1);
        assert!(!level.is_plain() && !level.takes_plain_numbers());
        assert!(!plain.takes(QuantityDimension::Level));
        // Compared and rounded, never added, scaled or averaged.
        assert!(level.compared(&level).is_ok() && level.rounded().is_ok());
        for refused in [
            level.added(&level).map(drop),
            level.subtracted(&level).map(drop),
            level.scaled(),
            level.logarithmic(),
            level.times(&plain, 1).map(drop),
            plain.times(&level, -1).map(drop),
            level.pow(2).map(drop),
        ] {
            assert!(refused.unwrap_err().contains("logarithmic"));
        }
        assert!(level.sqrt().is_none());
        for (text, expected) in [
            ("dB/m", "only a whole unit"),
            ("dB²", "only a whole unit"),
            ("1/dB", "only a whole unit"),
            ("dB(A)", "`(A)` is a frequency weighting"),
            ("dB (C)", "`(C)` is a frequency weighting"),
            ("dBA", "is no unit symbol"),
            ("db", "is no unit symbol"),
        ] {
            let why = parse_unit(text).unwrap_err();
            assert!(why.contains(expected), "{text}: {why}");
        }
    }

    #[test]
    fn lux_is_lumen_and_candela_per_square_metre() {
        let lux = parse_unit("lx").unwrap();
        assert_eq!(lux.0, 1.0);
        assert_eq!(lux.1.to_string(), "m⁻²·cd");
        assert_eq!(parse_unit("lm/m²").unwrap(), lux);
        assert_eq!(parse_unit("cd/m²").unwrap(), lux);
        assert_eq!(parse_unit("lx·m²").unwrap(), parse_unit("lm").unwrap());
        assert_eq!(parse_unit("lm").unwrap(), parse_unit("cd").unwrap());
        assert_ne!(lux, parse_unit("lm").unwrap());
        // No prefix is implied.
        assert!(parse_unit("klx").is_err());
    }

    #[test]
    fn a_parenthesised_denominator_divides_by_every_factor_in_it() {
        for (grouped, plain) in [
            ("W/(m·K)", "W/m·K"),
            ("W/(m²·K)", "W/m²·K"),
            ("kg/(m·s²)", "kg/m·s²"),
            ("W / ( m * K )", "W/m*K"),
            ("EUR/(m2)", "EUR/m2"),
            ("1/(s)", "1/s"),
            ("kW/(km·h^-1)", "kW/km·h^-1"),
        ] {
            assert_eq!(parse_unit(grouped), parse_unit(plain), "{grouped}");
        }
        assert_eq!(parse_unit("W/(m·K)").unwrap().1.to_string(), "m·kg·s⁻³·K⁻¹");
        let (scale, _) = parse_unit("kN/(mm·m)").unwrap();
        assert!((scale - 1e6).abs() < 1e-6);
    }

    #[test]
    fn malformed_groups_are_refused_naming_the_position() {
        for (text, expected) in [
            ("W/(m·K", "`(` at character 3 is never closed"),
            ("W/m·K)", "`)` at character 6 closes no `(`"),
            ("W/()", "the parentheses at character 3 enclose no unit"),
            ("W/( )", "the parentheses at character 3 enclose no unit"),
            ("W/((m))", "`(` at character 4 nests a group"),
            (
                "W/(m)·K",
                "`·` at character 6 follows the parenthesis closed at character 5",
            ),
            (
                "W/(m)²",
                "`²` at character 6 follows the parenthesis closed at character 5",
            ),
            (
                "W/(m)(K)",
                "`(` at character 6 follows the parenthesis closed at character 5",
            ),
            ("(W)/m", "`(` at character 1 does not open the denominator"),
            (
                "W/m·(K)",
                "`(` at character 5 does not open the denominator",
            ),
            ("W/(m/K)", "it divides twice, at character 5"),
            ("m/s/s", "it divides twice, at character 4"),
            (
                "W/(m)/K",
                "`/` at character 6 follows the parenthesis closed at character 5",
            ),
        ] {
            let why = parse_unit(text).unwrap_err();
            assert!(why.starts_with(&format!("unit `{text}`: ")), "{why}");
            assert!(why.contains(expected), "{text}: {why}");
        }
    }
}
