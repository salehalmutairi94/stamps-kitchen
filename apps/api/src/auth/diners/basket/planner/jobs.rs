//! Durable, author-scoped planning queue. Each claim owns a fresh lease.
use super::*;
use std::time::Duration;
pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/planning-jobs",
            axum::routing::post(submit),
        )
        .route("/api/v1/households/{id}/jobs/{job_id}", get(status))
        .route(
            "/api/v1/households/{id}/jobs/{job_id}/cancel",
            axum::routing::post(cancel),
        )
        .route(
            "/api/v1/households/{id}/planning-jobs/{job_id}/result",
            get(result),
        )
}
fn response(code: StatusCode, doc: Value) -> Response {
    finish(
        (code, Json(doc)).into_response(),
        Uuid::new_v4().to_string(),
    )
}
fn unknown() -> Failure {
    Failure::Household(StatusCode::NOT_FOUND, "JOB_NOT_FOUND")
}
pub(super) fn key(headers: &HeaderMap) -> Result<&str, Failure> {
    let k = single(headers, "idempotency-key")?.ok_or_else(bad)?;
    if !(16..=128).contains(&k.len()) || k.trim() != k {
        return Err(bad());
    }
    Ok(k)
}
pub(super) async fn describe(
    mut tx: Tx,
    h: Uuid,
    actor: Uuid,
    id: Uuid,
    code: StatusCode,
) -> Result<Response, Failure> {
    let text=sqlx::query_scalar::<_,String>("SELECT jsonb_strip_nulls(jsonb_build_object(
 'id',id,'state',state,'stage',stage,'outcome',outcome,'created_at',created_at,'updated_at',updated_at,
 'error_code',error_code,'result_url',CASE WHEN state='SUCCEEDED' THEN
 '/api/v1/households/'||household_id::text||'/planning-jobs/'||id::text||'/result' END))::text
 FROM household.planning_jobs WHERE household_id=$1 AND author_id=$2 AND id=$3")
 .bind(h).bind(actor).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(unknown)?;
    tx.commit().await.map_err(db)?;
    Ok(response(
        code,
        serde_json::from_str(&text).map_err(|_| Failure::Unavailable)?,
    ))
}
async fn submit(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    headers: HeaderMap,
    payload: Result<Json<Value>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let actor = user.account_id();
    let token = key(&headers)?;
    let data = body(payload)?;
    let request: InputPlan = serde_json::from_value(data.clone()).map_err(|_| Failure::Invalid)?;
    request.validate()?;
    let raw = data.to_string();
    // open holds the household row, serializing quotas and replays.
    let mut tx = open(&state.db, &user, h).await?;
    let existing = sqlx::query_as::<_, (Uuid, bool)>(
        "SELECT id,request=$4::text::jsonb FROM household.planning_jobs
 WHERE household_id=$1 AND author_id=$2 AND key_hash=sha256(convert_to($3::text,'UTF8'))",
    )
    .bind(h)
    .bind(actor)
    .bind(token)
    .bind(&raw)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    if let Some((id, same)) = existing {
        if !same {
            return Err(Failure::Household(
                StatusCode::CONFLICT,
                "IDEMPOTENCY_CONFLICT",
            ));
        }
        return describe(tx, h, actor, id, StatusCode::ACCEPTED).await;
    }
    let limited = sqlx::query_scalar::<_, bool>(
        "SELECT count(*) FILTER(WHERE state IN ('QUEUED','RUNNING'))>=2
 OR count(*) FILTER(WHERE created_at>clock_timestamp()-interval '1 minute')>=3
 FROM household.planning_jobs WHERE household_id=$1",
    )
    .bind(h)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    if limited {
        return Err(Failure::Household(
            StatusCode::TOO_MANY_REQUESTS,
            "PLANNING_LIMIT",
        ));
    }
    let id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO household.planning_jobs(household_id,author_id,key_hash,request)
 VALUES($1,$2,sha256(convert_to($3::text,'UTF8')),$4::text::jsonb) RETURNING id",
    )
    .bind(h)
    .bind(actor)
    .bind(token)
    .bind(raw)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    describe(tx, h, actor, id, StatusCode::ACCEPTED).await
}
pub(super) type JobPath = Result<Path<(String, String)>, PathRejection>;
pub(super) fn ids(path: JobPath) -> Result<(Uuid, Uuid), Failure> {
    let Path((h, j)) = path.map_err(|_| bad())?;
    Ok((parse_id(&h)?, parse_id(&j)?))
}
async fn status(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: JobPath,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    describe(
        open(&state.db, &user, h).await?,
        h,
        user.account_id(),
        id,
        StatusCode::OK,
    )
    .await
}
async fn cancel(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: JobPath,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    key(&headers)?;
    let (h, id) = ids(path)?;
    let mut tx = open(&state.db, &user, h).await?;
    sqlx::query("UPDATE household.planning_jobs SET state='CANCELED',stage='CANCELED',updated_at=clock_timestamp(),
 lease_id=NULL,lease_until=NULL WHERE household_id=$1 AND author_id=$2 AND id=$3 AND state IN ('QUEUED','RUNNING')")
 .bind(h).bind(user.account_id()).bind(id).execute(&mut *tx).await.map_err(db)?;
    describe(tx, h, user.account_id(), id, StatusCode::ACCEPTED).await
}
async fn result(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: JobPath,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let mut tx = open(&state.db, &user, h).await?;
    let text = sqlx::query_scalar::<_, Option<String>>(
        "SELECT result::text FROM household.planning_jobs
 WHERE household_id=$1 AND author_id=$2 AND id=$3",
    )
    .bind(h)
    .bind(user.account_id())
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(unknown)?
    .ok_or(Failure::Household(
        StatusCode::CONFLICT,
        "RESULT_UNAVAILABLE",
    ))?;
    tx.commit().await.map_err(db)?;
    Ok(response(
        StatusCode::OK,
        serde_json::from_str(&text).map_err(|_| Failure::Unavailable)?,
    ))
}

pub(crate) fn start_planning_worker(pool: &PgPool) {
    let pool = pool.clone();
    tokio::spawn(async move {
        while !pool.is_closed() {
            let delay = match tick(&pool).await {
                Ok(true) => 20,
                Ok(false) => 1000,
                Err(_) => 5000,
            };
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
    });
}
async fn evaluate(pool: &PgPool, h: Uuid, actor: Uuid, raw: &str) -> Result<Value, Failure> {
    let input: InputPlan = serde_json::from_str(raw).map_err(|_| Failure::Invalid)?;
    let diners = input.validate()?;
    let mut tx = pool.begin().await.map_err(db)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sqlx::query("SELECT 1 FROM household.memberships m JOIN identity.accounts a ON a.id=m.user_id
 WHERE m.household_id=$1 AND m.user_id=$2 AND m.role IN ('OWNER','EDITOR') AND a.disabled_at IS NULL")
 .bind(h).bind(actor).fetch_optional(&mut *tx).await.map_err(db)?.ok_or(Failure::Denied)?;
    let answer = plan(&mut tx, h, actor, &input, diners).await?;
    tx.commit().await.map_err(db)?;
    Ok(answer)
}
type Claim = (Uuid, Uuid, Uuid, String, Uuid, i32);
pub(in crate::auth) async fn tick(pool: &PgPool) -> Result<bool, sqlx::Error> {
    sqlx::query(
        "UPDATE household.planning_jobs SET state='FAILED',stage='EXHAUSTED',outcome='FAILED',
 error_code='LEASE_EXPIRED',lease_id=NULL,lease_until=NULL,updated_at=clock_timestamp()
 WHERE state='RUNNING' AND attempts=3 AND lease_until<=clock_timestamp()",
    )
    .execute(pool)
    .await?;
    let job=sqlx::query_as::<_,Claim>("WITH next_job AS (
 SELECT id FROM household.planning_jobs WHERE attempts<3 AND
 ((state='QUEUED' AND available_at<=clock_timestamp()) OR (state='RUNNING' AND lease_until<=clock_timestamp()))
 ORDER BY available_at,id LIMIT 1 FOR UPDATE SKIP LOCKED)
 UPDATE household.planning_jobs j SET state='RUNNING',stage='EVALUATING',attempts=attempts+1,
 lease_id=uuidv7(),lease_until=clock_timestamp()+interval '90 seconds',updated_at=clock_timestamp()
 FROM next_job n WHERE j.id=n.id RETURNING j.id,j.household_id,j.author_id,j.request::text,j.lease_id,j.attempts")
 .fetch_optional(pool).await?;
    let Some((id, h, actor, raw, lease, attempt)) = job else {
        return Ok(false);
    };
    let run = tokio::time::timeout(Duration::from_secs(60), evaluate(pool, h, actor, &raw)).await;
    let (retry, reason) = match run {
        Ok(Ok(doc)) => {
            let outcome = match doc["status"].as_str() {
                Some("WITHIN_BUDGET") => "FEASIBLE",
                Some("SEARCH_LIMIT") => "CANDIDATE_LIMIT_REACHED",
                _ if doc.get("alternative").is_some() => "ALTERNATIVES_AVAILABLE",
                Some("NO_PRICED_PLAN" | "NO_ELIGIBLE_METHOD" | "OVER_BUDGET") => "DATA_INCOMPLETE",
                _ => "VALIDATION_FAILED",
            };
            sqlx::query("UPDATE household.planning_jobs SET state='SUCCEEDED',stage='COMPLETE',result=$3::text::jsonb,
 outcome=$4,lease_id=NULL,lease_until=NULL,updated_at=clock_timestamp()
 WHERE id=$1 AND lease_id=$2 AND state='RUNNING' AND lease_until>clock_timestamp()")
 .bind(id).bind(lease).bind(doc.to_string()).bind(outcome).execute(pool).await?;
            return Ok(true);
        }
        Err(_) => (true, "TIME_LIMIT"),
        Ok(Err(Failure::Unavailable)) => (true, "TEMPORARY_FAILURE"),
        Ok(Err(Failure::Denied)) => (false, "ACCESS_REVOKED"),
        Ok(Err(_)) => (false, "VALIDATION_FAILED"),
    };
    let again = retry && attempt < 3;
    sqlx::query("UPDATE household.planning_jobs SET state=CASE WHEN $3 THEN 'QUEUED' ELSE 'FAILED' END,
 stage=CASE WHEN $3 THEN 'RETRY_WAIT' ELSE 'STOPPED' END,
 error_code=CASE WHEN $3 THEN NULL ELSE $4::text END,
 outcome=CASE WHEN $3 THEN NULL WHEN $4 IN ('TIME_LIMIT','VALIDATION_FAILED') THEN $4 ELSE 'FAILED' END,
 available_at=clock_timestamp()+attempts*interval '5 seconds',lease_id=NULL,lease_until=NULL,updated_at=clock_timestamp()
 WHERE id=$1 AND lease_id=$2 AND state='RUNNING' AND lease_until>clock_timestamp()")
 .bind(id).bind(lease).bind(again).bind(reason).execute(pool).await?;
    Ok(true)
}
