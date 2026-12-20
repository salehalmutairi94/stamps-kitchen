//! Read-only household preflight. A covered line does not imply an affordable basket.
use super::*;

pub(in crate::auth::diners) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/market-coverage",
            axum::routing::post(check),
        )
        .layer(axum::extract::DefaultBodyLimit::max(16384))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestIds {
    store_ids: Vec<String>,
    #[serde(default)]
    ingredient_ids: Vec<String>,
    #[serde(default)]
    product_ids: Vec<String>,
}

fn distinct(values: &[String]) -> Result<Vec<Uuid>, Failure> {
    let ids = values
        .iter()
        .map(|s| parse_id(s))
        .collect::<Result<Vec<_>, _>>()?;
    if ids.iter().any(Uuid::is_nil) || ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(Failure::Invalid);
    }
    Ok(ids)
}

async fn check(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    payload: Result<Json<RequestIds>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let input = body(payload)?;
    if !(1..=12).contains(&input.store_ids.len())
        || !(1..=32).contains(&(input.ingredient_ids.len() + input.product_ids.len()))
    {
        return Err(Failure::Invalid);
    }
    let stores = distinct(&input.store_ids)?;
    let ingredients = distinct(&input.ingredient_ids)?;
    let products = distinct(&input.product_ids)?;
    let mut tx = open(&state.db, &user, h).await?;
    let raw = sqlx::query_scalar::<_, String>(include_str!("market_coverage.sql"))
        .bind(&stores[..])
        .bind(&ingredients[..])
        .bind(&products[..])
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
