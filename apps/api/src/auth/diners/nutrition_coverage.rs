//! Reference amounts only. Never substitute a different preparation state.
use super::*;
use std::collections::BTreeSet;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/nutrition-coverage",
            axum::routing::post(inspect),
        )
        .layer(axum::extract::DefaultBodyLimit::max(16384))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    ingredient_ids: Vec<String>,
    nutrient_codes: Vec<String>,
}

async fn inspect(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    payload: Result<Json<Selection>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let h = Uuid::parse_str(&raw).map_err(|_| bad())?;
    let data = body(payload)?;
    let codes = data.nutrient_codes;
    if !(1..=32).contains(&data.ingredient_ids.len())
        || !(1..=40).contains(&codes.len())
        || codes.iter().collect::<BTreeSet<_>>().len() != codes.len()
    {
        return Err(Failure::Invalid);
    }
    let ids = data
        .ingredient_ids
        .iter()
        .map(|id| Uuid::parse_str(id).map_err(|_| Failure::Invalid))
        .collect::<Result<Vec<_>, _>>()?;
    if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(Failure::Invalid);
    }
    let mut tx = open(&state.db, &user, h).await?;
    let raw = sqlx::query_scalar::<_, String>(include_str!("nutrition_coverage.sql"))
        .bind(&ids[..])
        .bind(&codes[..])
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(Failure::Invalid)?;
    let report: Value = serde_json::from_str(&raw).map_err(|_| Failure::Unavailable)?;
    tx.commit().await.map_err(db)?;
    Ok(finish(
        Json(report).into_response(),
        Uuid::new_v4().to_string(),
    ))
}
