//! References retain no content. Recheck current visibility on every list.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    name: String,
    visibility: String,
    household_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Window {
    limit: Option<i32>,
    cursor: Option<String>,
}
type Params = Result<Query<Window>, QueryRejection>;
fn bounds(params: Params) -> Result<(i32, Uuid), Failure> {
    let Query(p) = params.map_err(|_| bad())?;
    let n = p.limit.unwrap_or(20);
    if !(1..=100).contains(&n) {
        return Err(bad());
    }
    Ok((
        n,
        p.cursor.as_deref().map(id).transpose()?.unwrap_or_default(),
    ))
}
fn tagged_collection(s: &str, new: bool) -> Result<Response, Failure> {
    let item = decode(s)?;
    let tag = item["etag"]
        .as_str()
        .ok_or(Failure::Unavailable)?
        .parse()
        .map_err(|_| Failure::Unavailable)?;
    let mut res = if new { created(item) } else { reply(item) };
    res.headers_mut().insert(header::ETAG, tag);
    Ok(res)
}
pub(super) async fn saved(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    params: Params,
) -> Result<Response, Failure> {
    let (n, after) = bounds(params)?;
    let rows = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT c.id,s.summary::text FROM food.saved_recipes x
 JOIN food.recipe_cards c ON c.id=x.recipe_id JOIN food.v_recipe_summaries s ON s.id=c.id
 WHERE x.user_id=$1 AND c.id>$2 AND food.recipe_visible(c,$1) ORDER BY c.id LIMIT $3",
    )
    .bind(user.account_id())
    .bind(after)
    .bind(n + 1)
    .fetch_all(&state.db)
    .await
    .map_err(db)?;
    page(rows, n)
}
pub(super) async fn save(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    method: Method,
    path: One,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let r = id(&raw)?;
    let actor = user.account_id();
    if method == Method::PUT {
        let ok:bool=sqlx::query_scalar("WITH allowed AS (SELECT c.id FROM food.recipe_cards c JOIN food.v_recipe_summaries s ON s.id=c.id
 WHERE c.id=$1 AND food.recipe_visible(c,$2)), added AS (INSERT INTO food.saved_recipes(user_id,recipe_id)
 SELECT $2,id FROM allowed ON CONFLICT DO NOTHING) SELECT EXISTS(SELECT FROM allowed)")
 .bind(r).bind(actor).fetch_one(&state.db).await.map_err(db)?;
        if !ok {
            return Err(absent());
        }
    } else {
        sqlx::query("DELETE FROM food.saved_recipes WHERE user_id=$1 AND recipe_id=$2")
            .bind(actor)
            .bind(r)
            .execute(&state.db)
            .await
            .map_err(db)?;
    }
    Ok(empty())
}
pub(super) async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    headers: HeaderMap,
    payload: Result<Json<Input>, JsonRejection>,
) -> Result<Response, Failure> {
    let input = body(payload)?;
    let actor = user.account_id();
    let k = key(&headers)?;
    let h = input.household_id.as_deref().map(id).transpose()?;
    let mut tx = match (input.visibility.as_str(), h) {
        ("PRIVATE", None) => state.db.begin().await.map_err(db)?,
        ("FAMILY", Some(x)) => open(&state.db, &user, x).await?,
        _ => return Err(Failure::Invalid),
    };
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 100 || input.name.chars().any(char::is_control) {
        return Err(Failure::Invalid);
    }
    serialize_key(&mut tx, actor, k).await?;
    sqlx::query(
        "INSERT INTO food.recipe_collections(owner_id,name,visibility,household_id,key_hash)
 VALUES($1,$2,$3,$4,sha256(convert_to($5::text,'UTF8'))) ON CONFLICT(owner_id,key_hash) DO NOTHING",
    )
    .bind(actor)
    .bind(name)
    .bind(&input.visibility)
    .bind(h)
    .bind(k)
    .execute(&mut *tx)
    .await
    .map_err(invalid)?;
    let value=sqlx::query_scalar::<_,String>("SELECT food.collection_json(b)::text FROM food.recipe_collections b
 WHERE owner_id=$1 AND name=$2 AND visibility=$3 AND household_id IS NOT DISTINCT FROM $4::uuid AND key_hash=sha256(convert_to($5::text,'UTF8')) AND deleted_at IS NULL")
 .bind(actor).bind(name).bind(&input.visibility).bind(h).bind(k).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(conflict)?;
    tx.commit().await.map_err(db)?;
    tagged_collection(&value, true)
}
pub(super) async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    params: Params,
) -> Result<Response, Failure> {
    let (n, after) = bounds(params)?;
    let rows = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT b.id,food.collection_json(b)::text FROM food.recipe_collections b
 WHERE food.collection_visible(b,$1) AND b.id>$2 ORDER BY b.id LIMIT $3",
    )
    .bind(user.account_id())
    .bind(after)
    .bind(n + 1)
    .fetch_all(&state.db)
    .await
    .map_err(db)?;
    page(rows, n)
}
pub(super) async fn read(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let text=sqlx::query_scalar::<_,String>("SELECT food.collection_json(b)::text FROM food.recipe_collections b WHERE b.id=$1 AND food.collection_visible(b,$2)")
 .bind(id(&raw)?).bind(user.account_id()).fetch_optional(&state.db).await.map_err(db)?.ok_or_else(absent)?;
    tagged_collection(&text, false)
}
pub(super) async fn items(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
    params: Params,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let b = id(&raw)?;
    let actor = user.account_id();
    let (n, after) = bounds(params)?;
    sqlx::query(
        "SELECT 1 FROM food.recipe_collections b WHERE b.id=$1 AND food.collection_visible(b,$2)",
    )
    .bind(b)
    .bind(actor)
    .fetch_optional(&state.db)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    let rows = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT c.id,s.summary::text FROM food.recipe_collections b
 JOIN food.collection_recipes x ON x.collection_id=b.id JOIN food.recipe_cards c ON c.id=x.recipe_id
 JOIN food.v_recipe_summaries s ON s.id=c.id WHERE b.id=$1 AND food.collection_visible(b,$2)
 AND food.recipe_visible(c,$2) AND c.id>$3 AND (b.visibility='PRIVATE' OR c.visibility='PUBLIC'
 OR (c.visibility='FAMILY' AND c.household_id=b.household_id)) ORDER BY c.id LIMIT $4",
    )
    .bind(b)
    .bind(actor)
    .bind(after)
    .bind(n + 1)
    .fetch_all(&state.db)
    .await
    .map_err(db)?;
    page(rows, n)
}
async fn lock(tx: &mut Tx, b: Uuid, actor: Uuid) -> Result<Uuid, Failure> {
    sqlx::query_scalar("SELECT tag FROM food.recipe_collections b WHERE b.id=$1 AND owner_id=$2 AND food.collection_visible(b,$2) FOR UPDATE")
 .bind(b).bind(actor).fetch_optional(&mut **tx).await.map_err(db)?.ok_or_else(absent)
}
pub(super) async fn edit(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    method: Method,
    path: Pair,
) -> Result<Response, Failure> {
    let Path((raw, recipe)) = path.map_err(|_| bad())?;
    let b = id(&raw)?;
    let r = id(&recipe)?;
    let actor = user.account_id();
    let mut tx = state.db.begin().await.map_err(db)?;
    lock(&mut tx, b, actor).await?;
    let result = if method == Method::PUT {
        sqlx::query("SELECT 1 FROM food.recipe_cards c JOIN food.v_recipe_summaries s ON s.id=c.id CROSS JOIN food.recipe_collections b
 WHERE b.id=$1 AND c.id=$2 AND food.recipe_visible(c,$3) AND (b.visibility='PRIVATE' OR c.visibility='PUBLIC'
 OR (c.visibility='FAMILY' AND c.household_id=b.household_id))")
 .bind(b).bind(r).bind(actor).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
        sqlx::query("INSERT INTO food.collection_recipes VALUES($1,$2) ON CONFLICT DO NOTHING")
    } else {
        sqlx::query("DELETE FROM food.collection_recipes WHERE collection_id=$1 AND recipe_id=$2")
    };
    if result
        .bind(b)
        .bind(r)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected()
        > 0
    {
        sqlx::query("UPDATE food.recipe_collections SET tag=uuidv7() WHERE id=$1")
            .bind(b)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
    }
    tx.commit().await.map_err(db)?;
    Ok(empty())
}
pub(super) async fn remove(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let b = id(&raw)?;
    let expected = single(&headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    let mut tx = state.db.begin().await.map_err(db)?;
    let tag = lock(&mut tx, b, user.account_id()).await?;
    if expected != format!(r#""rc1.{tag}""#) {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_FAILED,
            "PRECONDITION_FAILED",
        ));
    }
    sqlx::query("DELETE FROM food.collection_recipes WHERE collection_id=$1")
        .bind(b)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sqlx::query("UPDATE food.recipe_collections SET deleted_at=clock_timestamp() WHERE id=$1")
        .bind(b)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(empty())
}
