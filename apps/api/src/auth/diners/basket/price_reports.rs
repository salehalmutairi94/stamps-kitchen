//! Reports are private to the author in the authorized household.
use super::*;

pub(in crate::auth::diners) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/price-reports",
            get(history).post(submit),
        )
        .layer(axum::extract::DefaultBodyLimit::max(4096))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    snapshot_id: String,
    reported_fils: i64,
}

async fn submit(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    payload: Result<Json<Report>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let report = body(payload)?;
    let snap = parse_id(&report.snapshot_id)?;
    if snap.is_nil() || !(0..=MAX).contains(&report.reported_fils) {
        return Err(Failure::Invalid);
    }
    let mut tx = open(&state.db, &user, h).await?;
    let id = sqlx::query_scalar::<_, Uuid>("SELECT grocery.report_price($1,$2,$3,$4)")
        .bind(h)
        .bind(user.account_id())
        .bind(snap)
        .bind(report.reported_fils)
        .fetch_one(&mut *tx)
        .await
        .map_err(
            |e| match e.as_database_error().and_then(|d| d.code()).as_deref() {
                Some("23505") => Failure::Household(StatusCode::CONFLICT, "REPORT_CONFLICT"),
                Some("23514") => Failure::Invalid,
                _ => Failure::Unavailable,
            },
        )?;
    tx.commit().await.map_err(db)?;
    Ok(finish(
        Json(json!({"report_id":id.to_string()})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

async fn history(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let mut tx = open(&state.db, &user, h).await?;
    let raw = sqlx::query_scalar::<_, String>(
        "SELECT coalesce(jsonb_agg(doc ORDER BY id DESC),'[]'::jsonb)::text
 FROM (SELECT r.id,jsonb_build_object('report_id',r.id,'snapshot_id',r.snapshot_id,
 'reported_fils',r.reported_fils::bigint,'submitted_at',r.submitted_at,
 'status',coalesce(d.outcome,'PENDING')) AS doc
 FROM grocery.price_reports r LEFT JOIN grocery.price_decisions d ON d.report_id=r.id
 WHERE r.household_id=$1 AND r.author_id=$2 ORDER BY r.id DESC LIMIT 50) recent",
    )
    .bind(h)
    .bind(user.account_id())
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    let items: Value = serde_json::from_str(&raw).map_err(|_| Failure::Unavailable)?;
    tx.commit().await.map_err(db)?;
    Ok(finish(
        Json(json!({"items":items})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}
