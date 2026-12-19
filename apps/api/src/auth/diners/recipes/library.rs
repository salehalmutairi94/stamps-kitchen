use super::*;
use axum::{
    http::Method,
    routing::{delete, put},
};
use sk_auth::recipe_link::{LinkKey, digest};
use std::sync::Arc;
mod collections;
mod links;
pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/recipes/{recipe_id}/adaptations", post(copy))
        .route("/api/v1/recipes/{recipe_id}/shares", post(links::issue))
        .route(
            "/api/v1/recipes/{recipe_id}/shares/{share_id}",
            delete(links::revoke),
        )
        .route("/api/v1/recipe-shares/resolve", post(links::resolve))
        .route("/api/v1/me/saved-recipes", get(collections::saved))
        .route(
            "/api/v1/me/saved-recipes/{recipe_id}",
            put(collections::save).delete(collections::save),
        )
        .route(
            "/api/v1/collections",
            get(collections::list).post(collections::create),
        )
        .route(
            "/api/v1/collections/{collection_id}",
            get(collections::read).delete(collections::remove),
        )
        .route(
            "/api/v1/collections/{collection_id}/recipes",
            get(collections::items),
        )
        .route(
            "/api/v1/collections/{collection_id}/recipes/{recipe_id}",
            put(collections::edit).delete(collections::edit),
        )
        .layer(Extension(Arc::new(LinkKey::load().ok())))
}
fn empty() -> Response {
    finish(
        StatusCode::NO_CONTENT.into_response(),
        Uuid::new_v4().to_string(),
    )
}
fn created(v: Value) -> Response {
    let mut res = reply(v);
    *res.status_mut() = StatusCode::CREATED;
    res
}
fn key(headers: &HeaderMap) -> Result<&str, Failure> {
    single(headers, "idempotency-key")?
        .filter(|k| (16..=128).contains(&k.len()) && !k.trim().is_empty())
        .ok_or_else(bad)
}
async fn serialize_key(tx: &mut Tx, actor: Uuid, k: &str) -> Result<(), Failure> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(format!("{actor}/{k}"))
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    Ok(())
}
fn invalid(e: sqlx::Error) -> Failure {
    if e.as_database_error()
        .and_then(|x| x.code())
        .is_some_and(|c| c.starts_with("22") || c.starts_with("23"))
    {
        Failure::Invalid
    } else {
        Failure::Unavailable
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Adapt {
    source_version_id: String,
    title: String,
    household_id: String,
}
async fn copy(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
    headers: HeaderMap,
    payload: Result<Json<Adapt>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let input = body(payload)?;
    let title = input.title.trim();
    if title.is_empty() || title.len() > 512 || input.title.chars().any(char::is_control) {
        return Err(Failure::Invalid);
    }
    let h = id(&input.household_id)?;
    let r = id(&raw)?;
    let v = id(&input.source_version_id)?;
    let actor = user.account_id();
    let k = key(&headers)?;
    let mut tx = open(&state.db, &user, h).await?;
    serialize_key(&mut tx, actor, k).await?;
    let body = json!([
        "adapt",
        raw,
        input.source_version_id,
        title,
        input.household_id
    ])
    .to_string();
    let prior = sqlx::query_as::<_, (Uuid, bool)>(
        "SELECT version_id,input_hash=sha256(convert_to($3::text,'UTF8')) FROM food.recipe_requests
 WHERE actor_id=$1 AND key_hash=sha256(convert_to($2::text,'UTF8'))",
    )
    .bind(actor)
    .bind(k)
    .bind(&body)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let version = match prior {
        Some((_, false)) => return Err(conflict()),
        Some((version, true)) => version,
        None => {
            sqlx::query(
                "SELECT 1 FROM food.recipe_cards c JOIN food.recipe_versions v ON v.recipe_id=c.id
 WHERE c.id=$1 AND v.id=$2 AND food.recipe_version_visible(c,v,$3)
 AND (c.visibility='PUBLIC' OR (c.creator_id=$3 AND c.household_id=$4)) FOR SHARE OF c",
            )
            .bind(r)
            .bind(v)
            .bind(actor)
            .bind(h)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(absent)?;
            let version = sqlx::query_scalar::<_, Uuid>("SELECT food.copy_recipe($1,$2,$3,$4)")
                .bind(actor)
                .bind(h)
                .bind(v)
                .bind(title)
                .fetch_one(&mut *tx)
                .await
                .map_err(invalid)?;
            sqlx::query("INSERT INTO food.recipe_requests(actor_id,key_hash,input_hash,version_id) VALUES($1,sha256(convert_to($2::text,'UTF8')),sha256(convert_to($3::text,'UTF8')),$4)")
 .bind(actor).bind(k).bind(&body).bind(version).execute(&mut *tx).await.map_err(db)?;
            version
        }
    };
    let summary=sqlx::query_scalar::<_,String>("SELECT jsonb_build_object('id',c.id,'title',v.title,'visibility',c.visibility,'source',c.source,'version_id',v.id,'lifecycle_status','SEALED')::text
 FROM food.recipe_versions v JOIN food.recipe_cards c ON c.id=v.recipe_id WHERE v.id=$1 AND c.creator_id=$2 AND c.household_id=$3 AND c.source='ADAPTED' AND food.recipe_version_visible(c,v,$2)")
 .bind(version).bind(actor).bind(h).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    tx.commit().await.map_err(db)?;
    tagged(decode(&summary)?, version, true)
}
