//! Registered recipe routes mounted inside the household session guard.
use super::*;
use axum::routing::post;
mod evaluation;
mod library;
mod lifecycle;
mod write;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .merge(lifecycle::routes())
        .merge(library::routes())
        .route("/api/v1/recipes", get(catalogue).post(write::create))
        .route("/api/v1/recipes/{recipe_id}", get(card))
        .route(
            "/api/v1/recipes/{recipe_id}/versions",
            get(history).post(write::append),
        )
        .route(
            "/api/v1/recipes/{recipe_id}/versions/{version_id}",
            get(version),
        )
        .route(
            "/api/v1/recipes/{recipe_id}/versions/{version_id}/methods/{method_id}",
            get(method),
        )
        .route(
            "/api/v1/households/{id}/recipe-evaluations",
            post(evaluation::run),
        )
}
fn absent() -> Failure {
    Failure::Household(StatusCode::NOT_FOUND, "RECIPE_NOT_FOUND")
}
fn id(s: &str) -> Result<Uuid, Failure> {
    Uuid::parse_str(s).map_err(|_| bad())
}
fn decode(s: &str) -> Result<Value, Failure> {
    serde_json::from_str(s).map_err(|_| Failure::Unavailable)
}
fn reply(value: Value) -> Response {
    finish(Json(value).into_response(), Uuid::new_v4().to_string())
}
fn etag(v: Uuid) -> String {
    format!(r#""rv1.{v}""#)
}
fn tagged(value: Value, v: Uuid, created: bool) -> Result<Response, Failure> {
    let mut out = reply(value);
    out.headers_mut().insert(
        header::ETAG,
        etag(v).parse().map_err(|_| Failure::Unavailable)?,
    );
    if created {
        *out.status_mut() = StatusCode::CREATED;
    }
    Ok(out)
}
type One = Result<Path<String>, PathRejection>;
type Pair = Result<Path<(String, String)>, PathRejection>;
type Triple = Result<Path<(String, String, String)>, PathRejection>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    limit: Option<i32>,
    cursor: Option<String>,
    scope: Option<String>,
    q: Option<String>,
    equipment_id: Option<String>,
    meal_type_id: Option<String>,
}
impl Search {
    fn bounds(&self) -> Result<(i32, Uuid), Failure> {
        let n = self.limit.unwrap_or(20);
        if !(1..=100).contains(&n) {
            return Err(bad());
        }
        Ok((
            n,
            self.cursor
                .as_deref()
                .map(id)
                .transpose()?
                .unwrap_or_default(),
        ))
    }
}
fn page(mut rows: Vec<(Uuid, String)>, n: i32) -> Result<Response, Failure> {
    let next = if rows.len() > n as usize {
        rows.pop();
        rows.last().map(|x| x.0.to_string())
    } else {
        None
    };
    let items = rows
        .iter()
        .map(|x| decode(&x.1))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(reply(json!({"items":items,"next_cursor":next})))
}
async fn catalogue(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    query: Result<Query<Search>, QueryRejection>,
) -> Result<Response, Failure> {
    let Query(p) = query.map_err(|_| bad())?;
    let (n, after) = p.bounds()?;
    let scope = p.scope.as_deref().unwrap_or("PUBLIC");
    if !matches!(scope, "PUBLIC" | "FAMILY" | "OWN") || p.q.as_ref().is_some_and(|q| q.len() > 256)
    {
        return Err(bad());
    }
    let rows=sqlx::query_as::<_,(Uuid,String)>("SELECT s.id,s.summary::text FROM food.v_recipe_summaries s
 JOIN food.recipe_cards c ON c.id=s.id WHERE food.recipe_visible(c,$1) AND s.id>$2
 AND (s.visibility=$3 OR ($3='OWN' AND s.creator_id=$1))
 AND strpos(lower(s.title),lower($4))>0
 AND ($5::uuid IS NULL OR EXISTS(SELECT FROM food.recipe_tools WHERE version_id=s.version_id AND equipment_id=$5 AND required))
 AND ($6::uuid IS NULL OR EXISTS(SELECT FROM food.recipe_tags t JOIN food.recipe_categories k ON k.id=t.category_id
 WHERE t.version_id=s.version_id AND k.kind='MEAL_TYPE' AND t.category_id=$6))
 ORDER BY s.id LIMIT $7")
 .bind(user.account_id()).bind(after).bind(scope).bind(p.q.unwrap_or_default())
 .bind(p.equipment_id.as_deref().map(id).transpose()?).bind(p.meal_type_id.as_deref().map(id).transpose()?)
 .bind(n+1).fetch_all(&state.db).await.map_err(db)?;
    page(rows, n)
}
async fn card(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let (v, s) = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT coalesce(c.access_tag,s.version_id),s.summary::text FROM food.v_recipe_summaries s
 JOIN food.recipe_cards c ON c.id=s.id WHERE c.id=$1 AND food.recipe_visible(c,$2)",
    )
    .bind(id(&raw)?)
    .bind(user.account_id())
    .fetch_optional(&state.db)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    tagged(decode(&s)?, v, false)
}
async fn history(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
    query: Result<Query<Search>, QueryRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let Query(p) = query.map_err(|_| bad())?;
    if p.q.is_some() || p.scope.is_some() || p.equipment_id.is_some() || p.meal_type_id.is_some() {
        return Err(bad());
    }
    let (n, after) = p.bounds()?;
    let rows = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT v.id,food.recipe_document(v.id)::text FROM food.recipe_cards c
 JOIN food.recipe_versions v ON v.recipe_id=c.id WHERE c.id=$1 AND food.recipe_version_visible(c,v,$2)
 AND v.sealed_at IS NOT NULL AND v.id>$3 ORDER BY v.id LIMIT $4",
    )
    .bind(id(&raw)?)
    .bind(user.account_id())
    .bind(after)
    .bind(n + 1)
    .fetch_all(&state.db)
    .await
    .map_err(db)?;
    if rows.is_empty() && p.cursor.is_none() {
        return Err(absent());
    }
    page(rows, n)
}
async fn document(pool: &PgPool, user: &Registered, r: Uuid, v: Uuid) -> Result<Value, Failure> {
    let text=sqlx::query_scalar::<_,String>("SELECT food.recipe_document(v.id)::text FROM food.recipe_versions v
 JOIN food.recipe_cards c ON c.id=v.recipe_id WHERE c.id=$1 AND v.id=$2 AND v.sealed_at IS NOT NULL AND food.recipe_version_visible(c,v,$3)")
 .bind(r).bind(v).bind(user.account_id()).fetch_optional(pool).await.map_err(db)?.ok_or_else(absent)?;
    decode(&text)
}
async fn version(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Pair,
) -> Result<Response, Failure> {
    let Path((r, v)) = path.map_err(|_| bad())?;
    Ok(reply(document(&state.db, &user, id(&r)?, id(&v)?).await?))
}
async fn method(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Triple,
) -> Result<Response, Failure> {
    let Path((r, v, m)) = path.map_err(|_| bad())?;
    let value = document(&state.db, &user, id(&r)?, id(&v)?).await?;
    let key = id(&m)?.to_string();
    let item = value["methods"]
        .as_array()
        .and_then(|xs| xs.iter().find(|x| x["id"] == key))
        .ok_or_else(absent)?;
    Ok(reply(item.clone()))
}
