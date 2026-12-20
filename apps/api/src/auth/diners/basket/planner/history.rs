//! Every append re-evaluates the request. Never persist a client-supplied quote.
use super::*;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/saved-plans",
            get(list_saved).post(append),
        )
        .route(
            "/api/v1/households/{id}/saved-plans/{plan_id}/{revision}",
            get(read_saved),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    plan_id: String,
    revision: i32,
    request: Value,
    expected: Value,
}
fn output(value: Value) -> Response {
    finish(Json(value).into_response(), Uuid::new_v4().to_string())
}
fn stale() -> Failure {
    Failure::Household(StatusCode::CONFLICT, "PLAN_CHANGED")
}
async fn append(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    payload: Result<Json<Save>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let data = body(payload)?;
    let id = parse_id(&data.plan_id)?;
    if id.is_nil() || !(1..=1_000_000).contains(&data.revision) {
        return Err(Failure::Invalid);
    }
    let input: InputPlan =
        serde_json::from_value(data.request.clone()).map_err(|_| Failure::Invalid)?;
    let diners = input.validate()?;
    let actor = user.account_id();
    let mut tx = state.db.begin().await.map_err(db)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sk_identity::resolve(&mut tx, user.credential())
        .await
        .map_err(service::map_error)?
        .filter(|p| p.account_id == actor)
        .ok_or(Failure::Denied)?;
    let role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM household.memberships WHERE household_id=$1 AND user_id=$2 FOR SHARE",
    )
    .bind(h)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(missing)?;
    if !matches!(role.as_str(), "OWNER" | "EDITOR") {
        return Err(Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"));
    }
    let request = data.request.to_string();
    let latest = sqlx::query_scalar::<_, i32>(
        "SELECT coalesce(max(revision),0) FROM household.plan_revisions
 WHERE household_id=$1 AND author_id=$2 AND plan_id=$3",
    )
    .bind(h)
    .bind(actor)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    let reply = json!({"plan_id":id.to_string(),"revision":data.revision,"historical":true});
    if data.revision <= latest {
        let same=sqlx::query_scalar::<_,bool>("SELECT request=$5::text::jsonb AND snapshot=$6::text::jsonb
 FROM household.plan_revisions WHERE household_id=$1 AND author_id=$2 AND plan_id=$3 AND revision=$4")
 .bind(h).bind(actor).bind(id).bind(data.revision).bind(request).bind(data.expected.to_string())
 .fetch_one(&mut *tx).await.map_err(db)?;
        if !same {
            return Err(stale());
        }
        tx.commit().await.map_err(db)?;
        return Ok(output(reply));
    }
    if data.revision != latest + 1 {
        return Err(stale());
    }
    let fresh = plan(&mut tx, h, actor, &input, diners).await?;
    if fresh["status"] != "WITHIN_BUDGET" || fresh != data.expected {
        return Err(stale());
    }
    sqlx::query("INSERT INTO household.plan_revisions(household_id,author_id,plan_id,revision,request,snapshot)
 VALUES($1,$2,$3,$4,$5::text::jsonb,$6::text::jsonb)")
 .bind(h).bind(actor).bind(id).bind(data.revision).bind(request).bind(fresh.to_string())
 .execute(&mut *tx).await.map_err(|e|match e.as_database_error().and_then(|d|d.code()).as_deref(){
 Some("23505"|"40001")=>stale(),_=>Failure::Unavailable})?;
    tx.commit().await.map_err(db)?;
    Ok(output(reply))
}
async fn list_saved(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let mut tx = open(&state.db, &user, h).await?;
    let rows=sqlx::query_as::<_,(Uuid,i32)>("SELECT plan_id,max(revision) FROM household.plan_revisions
 WHERE household_id=$1 AND author_id=$2 GROUP BY plan_id ORDER BY max(saved_at) DESC,plan_id LIMIT 51")
 .bind(h).bind(user.account_id()).fetch_all(&mut *tx).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    let items: Vec<_> = rows
        .iter()
        .take(50)
        .map(|(id, r)| json!({"plan_id":id.to_string(),"revision":r}))
        .collect();
    Ok(output(json!({"items":items,"has_more":rows.len()>50})))
}
type HistoryPath = Result<Path<(String, String, i32)>, PathRejection>;
async fn read_saved(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: HistoryPath,
) -> Result<Response, Failure> {
    let Path((raw, id, r)) = path.map_err(|_| bad())?;
    let h = parse_id(&raw)?;
    let mut tx = open(&state.db, &user, h).await?;
    let record=sqlx::query_scalar::<_,String>("SELECT jsonb_build_object('plan_id',plan_id,'revision',revision,
 'historical',true,'saved_at',saved_at,'request',request,'snapshot',snapshot)::text FROM household.plan_revisions
 WHERE household_id=$1 AND author_id=$2 AND plan_id=$3 AND revision=$4")
 .bind(h).bind(user.account_id()).bind(parse_id(&id)?).bind(r).fetch_optional(&mut *tx).await.map_err(db)?
 .ok_or(Failure::Household(StatusCode::NOT_FOUND,"PLAN_NOT_FOUND"))?;
    tx.commit().await.map_err(db)?;
    Ok(output(
        serde_json::from_str(&record).map_err(|_| Failure::Unavailable)?,
    ))
}
