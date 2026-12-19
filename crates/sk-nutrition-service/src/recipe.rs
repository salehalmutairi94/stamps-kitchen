//! Evaluate one sealed method. The caller must authorize both household and recipe access.
use super::{
    IngredientLine, NutritionRequest, NutritionResponse, ServiceError, calculate_snapshot,
    validate_request,
};
use sk_measurements::Decimal;
use sqlx::{PgConnection, PgPool};
use std::collections::HashSet;
use uuid::Uuid;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declaration {
    Unknown,
    NoneDeclared,
    Declared,
}

#[derive(Debug)]
pub struct Request {
    pub household: Uuid,
    pub version: Uuid,
    pub method: Uuid,
    pub diners: Vec<Uuid>,
    pub declaration: Declaration,
    pub nutrients: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Policy {
    Like,
    Avoid,
    Exclude,
    Unresolved,
    Neutral,
}

#[derive(Debug)]
pub struct Finding {
    pub diner: Uuid,
    pub line: i32,
    pub policy: Policy,
}

#[derive(Debug)]
pub struct Portion {
    pub diner: Uuid,
    pub factor: Decimal,
    pub ingredients: Vec<IngredientLine>,
}

#[derive(Debug)]
pub struct Evaluation {
    pub servings: Decimal,
    pub portions: Vec<Portion>,
    pub ingredients: Vec<IngredientLine>,
    pub findings: Vec<Finding>,
    pub nutrition: NutritionResponse,
}

#[derive(Debug)]
pub enum Error {
    InvalidParty,
    MissingFactor,
    InfantReview,
    DeclarationReview,
    UnavailableMethod,
    QuantityRange,
    PrecisionLoss,
    Blocked(Vec<Finding>),
    Nutrition(ServiceError),
    Database(sqlx::Error),
}
impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}

fn positive(s: &str) -> Result<Decimal, Error> {
    s.parse::<Decimal>()
        .ok()
        .filter(|n| n.as_micros() > 0)
        .ok_or(Error::QuantityRange)
}

// Divide once. A fractional millionth cannot be represented in the current unit.
pub fn scale(quantity: Decimal, base: Decimal, target: Decimal) -> Result<Decimal, Error> {
    let divisor = base.as_micros();
    let numerator = quantity
        .as_micros()
        .checked_mul(target.as_micros())
        .ok_or(Error::QuantityRange)?;
    if divisor <= 0 || numerator <= 0 {
        return Err(Error::QuantityRange);
    }
    if numerator % divisor != 0 {
        return Err(Error::PrecisionLoss);
    }
    Decimal::from_micros(numerator / divisor).map_err(|_| Error::QuantityRange)
}

fn party(ids: &[Uuid]) -> Result<(), Error> {
    if !(1..=20).contains(&ids.len()) || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return Err(Error::InvalidParty);
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Input {
    ingredient_id: Uuid,
    unit_id: Uuid,
    quantity: String,
}
fn lines(inputs: &[Input], base: Decimal, target: Decimal) -> Result<Vec<IngredientLine>, Error> {
    inputs
        .iter()
        .map(|x| {
            Ok(IngredientLine {
                ingredient_id: x.ingredient_id,
                unit_id: x.unit_id,
                quantity: scale(positive(&x.quantity)?, base, target)?.to_string(),
            })
        })
        .collect()
}

/// Internal read operation. A successful evaluation never certifies allergen safety.
pub async fn evaluate(pool: &PgPool, r: &Request) -> Result<Evaluation, Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await?;
    let result = snapshot(&mut tx, r).await?;
    tx.commit().await?;
    Ok(result)
}

/// Run in the caller's authorized, repeatable-read transaction.
pub async fn evaluate_authorized(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    request: &Request,
) -> Result<Evaluation, Error> {
    let level: String = sqlx::query_scalar("SHOW transaction_isolation")
        .fetch_one(&mut **tx)
        .await?;
    if !matches!(level.as_str(), "repeatable read" | "serializable") {
        return Err(Error::UnavailableMethod);
    }
    snapshot(tx, request).await
}

pub async fn evaluate_for_actor(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    r: &Request,
    actor: Uuid,
) -> Result<Evaluation, Error> {
    let level: String = sqlx::query_scalar("SHOW transaction_isolation")
        .fetch_one(&mut **tx)
        .await?;
    if !matches!(level.as_str(), "repeatable read" | "serializable") {
        return Err(Error::UnavailableMethod);
    }
    snapshot_for(tx, r, Some(actor)).await
}
async fn snapshot(db: &mut PgConnection, r: &Request) -> Result<Evaluation, Error> {
    snapshot_for(db, r, None).await
}
async fn snapshot_for(
    db: &mut PgConnection,
    r: &Request,
    actor: Option<Uuid>,
) -> Result<Evaluation, Error> {
    party(&r.diners)?;
    let base: String = sqlx::query_scalar(
        "SELECT m.base_servings::text FROM food.recipe_methods m
 JOIN food.recipe_versions v ON v.id=m.version_id JOIN food.recipe_cards c ON c.id=v.recipe_id
 WHERE m.version_id=$1 AND m.id=$2 AND v.sealed_at IS NOT NULL
 AND ((c.visibility='PUBLIC' OR c.household_id=$3) AND
 CASE WHEN $4::uuid IS NULL THEN (c.visibility='FAMILY' OR (c.visibility='PUBLIC' AND c.source='SK_EDITORIAL'))
 ELSE food.recipe_version_visible(c,v,$4) END)
 AND food.method_equipment_compatible($3,m.id)",
    )
    .bind(r.version).bind(r.method).bind(r.household).bind(actor)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(Error::UnavailableMethod)?;
    let base = positive(&base)?;
    let diners = sqlx::query_as::<_, (Uuid, String, Option<String>)>(
        "SELECT d.id,d.age_group,d.portion_factor::text
 FROM unnest($1::uuid[]) WITH ORDINALITY p(id,ord) JOIN household.diners d ON d.id=p.id
 WHERE d.household_id=$2 ORDER BY p.ord",
    )
    .bind(&r.diners)
    .bind(r.household)
    .fetch_all(&mut *db)
    .await?;
    if diners.len() != r.diners.len() {
        return Err(Error::InvalidParty);
    }
    let allergens: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT FROM household.diet_entries WHERE household_id=$1
 AND kind='ALLERGEN' AND (diner_id IS NULL OR diner_id=ANY($2::uuid[])))",
    )
    .bind(r.household)
    .bind(&r.diners)
    .fetch_one(&mut *db)
    .await?;
    if !matches!(
        (r.declaration, allergens),
        (Declaration::Declared, true) | (Declaration::NoneDeclared, false)
    ) {
        return Err(Error::DeclarationReview);
    }
    let inputs = sqlx::query_as::<_, Input>(
        "SELECT line_no,ingredient_id,unit_id,quantity::text AS quantity
 FROM food.recipe_inputs WHERE version_id=$1 AND method_id=$2 ORDER BY line_no LIMIT 257",
    )
    .bind(r.version)
    .bind(r.method)
    .fetch_all(&mut *db)
    .await?;
    if inputs.is_empty() || inputs.len() > super::MAX_LINES {
        return Err(Error::UnavailableMethod);
    }
    // Ask the existing policy function about each selected diner, including household rules.
    let rows = sqlx::query_as::<_, (Uuid, i32, String)>(
        "SELECT p.id,x.line_no,household.ingredient_policy($1,p.id,x.ingredient_id)
 FROM unnest($2::uuid[]) WITH ORDINALITY p(id,ord) CROSS JOIN food.recipe_inputs x
 WHERE x.version_id=$3 AND x.method_id=$4 ORDER BY p.ord,x.line_no",
    )
    .bind(r.household)
    .bind(&r.diners)
    .bind(r.version)
    .bind(r.method)
    .fetch_all(&mut *db)
    .await?;
    let findings: Vec<_> = rows
        .into_iter()
        .map(|(diner, line, value)| Finding {
            diner,
            line,
            policy: match value.as_str() {
                "LIKE" => Policy::Like,
                "AVOID" => Policy::Avoid,
                "NEUTRAL" => Policy::Neutral,
                "EXCLUDE" => Policy::Exclude,
                _ => Policy::Unresolved,
            },
        })
        .collect();
    if findings.len() != inputs.len() * diners.len()
        || findings
            .iter()
            .any(|f| matches!(f.policy, Policy::Exclude | Policy::Unresolved))
    {
        return Err(Error::Blocked(findings));
    }
    let mut portions = Vec::new();
    let mut servings = Decimal::from_micros(0).map_err(|_| Error::QuantityRange)?;
    for (diner, age, factor) in diners {
        if age == "INFANT" {
            return Err(Error::InfantReview);
        }
        let factor = positive(factor.as_deref().ok_or(Error::MissingFactor)?)?;
        servings = servings
            .checked_add(factor)
            .map_err(|_| Error::QuantityRange)?;
        portions.push(Portion {
            diner,
            factor,
            ingredients: lines(&inputs, base, factor)?,
        });
    }
    let request = NutritionRequest {
        ingredients: lines(&inputs, base, servings)?,
        servings: servings.to_string(),
        nutrient_codes: r.nutrients.clone(),
    };
    let count = validate_request(&request).map_err(Error::Nutrition)?;
    let nutrition = calculate_snapshot(db, &request, count)
        .await
        .map_err(Error::Nutrition)?;
    Ok(Evaluation {
        servings,
        portions,
        ingredients: request.ingredients,
        findings,
        nutrition,
    })
}
