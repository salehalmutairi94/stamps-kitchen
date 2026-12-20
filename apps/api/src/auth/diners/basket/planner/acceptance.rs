//! Accept the exact disclosed job alternative, never a client-provided basket.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Consent {
    alternative_id: String,
    accept_disclosed_reductions: bool,
}
pub(super) fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/v1/households/{id}/planning-jobs/{job_id}/accept-alternative",
        axum::routing::post(accept),
    )
}
fn changed() -> Failure {
    Failure::Household(StatusCode::CONFLICT, "REFRESH_ALTERNATIVE")
}
fn race(e: sqlx::Error) -> Failure {
    match e.as_database_error().and_then(|d| d.code()).as_deref() {
        Some("23505" | "40001" | "40P01") => changed(),
        _ => Failure::Unavailable,
    }
}
async fn accept(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: jobs::JobPath,
    headers: HeaderMap,
    payload: Result<Json<Consent>, JsonRejection>,
) -> Result<Response, Failure> {
    let (h, id) = jobs::ids(path)?;
    let key = jobs::key(&headers)?;
    let consent = body(payload)?;
    if !consent.accept_disclosed_reductions {
        return Err(Failure::Invalid);
    }
    let alt = parse_id(&consent.alternative_id)?;
    let actor = user.account_id();
    let mut tx = state.db.begin().await.map_err(db)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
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
    .map_err(race)?
    .ok_or_else(missing)?;
    if !matches!(role.as_str(), "OWNER" | "EDITOR") {
        return Err(Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"));
    }
    let (request, stored) = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT request::text,result::text FROM household.planning_jobs
 WHERE household_id=$1 AND author_id=$2 AND id=$3 FOR UPDATE",
    )
    .bind(h)
    .bind(actor)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(race)?
    .ok_or(Failure::Household(StatusCode::NOT_FOUND, "JOB_NOT_FOUND"))?;
    let replay = sqlx::query_scalar::<_, bool>(
        "SELECT alternative_id=$2 AND key_hash=sha256(convert_to($3::text,'UTF8'))
 FROM household.accepted_alternatives WHERE job_id=$1",
    )
    .bind(id)
    .bind(alt)
    .bind(key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    if let Some(same) = replay {
        if !same {
            return Err(changed());
        }
        return jobs::describe(tx, h, actor, id, StatusCode::ACCEPTED).await;
    }
    let mut previous: Value =
        serde_json::from_str(&stored.ok_or_else(changed)?).map_err(|_| Failure::Unavailable)?;
    let card = previous["alternative"]
        .as_object_mut()
        .ok_or_else(changed)?;
    if card.remove("id") != Some(json!(alt.to_string())) || card.remove("expires_at").is_none() {
        return Err(changed());
    }
    let input: InputPlan = serde_json::from_str(&request).map_err(|_| Failure::Invalid)?;
    let diners = input.validate()?;
    let fresh = plan(&mut tx, h, actor, &input, diners).await?;
    if fresh != previous || fresh["alternative"]["basket"]["status"] != "OK" {
        return Err(changed());
    }
    let record=sqlx::query("INSERT INTO household.accepted_alternatives(job_id,household_id,author_id,alternative_id,key_hash,snapshot)
 SELECT id,household_id,author_id,$2,sha256(convert_to($3::text,'UTF8')),result->'alternative'
 FROM household.planning_jobs WHERE id=$1 AND state='SUCCEEDED' AND outcome='ALTERNATIVES_AVAILABLE'
 AND (result#>>'{alternative,expires_at}')::timestamptz>clock_timestamp()")
 .bind(id).bind(alt).bind(key).execute(&mut *tx).await.map_err(race)?;
    if record.rows_affected() != 1 {
        return Err(changed());
    }
    sqlx::query("UPDATE household.planning_jobs SET outcome='PARTIAL_ACCEPTED',stage='ACCEPTED',updated_at=clock_timestamp(),
 result=result||jsonb_build_object('accepted_alternative_id',$2::uuid,'accepted_plan',(result->'alternative')||jsonb_build_object('requires_acceptance',false))
 WHERE id=$1").bind(id).bind(alt).execute(&mut *tx).await.map_err(race)?;
    jobs::describe(tx, h, actor, id, StatusCode::ACCEPTED).await
}
