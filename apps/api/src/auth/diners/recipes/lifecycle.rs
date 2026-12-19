//! Access changes never modify the sealed recipe body.
use super::*;
use axum::routing::patch;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/recipes/{recipe_id}/visibility", patch(change))
        .route("/api/v1/recipes/{recipe_id}/publish", post(submit))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Visibility {
    visibility: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submission {
    version_id: String,
}
enum Action<'a> {
    Set(String),
    Submit(Uuid, &'a str),
}

async fn change(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
    headers: HeaderMap,
    payload: Result<Json<Visibility>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let target = body(payload)?.visibility;
    if !matches!(target.as_str(), "PRIVATE" | "FAMILY") {
        return Err(Failure::Invalid);
    }
    transition(&state.db, &user, id(&raw)?, &headers, Action::Set(target)).await
}
async fn submit(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
    headers: HeaderMap,
    payload: Result<Json<Submission>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let key = single(&headers, "idempotency-key")?.ok_or_else(bad)?;
    if !(16..=128).contains(&key.len()) || key.trim().is_empty() {
        return Err(bad());
    }
    transition(
        &state.db,
        &user,
        id(&raw)?,
        &headers,
        Action::Submit(id(&body(payload)?.version_id)?, key),
    )
    .await
}
fn stale() -> Failure {
    Failure::Household(StatusCode::PRECONDITION_FAILED, "PRECONDITION_FAILED")
}
fn locked() -> Failure {
    Failure::Household(StatusCode::CONFLICT, "RECIPE_STATE_CONFLICT")
}

async fn transition(
    pool: &PgPool,
    user: &Registered,
    r: Uuid,
    headers: &HeaderMap,
    action: Action<'_>,
) -> Result<Response, Failure> {
    let actor = user.account_id();
    let expected = single(headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    let h = sqlx::query_scalar::<_, Uuid>(
        "SELECT household_id FROM food.recipe_cards WHERE id=$1 AND creator_id=$2
 AND source='COMMUNITY' AND household_id IS NOT NULL",
    )
    .bind(r)
    .bind(actor)
    .fetch_optional(pool)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    let mut tx = open(pool, user, h).await?;
    // Household lock first, card second. Never grant controls from a public read.
    sqlx::query("SELECT 1 FROM food.recipe_cards WHERE id=$1 AND creator_id=$2 AND household_id=$3 AND source='COMMUNITY' FOR UPDATE")
 .bind(r).bind(actor).bind(h).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    let (v,token,visibility,owner)=sqlx::query_as::<_,(Uuid,Uuid,String,bool)>("SELECT s.version_id,coalesce(c.access_tag,s.version_id),c.visibility,h.owner_user_id=$2
 FROM food.recipe_cards c JOIN food.v_recipe_summaries s ON s.id=c.id JOIN household.households h ON h.id=c.household_id WHERE c.id=$1")
 .bind(r).bind(actor).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    match action {
        Action::Set(target) => {
            if expected != etag(token) {
                return Err(stale());
            }
            if !owner && visibility == "FAMILY" {
                return Err(Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"));
            }
            sqlx::query("UPDATE food.recipe_reviews SET state='WITHDRAWN',closed_at=clock_timestamp(),closed_by=$2,close_reason='Creator changed visibility'
 WHERE recipe_id=$1 AND state IN ('PENDING','APPROVED')").bind(r).bind(actor.to_string()).execute(&mut *tx).await.map_err(db)?;
            sqlx::query("UPDATE food.recipe_cards SET visibility=$2,access_tag=uuidv7(),review_id=NULL,
 shared_from=CASE WHEN $2='FAMILY' AND visibility<>'FAMILY' THEN (SELECT version_number FROM food.recipe_versions WHERE id=$3) ELSE shared_from END WHERE id=$1")
 .bind(r).bind(&target).bind(v).execute(&mut *tx).await.map_err(db)?;
            sqlx::query("INSERT INTO food.recipe_visibility_log(recipe_id,actor_id,version_id,old_visibility,new_visibility) VALUES($1,$2,$3,$4,$5)")
 .bind(r).bind(actor).bind(v).bind(visibility).bind(target).execute(&mut *tx).await.map_err(db)?;
        }
        Action::Submit(version, key) => {
            if !owner {
                return Err(Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"));
            }
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,1))")
                .bind(format!("{actor}/{key}"))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let prior = sqlx::query_as::<_, (Uuid, Uuid, Uuid, String)>(
                "SELECT recipe_id,version_id,prior_tag,state FROM food.recipe_reviews
 WHERE actor_id=$1 AND key_hash=sha256(convert_to($2::text,'UTF8'))",
            )
            .bind(actor)
            .bind(key)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some((card, previous, tag, status)) = prior {
                if card != r || previous != version || expected != etag(tag) {
                    return Err(conflict());
                }
                if status != "PENDING" {
                    return Err(locked());
                }
            } else {
                if expected != etag(token) {
                    return Err(stale());
                }
                if version != v || visibility == "PUBLIC" {
                    return Err(locked());
                }
                let eligible:bool=sqlx::query_scalar("SELECT NOT EXISTS(SELECT FROM food.recipe_reviews WHERE recipe_id=$1 AND state IN ('PENDING','APPROVED'))
 AND EXISTS(SELECT FROM food.recipe_requests WHERE version_id=$2 AND actor_id=$3)
 AND NOT EXISTS(SELECT FROM food.v_recipe_method_checks WHERE version_id=$2 AND NOT(valid_inputs AND valid_steps AND valid_tools))")
 .bind(r).bind(v).bind(actor).fetch_one(&mut *tx).await.map_err(db)?;
                if !eligible {
                    return Err(locked());
                }
                let ticket=sqlx::query_scalar::<_,Uuid>("INSERT INTO food.recipe_reviews(recipe_id,version_id,actor_id,key_hash,prior_tag)
 VALUES($1,$2,$3,sha256(convert_to($4::text,'UTF8')),$5) RETURNING id")
 .bind(r).bind(v).bind(actor).bind(key).bind(token).fetch_one(&mut *tx).await.map_err(db)?;
                sqlx::query(
                    "UPDATE food.recipe_cards SET review_id=$2,access_tag=uuidv7() WHERE id=$1",
                )
                .bind(r)
                .bind(ticket)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
    }
    let (tag,summary)=sqlx::query_as::<_,(Uuid,String)>("SELECT c.access_tag,s.summary::text FROM food.recipe_cards c JOIN food.v_recipe_summaries s ON s.id=c.id WHERE c.id=$1")
 .bind(r).fetch_one(&mut *tx).await.map_err(db)?;
    let response = tagged(decode(&summary)?, tag, false)?;
    tx.commit().await.map_err(db)?;
    Ok(response)
}
