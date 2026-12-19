//! Internal, read-only nutrition service. Input quantities describe edible food,
//! not purchased weight; no yield, density, or cooking-retention inference.
pub mod recipe;

use sk_conversions::{ConversionError, ConversionRequest, convert};
use sk_measurements::{Decimal, MeasurementError};
use sk_nutrition::{Contribution, Coverage, NutrientResult, NutritionError, calculate_nutrient};
use sqlx::{FromRow, PgConnection, PgPool};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

// Bound request work independently of the HTTP transport.
const MAX_LINES: usize = 256;
const MAX_NUTRIENTS: usize = 34;

#[derive(Debug, Clone)]
pub struct IngredientLine {
    pub ingredient_id: Uuid,
    pub quantity: String,
    pub unit_id: Uuid,
}

#[derive(Debug)]
pub struct NutritionRequest {
    pub ingredients: Vec<IngredientLine>,
    pub servings: String,
    pub nutrient_codes: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProfileSource {
    pub profile_id: Uuid,
    pub source_code: String,
    pub source_version: String,
    pub source_record_reference: String,
    pub revision: i32,
}

#[derive(Debug)]
pub struct IngredientProvenance {
    pub ingredient_id: Uuid,
    pub edible_grams: String,
    pub conversion_reference: String,
    pub conversion_estimated: bool,
    pub profile: Option<ProfileSource>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct NutrientTotal {
    pub code: String,
    pub unit_code: String,
    pub total: Option<String>,
    pub per_serving: Option<String>,
    pub coverage: Coverage,
}

#[derive(Debug)]
pub struct NutritionResponse {
    pub calculation_version: &'static str,
    pub ingredients: Vec<IngredientProvenance>,
    pub nutrients: Vec<NutrientTotal>,
}

#[derive(Debug)]
pub enum ServiceError {
    InvalidRequest,
    InvalidQuantity(MeasurementError),
    InvalidServings,
    UnknownNutrient(String),
    UnsupportedIngredientBasis,
    UnsupportedProfileBasis,
    InvalidStoredData,
    Conversion(ConversionError),
    Arithmetic(NutritionError),
    Database(sqlx::Error),
}

#[derive(Debug, FromRow)]
struct Definition {
    id: Uuid,
    code: String,
    unit_code: String,
}

#[derive(Debug, FromRow)]
struct Profile {
    id: Uuid,
    source_code: String,
    source_version: String,
    source_record_reference: String,
    revision: i32,
    basis_quantity: String,
    basis_dimension: String,
    basis_unit: String,
    basis_factor: String,
}

#[derive(Debug, FromRow)]
struct ValueRow {
    nutrient_id: Uuid,
    amount: Option<String>,
    coverage: String,
}

// Use the original Decimal parser and checked scaled-integer accessor.
fn stored_decimal(text: &str) -> Result<Decimal, ServiceError> {
    text.parse().map_err(|_| ServiceError::InvalidStoredData)
}

fn validate_request(request: &NutritionRequest) -> Result<i128, ServiceError> {
    if request.ingredients.is_empty()
        || request.ingredients.len() > MAX_LINES
        || request.nutrient_codes.is_empty()
        || request.nutrient_codes.len() > MAX_NUTRIENTS
    {
        return Err(ServiceError::InvalidRequest);
    }
    let mut unique = HashSet::new();
    for code in &request.nutrient_codes {
        if code.is_empty() || code.len() > 64 || !unique.insert(code.as_str()) {
            return Err(ServiceError::InvalidRequest);
        }
    }
    let servings: Decimal = request
        .servings
        .parse()
        .map_err(|_| ServiceError::InvalidServings)?;
    if servings.as_micros() == 0 {
        return Err(ServiceError::InvalidServings);
    }
    for line in &request.ingredients {
        let quantity: Decimal = line
            .quantity
            .parse()
            .map_err(ServiceError::InvalidQuantity)?;
        if quantity.as_micros() == 0 {
            return Err(ServiceError::InvalidRequest);
        }
    }
    Ok(servings.as_micros())
}

// A missing row, an explicit unknown and a recorded zero are distinct.
// A source partial amount contributes to the known subtotal but cannot imply completeness.
fn decode_value(row: Option<&ValueRow>) -> Result<(Option<i128>, bool), ServiceError> {
    match row {
        None => Ok((None, false)),
        Some(row) => match (row.coverage.as_str(), row.amount.as_deref()) {
            ("UNKNOWN", None) => Ok((None, false)),
            ("COMPLETE" | "PARTIAL", Some(amount)) => Ok((
                Some(stored_decimal(amount)?.as_micros()),
                row.coverage == "PARTIAL",
            )),
            _ => Err(ServiceError::InvalidStoredData),
        },
    }
}

fn combine_coverage(result: NutrientResult, source_partial: bool) -> NutrientResult {
    if source_partial && result.coverage == Coverage::Complete {
        NutrientResult {
            coverage: Coverage::Partial,
            ..result
        }
    } else {
        result
    }
}

fn format_amount(amount: Option<i128>) -> Result<Option<String>, ServiceError> {
    amount
        .map(|value| {
            Decimal::from_micros(value)
                .map(|d| d.to_string())
                .map_err(|_| ServiceError::InvalidStoredData)
        })
        .transpose()
}

// A single repeatable-read snapshot prevents mixing profile revisions across lines.
// No writes are performed; callers cannot supply an arbitrary transaction isolation level.
pub async fn calculate(
    pool: &PgPool,
    request: &NutritionRequest,
) -> Result<NutritionResponse, ServiceError> {
    let servings = validate_request(request)?;
    let mut transaction = pool.begin().await.map_err(ServiceError::Database)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *transaction)
        .await
        .map_err(ServiceError::Database)?;
    let response = calculate_snapshot(&mut transaction, request, servings).await?;
    transaction.commit().await.map_err(ServiceError::Database)?;
    Ok(response)
}

async fn calculate_snapshot(
    connection: &mut PgConnection,
    request: &NutritionRequest,
    servings: i128,
) -> Result<NutritionResponse, ServiceError> {
    // Require the standard active gram unit with an exact factor of one.
    let gram_id: Uuid = sqlx::query_scalar("SELECT id FROM food.units WHERE code='G' AND active AND dimension='MASS' AND factor_to_base=1")
        .fetch_optional(&mut *connection).await.map_err(ServiceError::Database)?
        .ok_or(ServiceError::InvalidStoredData)?;
    // Canonical nutrient definitions and units must both remain active.
    let definitions = sqlx::query_as::<_, Definition>(
        r#"
        SELECT n.id, n.code, u.code AS unit_code
        FROM nutrition.nutrients n JOIN food.units u ON u.id=n.canonical_unit_id AND u.active
        WHERE n.active AND n.code = ANY($1)
        "#,
    )
    .bind(&request.nutrient_codes)
    .fetch_all(&mut *connection)
    .await
    .map_err(ServiceError::Database)?;
    let by_code: HashMap<_, _> = definitions
        .into_iter()
        .map(|d| (d.code.clone(), d))
        .collect();
    let mut ordered = Vec::with_capacity(request.nutrient_codes.len());
    for code in &request.nutrient_codes {
        ordered.push(
            by_code
                .get(code)
                .ok_or_else(|| ServiceError::UnknownNutrient(code.clone()))?,
        );
    }
    let ids: Vec<Uuid> = ordered.iter().map(|d| d.id).collect();
    let mut contributions: Vec<Vec<Contribution>> = (0..ordered.len())
        .map(|_| Vec::with_capacity(request.ingredients.len()))
        .collect();
    let mut partial = vec![false; ordered.len()];
    let mut provenance = Vec::with_capacity(request.ingredients.len());
    for line in &request.ingredients {
        // The request contract is explicitly edible food; reject purchased-weight bases.
        let basis: Option<String> = sqlx::query_scalar(
            r#"
            SELECT i.measurement_basis FROM food.ingredients i
            JOIN food.v_active_ingredients a ON a.id=i.id WHERE i.id=$1
            "#,
        )
        .bind(line.ingredient_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(ServiceError::Database)?;
        match basis.as_deref() {
            Some("EDIBLE_WEIGHT" | "VOLUME") => {}
            Some(_) => return Err(ServiceError::UnsupportedIngredientBasis),
            None => return Err(ServiceError::Conversion(ConversionError::ResourceNotFound)),
        }
        // Reuse the existing exact-pair conversion policy, including failure on absent rules.
        let converted = convert(
            connection,
            &ConversionRequest {
                ingredient_id: line.ingredient_id,
                quantity: line.quantity.clone(),
                from_unit_id: line.unit_id,
                to_unit_id: gram_id,
            },
        )
        .await
        .map_err(ServiceError::Conversion)?;
        let mass = stored_decimal(&converted.quantity)?.as_micros();
        if mass == 0 {
            return Err(ServiceError::InvalidRequest);
        }
        // A missing or ineligible profile is unknown, never zero and never a fallback source.
        let profile = sqlx::query_as::<_, Profile>(
            r#"
            SELECT p.id, s.code AS source_code, s.source_version, p.source_record_reference,
                   p.revision, p.basis_quantity::text AS basis_quantity, p.basis_dimension,
                   u.code AS basis_unit, u.factor_to_base::text AS basis_factor
            FROM nutrition.v_eligible_profiles p
            JOIN nutrition.data_sources s ON s.id=p.source_id
            JOIN food.units u ON u.id=p.basis_unit_id AND u.active
            WHERE p.ingredient_id=$1
            "#,
        )
        .bind(line.ingredient_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(ServiceError::Database)?;
        let (source, values) = if let Some(p) = profile {
            // v1 is restricted to reviewed profiles on exactly 100 edible grams.
            if p.basis_dimension != "MASS"
                || p.basis_unit != "G"
                || stored_decimal(&p.basis_quantity)?.as_micros() != 100 * sk_nutrition::SCALE
                || stored_decimal(&p.basis_factor)?.as_micros() != sk_nutrition::SCALE
            {
                return Err(ServiceError::UnsupportedProfileBasis);
            }
            let rows = sqlx::query_as::<_, ValueRow>(
                r#"
                SELECT v.nutrient_id, v.amount::text AS amount, v.coverage
                FROM nutrition.nutrient_values v
                JOIN nutrition.nutrients n ON n.id=v.nutrient_id AND n.active
                JOIN food.units u ON u.id=v.unit_id AND u.id=n.canonical_unit_id AND u.active
                WHERE v.profile_id=$1 AND v.nutrient_id=ANY($2)
                "#,
            )
            .bind(p.id)
            .bind(&ids)
            .fetch_all(&mut *connection)
            .await
            .map_err(ServiceError::Database)?;
            let values: HashMap<Uuid, ValueRow> =
                rows.into_iter().map(|r| (r.nutrient_id, r)).collect();
            (
                Some(ProfileSource {
                    profile_id: p.id,
                    source_code: p.source_code,
                    source_version: p.source_version,
                    source_record_reference: p.source_record_reference,
                    revision: p.revision,
                }),
                values,
            )
        } else {
            (None, HashMap::new())
        };
        // Preserve every input line for every nutrient, even when the profile is missing.
        for (index, definition) in ordered.iter().enumerate() {
            let (amount, is_partial) = decode_value(values.get(&definition.id))?;
            partial[index] |= is_partial;
            contributions[index].push(Contribution {
                edible_grams_micros: mass,
                per_100g_micros: amount,
            });
        }
        provenance.push(IngredientProvenance {
            ingredient_id: line.ingredient_id,
            edible_grams: converted.quantity,
            conversion_reference: converted.source_reference,
            conversion_estimated: converted.estimated,
            profile: source,
        });
    }
    let mut nutrients = Vec::with_capacity(ordered.len());
    for (index, definition) in ordered.iter().enumerate() {
        let result = calculate_nutrient(&contributions[index], servings)
            .map_err(ServiceError::Arithmetic)?;
        let result = combine_coverage(result, partial[index]);
        nutrients.push(NutrientTotal {
            code: definition.code.clone(),
            unit_code: definition.unit_code.clone(),
            total: format_amount(result.total_micros)?,
            per_serving: format_amount(result.per_serving_micros)?,
            coverage: result.coverage,
        });
    }
    Ok(NutritionResponse {
        calculation_version: sk_nutrition::CALCULATION_VERSION,
        ingredients: provenance,
        nutrients,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(coverage: &str, amount: Option<&str>) -> ValueRow {
        ValueRow {
            nutrient_id: Uuid::nil(),
            amount: amount.map(str::to_owned),
            coverage: coverage.to_owned(),
        }
    }

    #[test]
    fn decimal_bridge_is_exact_and_bounded() {
        let value: Decimal = "999999999999.999999".parse().unwrap();
        assert_eq!(Decimal::from_micros(value.as_micros()).unwrap(), value);
        assert!(Decimal::from_micros(-1).is_err());
        assert!(Decimal::from_micros(value.as_micros() + 1).is_err());
        assert_eq!("0.000001".parse::<Decimal>().unwrap().as_micros(), 1);
    }

    #[test]
    fn missing_unknown_and_zero_are_distinct() {
        assert_eq!(decode_value(None).unwrap(), (None, false));
        assert_eq!(
            decode_value(Some(&row("UNKNOWN", None))).unwrap(),
            (None, false)
        );
        assert_eq!(
            decode_value(Some(&row("COMPLETE", Some("0")))).unwrap(),
            (Some(0), false)
        );
    }

    #[test]
    fn partial_source_cannot_become_complete() {
        let (amount, partial) = decode_value(Some(&row("PARTIAL", Some("2")))).unwrap();
        let result = calculate_nutrient(
            &[Contribution {
                edible_grams_micros: 100_000_000,
                per_100g_micros: amount,
            }],
            1_000_000,
        )
        .unwrap();
        let result = combine_coverage(result, partial);
        assert_eq!(result.coverage, Coverage::Partial);
        assert_eq!(result.total_micros, Some(2_000_000));
    }

    #[test]
    fn invalid_source_rows_fail_closed() {
        for invalid in [
            row("UNKNOWN", Some("0")),
            row("COMPLETE", None),
            row("PARTIAL", Some("-1")),
            row("OTHER", None),
        ] {
            assert!(matches!(
                decode_value(Some(&invalid)),
                Err(ServiceError::InvalidStoredData)
            ));
        }
    }

    #[test]
    fn request_bounds_and_duplicates_are_rejected() {
        let mut request = NutritionRequest {
            ingredients: vec![IngredientLine {
                ingredient_id: Uuid::nil(),
                quantity: "1".into(),
                unit_id: Uuid::nil(),
            }],
            servings: "1.5".into(),
            nutrient_codes: vec!["PROTEIN".into()],
        };
        assert_eq!(validate_request(&request).unwrap(), 1_500_000);
        request.nutrient_codes.push("PROTEIN".into());
        assert!(matches!(
            validate_request(&request),
            Err(ServiceError::InvalidRequest)
        ));
        request.nutrient_codes.pop();
        request.servings = "0".into();
        assert!(matches!(
            validate_request(&request),
            Err(ServiceError::InvalidServings)
        ));
        request.servings = "1".into();
        request.ingredients[0].quantity = "0".into();
        assert!(matches!(
            validate_request(&request),
            Err(ServiceError::InvalidRequest)
        ));
    }
}
