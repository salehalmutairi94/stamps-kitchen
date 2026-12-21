//! A read-only comparison against a caller-supplied monthly budget.
use super::*;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/monthly-spending",
            axum::routing::post(report),
        )
        .layer(axum::extract::DefaultBodyLimit::max(4096))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Period {
    year: i32,
    month: i32,
    budget_fils: i64,
}

async fn report(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    payload: Result<Json<Period>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let h = Uuid::parse_str(&raw).map_err(|_| bad())?;
    let period = body(payload)?;
    if !(1..=9999).contains(&period.year)
        || !(1..=12).contains(&period.month)
        || !(0..=9_007_199_254_740_991).contains(&period.budget_fils)
    {
        return Err(Failure::Invalid);
    }
    let mut tx = open(&state.db, &user, h).await?;
    let raw = sqlx::query_scalar::<_, String>(include_str!("monthly_spending.sql"))
        .bind(h)
        .bind(user.account_id())
        .bind(period.year)
        .bind(period.month)
        .bind(period.budget_fils)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
    let result: Value = serde_json::from_str(&raw).map_err(|_| Failure::Unavailable)?;
    tx.commit().await.map_err(db)?;
    Ok(finish(
        Json(result).into_response(),
        Uuid::new_v4().to_string(),
    ))
}
