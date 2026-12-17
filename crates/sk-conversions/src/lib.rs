//! Internal ingredient conversion service. No HTTP route is registered here.

pub mod recipe;

use serde::{Deserialize, Serialize};
use sk_measurements::directed::multiply_by_factor;
use sk_measurements::{Decimal, Dimension, MeasurementError, Unit, convert_same_dimension};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

// The approved API uses UUIDs and decimal strings, not JSON numbers.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConversionRequest {
    pub ingredient_id: Uuid,
    pub quantity: String,
    pub from_unit_id: Uuid,
    pub to_unit_id: Uuid,
}

// Keep source estimates separate from the rounding performed by arithmetic.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct ConversionResult {
    pub quantity: String,
    pub unit_id: Uuid,
    pub source_reference: String,
    pub estimated: bool,
}

#[derive(Debug)]
pub enum ConversionError {
    InvalidQuantity(MeasurementError),
    ResourceNotFound,
    IncompatibleUnit,
    RuleUnavailable,
    InvalidStoredData,
    Arithmetic(MeasurementError),
    Database(sqlx::Error),
}

// Read active resources and an eligible exact-pair rule in one database snapshot.
#[derive(Debug, FromRow)]
struct Candidate {
    from_dimension: String,
    to_dimension: String,
    from_factor: String,
    to_factor: String,
    rule_factor: Option<String>,
    rule_reference: Option<String>,
    estimated: Option<bool>,
}

// Energy is a nutrient measurement, not a physical ingredient quantity.
fn physical_dimension(value: &str) -> Result<Dimension, ConversionError> {
    match value {
        "MASS" => Ok(Dimension::Mass),
        "VOLUME" => Ok(Dimension::Volume),
        "COUNT" => Ok(Dimension::Count),
        "ENERGY" => Err(ConversionError::IncompatibleUnit),
        _ => Err(ConversionError::InvalidStoredData),
    }
}

// Database decimal values must remain exact and satisfy the arithmetic bounds.
fn stored_decimal(value: &str) -> Result<Decimal, ConversionError> {
    value
        .parse()
        .map_err(|_| ConversionError::InvalidStoredData)
}

// Resolve the request only from the selected database candidate.
fn calculate(
    quantity: Decimal,
    to_unit_id: Uuid,
    row: Candidate,
) -> Result<ConversionResult, ConversionError> {
    let from_dimension = physical_dimension(&row.from_dimension)?;
    let to_dimension = physical_dimension(&row.to_dimension)?;
    let from = Unit::new(from_dimension, stored_decimal(&row.from_factor)?)
        .map_err(|_| ConversionError::InvalidStoredData)?;
    let to = Unit::new(to_dimension, stored_decimal(&row.to_factor)?)
        .map_err(|_| ConversionError::InvalidStoredData)?;
    let (result, source_reference, estimated) = if from_dimension == to_dimension {
        // Same-dimension factors do not depend on food composition.
        (
            convert_same_dimension(quantity, from, to).map_err(ConversionError::Arithmetic)?,
            "SK:STANDARD_UNIT_FACTORS:v1".to_owned(),
            false,
        )
    } else {
        // A directed rule is already expressed in the requested unit pair.
        let factor = row.rule_factor.ok_or(ConversionError::RuleUnavailable)?;
        let reference = row
            .rule_reference
            .ok_or(ConversionError::InvalidStoredData)?;
        let estimated = row.estimated.ok_or(ConversionError::InvalidStoredData)?;
        let result = multiply_by_factor(quantity, stored_decimal(&factor)?)
            .map_err(ConversionError::Arithmetic)?;
        (result, reference, estimated)
    };
    Ok(ConversionResult {
        quantity: result.quantity.to_string(),
        unit_id: to_unit_id,
        source_reference,
        estimated,
    })
}

// A connection parameter permits callers to use a pool connection or transaction.
pub async fn convert(
    connection: &mut PgConnection,
    request: &ConversionRequest,
) -> Result<ConversionResult, ConversionError> {
    let quantity: Decimal = request
        .quantity
        .parse()
        .map_err(ConversionError::InvalidQuantity)?;
    // No implicit reciprocals, alternate unit pairs or preparation-state yields.
    let candidate = sqlx::query_as::<_, Candidate>(
        r#"
        SELECT f.dimension AS from_dimension, t.dimension AS to_dimension,
               f.factor_to_base::text AS from_factor, t.factor_to_base::text AS to_factor,
               c.factor::text AS rule_factor,
               CASE WHEN c.id IS NOT NULL THEN
                   concat('SK:conversion:', c.id, ':revision:', c.revision)
               END AS rule_reference,
               c.estimated
        FROM food.v_active_ingredients i
        JOIN food.units f ON f.id = $2 AND f.active
        JOIN food.units t ON t.id = $3 AND t.active
        LEFT JOIN food.v_eligible_ingredient_conversions c
          ON c.ingredient_id = i.id AND c.from_unit_id = f.id AND c.to_unit_id = t.id
        WHERE i.id = $1
        "#,
    )
    .bind(request.ingredient_id)
    .bind(request.from_unit_id)
    .bind(request.to_unit_id)
    .fetch_optional(connection)
    .await
    .map_err(ConversionError::Database)?
    .ok_or(ConversionError::ResourceNotFound)?;
    calculate(quantity, request.to_unit_id, candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic rows exercise the service policy without external food data.
    fn candidate(from: &str, to: &str, factor: Option<&str>) -> Candidate {
        Candidate {
            from_dimension: from.to_owned(),
            to_dimension: to.to_owned(),
            from_factor: "1".to_owned(),
            to_factor: "1".to_owned(),
            rule_factor: factor.map(str::to_owned),
            rule_reference: factor.map(|_| "TEST:fixture".to_owned()),
            estimated: factor.map(|_| true),
        }
    }

    #[test]
    fn standard_mass_and_rounding_are_not_source_estimates() {
        let mut row = candidate("MASS", "MASS", None);
        row.to_factor = "1000".to_owned();
        let result = calculate("0.0005".parse().unwrap(), Uuid::nil(), row).unwrap();
        assert_eq!(result.quantity, "0.000001");
        assert!(!result.estimated);
    }

    #[test]
    fn directed_factor_preserves_source_estimate() {
        let result = calculate(
            "10".parse().unwrap(),
            Uuid::nil(),
            candidate("VOLUME", "MASS", Some("2.5")),
        )
        .unwrap();
        assert_eq!(result.quantity, "25");
        assert!(result.estimated);
        assert_eq!(result.source_reference, "TEST:fixture");
    }

    #[test]
    fn missing_cross_dimension_rule_is_not_guessed_even_for_zero() {
        assert!(matches!(
            calculate(
                "0".parse().unwrap(),
                Uuid::nil(),
                candidate("VOLUME", "MASS", None)
            ),
            Err(ConversionError::RuleUnavailable)
        ));
    }

    #[test]
    fn energy_is_rejected_even_when_both_units_are_energy() {
        assert!(matches!(
            calculate(
                "1".parse().unwrap(),
                Uuid::nil(),
                candidate("ENERGY", "ENERGY", None)
            ),
            Err(ConversionError::IncompatibleUnit)
        ));
    }

    #[test]
    fn invalid_database_factor_fails_closed() {
        let mut row = candidate("MASS", "MASS", None);
        row.from_factor = "0".to_owned();
        assert!(matches!(
            calculate("1".parse().unwrap(), Uuid::nil(), row),
            Err(ConversionError::InvalidStoredData)
        ));
    }
}
