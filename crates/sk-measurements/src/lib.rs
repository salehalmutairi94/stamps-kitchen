//! Exact, bounded quantity arithmetic for Stamps Kitchen.
//! This first increment supports same-dimension conversions only.

use std::fmt;
use std::str::FromStr;

// PostgreSQL NUMERIC(18,6): twelve integer digits and six fractional digits.
const SCALE: i128 = 1_000_000;
const MAX_SCALED: i128 = 999_999_999_999_999_999;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasurementError {
    InvalidDecimal,
    OutOfRange,
    NonPositiveFactor,
    IncompatibleDimensions,
}

// Store a non-negative quantity as an integer number of millionths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal(i128);

impl Decimal {
    // Check the storage bound after each arithmetic operation.
    fn from_scaled(value: i128) -> Result<Self, MeasurementError> {
        if !(0..=MAX_SCALED).contains(&value) {
            return Err(MeasurementError::OutOfRange);
        }
        Ok(Self(value))
    }

    // Addition never uses floating-point arithmetic.
    pub fn checked_add(self, other: Self) -> Result<Self, MeasurementError> {
        let sum = self
            .0
            .checked_add(other.0)
            .ok_or(MeasurementError::OutOfRange)?;
        Self::from_scaled(sum)
    }
}

impl Decimal {
    // Construct from exact millionths using the existing storage-bound check.
    pub fn from_micros(value: i128) -> Result<Self, MeasurementError> {
        Self::from_scaled(value)
    }

    // Expose exact millionths without parsing or floating-point conversion.
    pub fn as_micros(self) -> i128 {
        self.0
    }
}

impl FromStr for Decimal {
    type Err = MeasurementError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        // Match the API decimal-string syntax, with a bounded input length.
        if input.is_empty() || input.len() > 128 {
            return Err(MeasurementError::InvalidDecimal);
        }
        let (whole, fractional) = match input.split_once('.') {
            Some((whole, fractional)) => {
                if fractional.is_empty() || fractional.len() > 6 {
                    return Err(MeasurementError::InvalidDecimal);
                }
                (whole, fractional)
            }
            None => (input, ""),
        };
        // Reject signs, exponent notation, spaces and non-ASCII digits.
        if whole.is_empty()
            || !whole.bytes().all(|b| b.is_ascii_digit())
            || !fractional.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(MeasurementError::InvalidDecimal);
        }
        // Strip leading zeros before parsing to avoid unnecessary overflow.
        let whole = whole.trim_start_matches('0');
        if whole.len() > 12 {
            return Err(MeasurementError::OutOfRange);
        }
        let integer: i128 = if whole.is_empty() {
            0
        } else {
            whole.parse().map_err(|_| MeasurementError::OutOfRange)?
        };
        let fraction: i128 = if fractional.is_empty() {
            0
        } else {
            fractional
                .parse::<i128>()
                .map_err(|_| MeasurementError::InvalidDecimal)?
                * 10_i128.pow((6 - fractional.len()) as u32)
        };
        Self::from_scaled(integer * SCALE + fraction)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Serialize without scientific notation or more than six decimals.
        let whole = self.0 / SCALE;
        let fraction = self.0 % SCALE;
        if fraction == 0 {
            return write!(f, "{whole}");
        }
        let digits = format!("{fraction:06}");
        write!(f, "{whole}.{}", digits.trim_end_matches('0'))
    }
}

// These are the three dimensions currently supported by food.units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Mass,
    Volume,
    Count,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit {
    dimension: Dimension,
    factor_to_base: Decimal,
}

impl Unit {
    // Require a strictly positive conversion factor.
    pub fn new(dimension: Dimension, factor_to_base: Decimal) -> Result<Self, MeasurementError> {
        if factor_to_base.0 == 0 {
            return Err(MeasurementError::NonPositiveFactor);
        }
        Ok(Self {
            dimension,
            factor_to_base,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conversion {
    pub quantity: Decimal,
    // Rounding is not the same as an estimated source measurement.
    pub rounded: bool,
}

// Convert once using a checked integer ratio; never round intermediate values.
pub fn convert_same_dimension(
    quantity: Decimal,
    from: Unit,
    to: Unit,
) -> Result<Conversion, MeasurementError> {
    if from.dimension != to.dimension {
        return Err(MeasurementError::IncompatibleDimensions);
    }
    let numerator = quantity
        .0
        .checked_mul(from.factor_to_base.0)
        .ok_or(MeasurementError::OutOfRange)?;
    let denominator = to.factor_to_base.0;
    let quotient = numerator / denominator;
    let remainder = numerator % denominator;
    // Round half up once at the six-decimal output boundary.
    let increment = if remainder * 2 >= denominator { 1 } else { 0 };
    let result = Decimal::from_scaled(
        quotient
            .checked_add(increment)
            .ok_or(MeasurementError::OutOfRange)?,
    )?;
    Ok(Conversion {
        quantity: result,
        rounded: remainder != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dec(value: &str) -> Decimal {
        value.parse().unwrap()
    }

    fn unit(dimension: Dimension, factor: &str) -> Unit {
        Unit::new(dimension, dec(factor)).unwrap()
    }

    #[test]
    fn exact_decimal_addition() {
        assert_eq!(
            dec("0.100").checked_add(dec("0.200")).unwrap(),
            dec("0.300")
        );
    }

    #[test]
    fn kilograms_to_grams() {
        let result = convert_same_dimension(
            dec("2.5"),
            unit(Dimension::Mass, "1000"),
            unit(Dimension::Mass, "1"),
        )
        .unwrap();
        assert_eq!(result.quantity.to_string(), "2500");
        assert!(!result.rounded);
    }

    #[test]
    fn litres_to_millilitres() {
        let result = convert_same_dimension(
            dec("1.5"),
            unit(Dimension::Volume, "1000"),
            unit(Dimension::Volume, "1"),
        )
        .unwrap();
        assert_eq!(result.quantity, dec("1500"));
    }

    #[test]
    fn grams_to_kilograms() {
        let result = convert_same_dimension(
            dec("1234.5"),
            unit(Dimension::Mass, "1"),
            unit(Dimension::Mass, "1000"),
        )
        .unwrap();
        assert_eq!(result.quantity, dec("1.2345"));
        assert!(!result.rounded);
    }

    #[test]
    fn rejects_cross_dimension_without_rule() {
        assert_eq!(
            convert_same_dimension(
                dec("100"),
                unit(Dimension::Volume, "1"),
                unit(Dimension::Mass, "1")
            ),
            Err(MeasurementError::IncompatibleDimensions)
        );
        assert_eq!(
            convert_same_dimension(
                dec("1"),
                unit(Dimension::Count, "1"),
                unit(Dimension::Mass, "1")
            ),
            Err(MeasurementError::IncompatibleDimensions)
        );
    }

    #[test]
    fn rejects_invalid_decimal_strings() {
        for value in [
            "",
            "-1",
            "+1",
            "1e3",
            " 1",
            "1.",
            ".5",
            "1.1234567",
            "NaN",
            "1.2.3",
        ] {
            assert!(value.parse::<Decimal>().is_err(), "{value}");
        }
    }

    #[test]
    fn enforces_storage_bound() {
        let maximum = dec("999999999999.999999");
        assert_eq!(maximum.to_string(), "999999999999.999999");
        assert_eq!(
            "1000000000000".parse::<Decimal>(),
            Err(MeasurementError::OutOfRange)
        );
        assert_eq!(
            maximum.checked_add(dec("0.000001")),
            Err(MeasurementError::OutOfRange)
        );
        assert_eq!(
            convert_same_dimension(
                maximum,
                unit(Dimension::Mass, "1000"),
                unit(Dimension::Mass, "1")
            ),
            Err(MeasurementError::OutOfRange)
        );
    }

    #[test]
    fn rounds_half_up_at_output_boundary() {
        let result = convert_same_dimension(
            dec("0.0005"),
            unit(Dimension::Mass, "1"),
            unit(Dimension::Mass, "1000"),
        )
        .unwrap();
        assert_eq!(result.quantity.to_string(), "0.000001");
        assert!(result.rounded);
    }

    #[test]
    fn permits_zero_quantity_but_not_zero_factor() {
        assert_eq!(
            Unit::new(Dimension::Mass, dec("0")),
            Err(MeasurementError::NonPositiveFactor)
        );
        let result = convert_same_dimension(
            dec("0"),
            unit(Dimension::Count, "1"),
            unit(Dimension::Count, "1"),
        )
        .unwrap();
        assert_eq!(result.quantity.to_string(), "0");
        assert!(!result.rounded);
    }

    #[test]
    fn canonical_decimal_display() {
        assert_eq!(dec("0001.230000").to_string(), "1.23");
        assert_eq!(dec("0.000001").to_string(), "0.000001");
    }
}

pub mod directed;
