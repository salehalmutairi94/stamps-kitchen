//! Arithmetic for an explicitly selected, directed conversion factor.

use super::{Conversion, Decimal, MAX_SCALED, MeasurementError, SCALE};

// Multiply by a positive factor once, rounding only at the output boundary.
pub fn multiply_by_factor(
    quantity: Decimal,
    factor: Decimal,
) -> Result<Conversion, MeasurementError> {
    if factor.0 == 0 {
        return Err(MeasurementError::NonPositiveFactor);
    }
    let numerator = quantity
        .0
        .checked_mul(factor.0)
        .ok_or(MeasurementError::OutOfRange)?;
    let remainder = numerator % SCALE;
    let rounded = numerator / SCALE + i128::from(remainder * 2 >= SCALE);
    if rounded > MAX_SCALED {
        return Err(MeasurementError::OutOfRange);
    }
    Ok(Conversion {
        quantity: Decimal::from_scaled(rounded)?,
        rounded: remainder != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Parse exact test fixtures without floating-point arithmetic.
    fn dec(value: &str) -> Decimal {
        value.parse().unwrap()
    }

    #[test]
    fn multiplies_directed_factor() {
        assert_eq!(
            multiply_by_factor(dec("125"), dec("1.04"))
                .unwrap()
                .quantity,
            dec("130")
        );
    }

    #[test]
    fn rounds_once() {
        let result = multiply_by_factor(dec("0.000001"), dec("0.5")).unwrap();
        assert_eq!(result.quantity, dec("0.000001"));
        assert!(result.rounded);
    }

    #[test]
    fn rejects_overflow_and_zero_factor() {
        assert_eq!(
            multiply_by_factor(dec("999999999999.999999"), dec("2")),
            Err(MeasurementError::OutOfRange)
        );
        assert_eq!(
            multiply_by_factor(dec("1"), dec("0")),
            Err(MeasurementError::NonPositiveFactor)
        );
    }
}
