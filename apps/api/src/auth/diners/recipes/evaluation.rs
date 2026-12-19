//! The authorization checks and evaluation share one read-only snapshot.
use super::*;
use sk_nutrition_service::{IngredientLine, ServiceError, recipe as engine};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Selection {
    recipe_id: String,
    version_id: String,
    method_id: String,
    diner_ids: Vec<String>,
    allergy_declaration: String,
    nutrient_codes: Vec<String>,
}
fn quantities(lines: &[IngredientLine]) -> Vec<Value> {
    lines.iter().map(|x|json!({"ingredient_id":x.ingredient_id.to_string(),"unit_id":x.unit_id.to_string(),"quantity":x.quantity})).collect()
}
fn findings(list: &[engine::Finding]) -> Vec<Value> {
    list.iter().map(|x|json!({"diner_id":x.diner.to_string(),"line":x.line,"policy":format!("{:?}",x.policy).to_ascii_uppercase()})).collect()
}
fn render(result: engine::Evaluation) -> Value {
    let nutrition = result.nutrition;
    let portions = result
        .portions
        .iter()
        .map(|p| {
            json!({"diner_id":p.diner.to_string(),"factor":p.factor.to_string(),
 "ingredients":quantities(&p.ingredients)})
        })
        .collect::<Vec<_>>();
    let nutrients=nutrition.nutrients.iter().map(|n|json!({"code":n.code,"unit_code":n.unit_code,
 "total":n.total,"per_serving":n.per_serving,"coverage":format!("{:?}",n.coverage).to_ascii_uppercase()})).collect::<Vec<_>>();
    let sources=nutrition.ingredients.iter().map(|i|json!({"ingredient_id":i.ingredient_id.to_string(),
 "edible_grams":i.edible_grams,"estimated":i.conversion_estimated,"conversion_reference":i.conversion_reference,
 "profile":i.profile.as_ref().map(|s|json!({"id":s.profile_id.to_string(),"revision":s.revision,
 "source":s.source_code,"version":s.source_version,"record":s.source_record_reference}))})).collect::<Vec<_>>();
    json!({"status":"EVALUATED","servings":result.servings.to_string(),"ingredients":quantities(&result.ingredients),
 "portions":portions,"findings":findings(&result.findings),"nutrition":{"calculation_version":nutrition.calculation_version,
 "nutrients":nutrients,"sources":sources}})
}
pub(super) async fn run(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
    payload: Result<Json<Selection>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let h = id(&raw)?;
    let data = body(payload)?;
    let request = engine::Request {
        household: h,
        version: id(&data.version_id)?,
        method: id(&data.method_id)?,
        diners: data
            .diner_ids
            .iter()
            .map(|s| id(s))
            .collect::<Result<Vec<_>, _>>()?,
        declaration: match data.allergy_declaration.as_str() {
            "NONE_DECLARED" => engine::Declaration::NoneDeclared,
            "DECLARED" => engine::Declaration::Declared,
            "UNKNOWN" => engine::Declaration::Unknown,
            _ => return Err(Failure::Invalid),
        },
        nutrients: data.nutrient_codes,
    };
    let mut tx = state.db.begin().await.map_err(db)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let actor = user.account_id();
    sk_identity::resolve(&mut tx, user.credential())
        .await
        .map_err(service::map_error)?
        .filter(|p| p.account_id == actor)
        .ok_or(Failure::Denied)?;
    let role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM household.memberships WHERE household_id=$1 AND user_id=$2",
    )
    .bind(h)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    if !matches!(role.as_str(), "OWNER" | "EDITOR") {
        return Err(Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"));
    }
    sqlx::query("SELECT 1 FROM food.recipe_cards c JOIN food.recipe_versions v ON v.recipe_id=c.id
 JOIN food.recipe_methods m ON m.version_id=v.id WHERE c.id=$1 AND v.id=$2 AND m.id=$3 AND v.sealed_at IS NOT NULL
 AND food.recipe_version_visible(c,v,$4) AND (c.visibility='PUBLIC' OR c.household_id=$5)")
 .bind(id(&data.recipe_id)?).bind(request.version).bind(request.method).bind(actor).bind(h)
 .fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    use engine::Error as E;
    let result = match engine::evaluate_for_actor(&mut tx, &request, actor).await {
        Ok(value) => render(value),
        Err(E::Blocked(f)) => json!({"status":"BLOCKED","findings":findings(&f)}),
        Err(E::UnavailableMethod) => json!({"status":"METHOD_UNAVAILABLE"}),
        Err(E::DeclarationReview) => json!({"status":"DECLARATION_REVIEW"}),
        Err(E::InfantReview) => json!({"status":"INFANT_REVIEW"}),
        Err(E::MissingFactor) => json!({"status":"PORTION_REQUIRED"}),
        Err(E::PrecisionLoss) => json!({"status":"PRECISION_LOSS"}),
        Err(
            E::Database(_)
            | E::Nutrition(
                ServiceError::Database(_)
                | ServiceError::Conversion(sk_conversions::ConversionError::Database(_)),
            ),
        ) => return Err(Failure::Unavailable),
        Err(_) => return Err(Failure::Invalid),
    };
    tx.commit().await.map_err(db)?;
    Ok(reply(result))
}
