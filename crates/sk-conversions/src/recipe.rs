//! Internal helper for callers that have already authorized recipe access.
use super::{ConversionError, ConversionRequest, ConversionResult, convert};
use sqlx::PgConnection;
use uuid::Uuid;

/// Resolve one sealed input using the caller's transaction and the existing
/// directed conversion service. Use repeatable read for multi-line calculations.
pub async fn base_quantity(
    db: &mut PgConnection,
    version: Uuid,
    method: Uuid,
    line: i32,
) -> Result<ConversionResult, ConversionError> {
    let (ingredient_id, quantity, from_unit_id, to_unit_id) = sqlx::query_as::<
        _,
        (Uuid, String, Uuid, Uuid),
    >(
        "SELECT x.ingredient_id,x.quantity::text,x.unit_id,i.base_unit_id FROM food.recipe_inputs x
 JOIN food.ingredients i ON i.id=x.ingredient_id
 JOIN food.recipe_versions v ON v.id=x.version_id
 WHERE x.version_id=$1 AND x.method_id=$2 AND x.line_no=$3 AND v.sealed_at IS NOT NULL",
    )
    .bind(version)
    .bind(method)
    .bind(line)
    .fetch_optional(&mut *db)
    .await
    .map_err(ConversionError::Database)?
    .ok_or(ConversionError::ResourceNotFound)?;
    convert(
        db,
        &ConversionRequest {
            ingredient_id,
            quantity,
            from_unit_id,
            to_unit_id,
        },
    )
    .await
}
