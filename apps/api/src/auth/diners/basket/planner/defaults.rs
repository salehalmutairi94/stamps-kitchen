//! Form defaults never override the active equipment policy.
use super::*;
pub(super) fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/v1/households/{id}/planning-defaults",
        get(load).put(replace_defaults),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    days: i32,
    meals: Vec<String>,
    shopping_strategy: String,
    equipment_mode: String,
    budget_fils: Option<i64>,
}
fn tag_for(h: Uuid, r: i64) -> String {
    format!(r#""pd1.{h}.{r}""#)
}
async fn current_defaults(tx: &mut Tx, h: Uuid) -> Result<(i64, Value), Failure> {
    let row = sqlx::query_as::<_, (i64, String)>(
        "SELECT revision,jsonb_strip_nulls(to_jsonb(p)-'household_id'-'revision')::text
 FROM household.planning_defaults p WHERE household_id=$1",
    )
    .bind(h)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    match row {
        Some((r, s)) => Ok((
            r,
            serde_json::from_str(&s).map_err(|_| Failure::Unavailable)?,
        )),
        None => Ok((
            0,
            json!({"days":7,"meals":["BREAKFAST","LUNCH","DINNER"],"shopping_strategy":"CHEAPEST_BASKET","equipment_mode":"AUTOMATIC"}),
        )),
    }
}
async fn reply_defaults(mut tx: Tx, h: Uuid) -> Result<Response, Failure> {
    let (r, data) = current_defaults(&mut tx, h).await?;
    let mut out = Json(data).into_response();
    out.headers_mut().insert(
        header::ETAG,
        tag_for(h, r).parse().map_err(|_| Failure::Unavailable)?,
    );
    tx.commit().await.map_err(db)?;
    Ok(finish(out, Uuid::new_v4().to_string()))
}
async fn load(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
) -> Result<Response, Failure> {
    let h = home(path)?;
    reply_defaults(open(&state.db, &user, h).await?, h).await
}
async fn replace_defaults(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    headers: HeaderMap,
    payload: Result<Json<Settings>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let expected = single(&headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    if expected == "*" || expected.contains(',') {
        return Err(bad());
    }
    let s = body(payload)?;
    if !(1..=30).contains(&s.days)
        || !(1..=4).contains(&s.meals.len())
        || s.meals.iter().collect::<BTreeSet<_>>().len() != s.meals.len()
        || s.meals
            .iter()
            .any(|m| !matches!(m.as_str(), "BREAKFAST" | "LUNCH" | "DINNER" | "SNACK"))
        || !matches!(
            s.shopping_strategy.as_str(),
            "CHEAPEST_BASKET" | "SINGLE_STORE" | "SELECTED_STORES"
        )
        || !matches!(
            s.equipment_mode.as_str(),
            "AUTOMATIC" | "SELECTED_ONLY" | "NO_APPLIANCES"
        )
        || s.budget_fils.is_some_and(|n| !(0..=MAX).contains(&n))
    {
        return Err(Failure::Invalid);
    }
    let mut tx = open(&state.db, &user, h).await?;
    let (revision, _) = current_defaults(&mut tx, h).await?;
    if expected != tag_for(h, revision) {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_FAILED,
            "PRECONDITION_FAILED",
        ));
    }
    sqlx::query("INSERT INTO household.planning_defaults AS p(household_id,revision,days,meals,shopping_strategy,equipment_mode,budget_fils)
 VALUES($1,1,$2,$3,$4,$5,$6) ON CONFLICT(household_id) DO UPDATE SET revision=p.revision+1,
 days=excluded.days,meals=excluded.meals,shopping_strategy=excluded.shopping_strategy,
 equipment_mode=excluded.equipment_mode,budget_fils=excluded.budget_fils")
 .bind(h).bind(s.days).bind(&s.meals[..]).bind(s.shopping_strategy).bind(s.equipment_mode).bind(s.budget_fils)
 .execute(&mut *tx).await.map_err(db)?;
    reply_defaults(tx, h).await
}
