use super::*;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/shopping-lists/{list_id}/sharing",
            axum::routing::put(share),
        )
        .route(
            "/api/v1/households/{id}/shopping-lists/{list_id}/purchases",
            axum::routing::post(record),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sharing {
    shared: bool,
}

async fn share(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ListPath,
    headers: HeaderMap,
    payload: Result<Json<Sharing>, JsonRejection>,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let actor = user.account_id();
    let data = body(payload)?;
    let tag = single(&headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    let mut tx = open(&state.db, &user, h).await?;
    let v = sqlx::query_scalar::<_, i64>(
        "SELECT version FROM household.shopping_lists
 WHERE household_id=$1 AND author_id=$2 AND id=$3 FOR UPDATE",
    )
    .bind(h)
    .bind(actor)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    if tag != etag(id, v) {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_FAILED,
            "PRECONDITION_FAILED",
        ));
    }
    sqlx::query("UPDATE household.shopping_lists SET shared=$1,version=version+1 WHERE id=$2 AND shared<>$1")
 .bind(data.shared).bind(id).execute(&mut *tx).await.map_err(db)?;
    show(tx, h, actor, id).await
}

pub(super) async fn spending(tx: &mut Tx, id: Uuid, doc: &mut Value) -> Result<(), Failure> {
    let raw=sqlx::query_scalar::<_,String>("WITH lines AS (
 SELECT item_position,sum(packages) AS qty,sum(paid_fils) AS paid,sum(coalesce(delivery_fils,0)) AS fee
 FROM household.net_purchases WHERE list_id=$1 GROUP BY item_position)
 SELECT jsonb_build_object('items',coalesce(jsonb_agg(jsonb_build_object('position',item_position,
 'packages',qty,'paid_fils',paid,'delivery_fils',fee) ORDER BY item_position),'[]'::jsonb),
 'actual_fils',coalesce(sum(paid+fee),0))::text FROM lines")
 .bind(id).fetch_one(&mut **tx).await.map_err(db)?;
    let mut summary = decode(&raw)?;
    let actual = summary["actual_fils"]
        .as_i64()
        .ok_or(Failure::Unavailable)?;
    let budget = doc["budget_fils"].as_i64().ok_or(Failure::Unavailable)?;
    let estimate = doc["total_fils"].as_i64().ok_or(Failure::Unavailable)?;
    summary["balance_fils"] = json!(budget - actual);
    summary["variance_fils"] = json!(actual - estimate);
    doc["spending"] = summary;
    Ok(())
}

pub(super) fn items(doc: &Value) -> impl Iterator<Item = &Value> {
    doc["stores"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|store| store["categories"].as_array().into_iter().flatten())
        .flat_map(|category| category["items"].as_array().into_iter().flatten())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Purchase {
    version: i64,
    position: i32,
    packages: i64,
    paid_fils: i64,
    delivery_fils: Option<i64>,
}

fn conflict_trip() -> Failure {
    Failure::Household(StatusCode::CONFLICT, "SHOPPING_CONFLICT")
}

async fn record(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ListPath,
    headers: HeaderMap,
    payload: Result<Json<Purchase>, JsonRejection>,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let actor = user.account_id();
    let key = jobs::key(&headers)?;
    let data = body(payload)?;
    if data.packages < 1
        || !(0..=MAX).contains(&data.paid_fils)
        || data.delivery_fils.is_some_and(|n| !(0..=MAX).contains(&n))
    {
        return Err(Failure::Invalid);
    }
    let request = json!([
        data.version,
        data.position,
        data.packages,
        data.paid_fils,
        data.delivery_fils
    ])
    .to_string();
    let mut tx = open(&state.db, &user, h).await?;
    let (v, raw) = sqlx::query_as::<_, (i64, String)>(
        "SELECT version,document::text FROM household.shopping_lists
 WHERE household_id=$1 AND (author_id=$2 OR shared) AND id=$3 FOR UPDATE",
    )
    .bind(h)
    .bind(actor)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    let replay = sqlx::query_scalar::<_, bool>(
        "SELECT request=$4::text::jsonb FROM household.shopping_purchases
 WHERE list_id=$1 AND actor_id=$2 AND key_hash=sha256(convert_to($3::text,'UTF8'))",
    )
    .bind(id)
    .bind(actor)
    .bind(key)
    .bind(&request)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    if let Some(same) = replay {
        if !same {
            return Err(conflict_trip());
        }
        return show(tx, h, actor, id).await;
    }
    settlement::require_open(&mut tx, id).await?;
    if v != data.version {
        return Err(conflict_trip());
    }
    let doc = decode(&raw)?;
    let item = items(&doc)
        .find(|i| i["position"] == data.position)
        .ok_or(Failure::Invalid)?;
    let store = parse_id(item["store_id"].as_str().ok_or(Failure::Unavailable)?)?;
    let limit = item["packages"].as_i64().ok_or(Failure::Unavailable)?;
    let (qty,paid)=sqlx::query_as::<_,(i64,i64)>("SELECT coalesce(sum(packages) FILTER(WHERE item_position=$2),0)::bigint,
 coalesce(sum(paid_fils+coalesce(delivery_fils,0)),0)::bigint FROM household.net_purchases WHERE list_id=$1")
 .bind(id).bind(data.position).fetch_one(&mut *tx).await.map_err(db)?;
    if data.packages > limit - qty
        || paid + data.paid_fils + data.delivery_fils.unwrap_or_default() > MAX
    {
        return Err(conflict_trip());
    }
    sqlx::query("INSERT INTO household.shopping_purchases(list_id,actor_id,key_hash,request,item_position,packages,store_id,paid_fils,delivery_fils)
 VALUES($1,$2,sha256(convert_to($3::text,'UTF8')),$4::text::jsonb,$5,$6,$7,$8,$9)")
 .bind(id).bind(actor).bind(key).bind(request).bind(data.position).bind(data.packages).bind(store)
 .bind(data.paid_fils).bind(data.delivery_fils).execute(&mut *tx).await.map_err(|e|{
 if e.as_database_error().is_some_and(|d|d.is_unique_violation()){conflict_trip()}else{Failure::Unavailable}
 })?;
    sqlx::query("UPDATE household.shopping_lists SET version=version+1 WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    show(tx, h, actor, id).await
}
