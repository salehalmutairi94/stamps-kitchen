//! Imported stock becomes household inventory. Shopping history stays author scoped.
use super::*;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/pantry-imports",
            axum::routing::post(import),
        )
        .route("/api/v1/households/{id}/pantry-lots", get(list_lots))
        .route(
            "/api/v1/households/{id}/pantry-lots/{lot_id}",
            get(read_lot).put(replace),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Import {
    list_id: String,
    purchase_id: String,
    confirm_household_stock: bool,
    #[serde(default, deserialize_with = "optional")]
    location_id: Option<String>,
    #[serde(default, deserialize_with = "optional")]
    expires_on: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    location_id: Value,
    expires_on: Value,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchLots {
    limit: Option<i32>,
    cursor: Option<String>,
    location_id: Option<String>,
    status: Option<String>,
}

async fn valid_date(tx: &mut Tx, date: Option<&str>) -> Result<(), Failure> {
    let Some(day) = date else { return Ok(()) };
    if day.len() != 10
        || !day.bytes().enumerate().all(|(n, c)| {
            if n == 4 || n == 7 {
                c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return Err(Failure::Invalid);
    }
    if !sqlx::query_scalar::<_, bool>("SELECT pg_input_is_valid($1::text,'date')")
        .bind(day)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?
    {
        return Err(Failure::Invalid);
    }
    Ok(())
}
async fn lot(tx: &mut Tx, h: Uuid, id: Uuid) -> Result<Value, Failure> {
    let raw = sqlx::query_scalar::<_, String>(
        "SELECT (doc||jsonb_build_object('expiry_status',expiry_status))::text
 FROM household.pantry_lots WHERE household_id=$1 AND id=$2",
    )
    .bind(h)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    decode(&raw)
}
fn response(doc: Value) -> Result<Response, Failure> {
    let tag = doc["etag"]
        .as_str()
        .ok_or(Failure::Unavailable)?
        .parse()
        .map_err(|_| Failure::Unavailable)?;
    let mut out = output(doc);
    out.headers_mut().insert(header::ETAG, tag);
    Ok(out)
}
async fn read_lot(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ItemPath,
) -> Result<Response, Failure> {
    let Path((raw, id)) = path.map_err(|_| bad())?;
    let h = uuid(&raw)?;
    let mut tx = open(&state.db, &user, h).await?;
    let doc = lot(&mut tx, h, uuid(&id)?).await?;
    tx.commit().await.map_err(db)?;
    response(doc)
}
async fn list_lots(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: HomePath,
    query: Result<Query<SearchLots>, QueryRejection>,
) -> Result<Response, Failure> {
    let h = home_id(path)?;
    let Query(filter) = query.map_err(|_| bad())?;
    let limit = filter.limit.unwrap_or(20);
    let location = filter.location_id.as_deref().map(uuid).transpose()?;
    let status = filter.status.as_deref().unwrap_or("ALL");
    if !(1..=100).contains(&limit)
        || !matches!(
            status,
            "ALL" | "UNDATED" | "EXPIRED" | "TODAY" | "SOON" | "LATER" | "EMPTY"
        )
    {
        return Err(bad());
    }
    let prefix = format!("lots.{}.{h}.{location:?}.{status}.", user.account_id());
    let after = if let Some(token) = filter.cursor {
        if token.len() > 320 {
            return Err(bad());
        }
        let bytes = B64.decode(token).map_err(|_| bad())?;
        let raw = std::str::from_utf8(&bytes).map_err(|_| bad())?;
        Uuid::parse_str(raw.strip_prefix(&prefix).ok_or_else(bad)?).map_err(|_| bad())?
    } else {
        Uuid::nil()
    };
    let mut tx = open(&state.db, &user, h).await?;
    let rows = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT id,(doc||jsonb_build_object('expiry_status',expiry_status))::text
 FROM household.pantry_lots WHERE household_id=$1 AND id>$2 AND ($3::uuid IS NULL OR location_id=$3)
 AND ($4::text='ALL' OR expiry_status=$4) ORDER BY id LIMIT $5",
    )
    .bind(h)
    .bind(after)
    .bind(location)
    .bind(status)
    .bind(i64::from(limit) + 1)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    let size = limit as usize;
    let next = (rows.len() > size).then(|| B64.encode(format!("{prefix}{}", rows[size - 1].0)));
    let items = rows
        .iter()
        .take(size)
        .map(|r| decode(&r.1))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(output(json!({"items":items,"next_cursor":next})))
}

async fn replace(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ItemPath,
    headers: HeaderMap,
    payload: Result<Json<Assignment>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path((raw, key)) = path.map_err(|_| bad())?;
    let h = uuid(&raw)?;
    let id = uuid(&key)?;
    let tag = single(&headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    let data = body(payload)?;
    let place: Option<String> =
        serde_json::from_value(data.location_id).map_err(|_| Failure::Invalid)?;
    let location = place.as_deref().map(uuid).transpose()?;
    let date: Option<String> =
        serde_json::from_value(data.expires_on).map_err(|_| Failure::Invalid)?;
    let mut tx = open(&state.db, &user, h).await?;
    let current = lot(&mut tx, h, id).await?;
    if current["etag"] != tag {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_FAILED,
            "PRECONDITION_FAILED",
        ));
    }
    valid_date(&mut tx, date.as_deref()).await?;
    let result=sqlx::query("UPDATE household.pantry_stock s SET location_id=$3,expires_on=$4::text::date,
 revision=revision+CASE WHEN location_id IS DISTINCT FROM $3 OR expires_on IS DISTINCT FROM $4::text::date THEN 1 ELSE 0 END
 WHERE household_id=$1 AND id=$2 AND ($3::uuid IS NULL OR EXISTS(SELECT FROM household.pantry_locations l
 WHERE l.household_id=$1 AND l.id=$3 AND l.edible=s.edible))")
 .bind(h).bind(id).bind(location).bind(date).execute(&mut *tx).await.map_err(db)?;
    if result.rows_affected() != 1 {
        return Err(Failure::Invalid);
    }
    let doc = lot(&mut tx, h, id).await?;
    tx.commit().await.map_err(db)?;
    response(doc)
}

async fn import(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: HomePath,
    headers: HeaderMap,
    payload: Result<Json<Value>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home_id(path)?;
    let actor = user.account_id();
    let key = single(&headers, "idempotency-key")?.ok_or_else(bad)?;
    if !(16..=128).contains(&key.len()) || key.trim() != key {
        return Err(bad());
    }
    let raw = body(payload)?;
    let request = json!(["pantry-imports", raw]).to_string();
    let entry: Import = serde_json::from_value(raw).map_err(|_| Failure::Invalid)?;
    if !entry.confirm_household_stock {
        return Err(Failure::Invalid);
    }
    let list = uuid(&entry.list_id)?;
    let purchase = uuid(&entry.purchase_id)?;
    let location = entry.location_id.as_deref().map(uuid).transpose()?;
    let mut tx = open(&state.db, &user, h).await?;
    sqlx::query("SELECT id FROM household.shopping_lists WHERE household_id=$1 AND author_id=$2 AND id=$3 FOR UPDATE")
 .bind(h).bind(actor).bind(list).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    let replay = sqlx::query_as::<_, (bool, String)>(
        "SELECT request=$4::text::jsonb,response::text FROM household.pantry_requests
 WHERE household_id=$1 AND actor_id=$2 AND key_hash=sha256(convert_to($3::text,'UTF8'))",
    )
    .bind(h)
    .bind(actor)
    .bind(key)
    .bind(&request)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let doc = if let Some((same, receipt)) = replay {
        if !same {
            return Err(conflict());
        }
        decode(&receipt)?
    } else {
        valid_date(&mut tx, entry.expires_on.as_deref()).await?;
        let id = sqlx::query_scalar::<_, Uuid>(include_str!("import.sql"))
            .bind(h)
            .bind(actor)
            .bind(list)
            .bind(purchase)
            .bind(location)
            .bind(entry.expires_on)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| {
                if e.as_database_error()
                    .is_some_and(|d| d.is_unique_violation())
                {
                    Failure::Household(StatusCode::CONFLICT, "PURCHASE_ALREADY_IMPORTED")
                } else {
                    Failure::Unavailable
                }
            })?
            .ok_or(Failure::Household(
                StatusCode::CONFLICT,
                "PURCHASE_NOT_IMPORTABLE",
            ))?;
        let item = lot(&mut tx, h, id).await?;
        sqlx::query(
            "INSERT INTO household.pantry_requests(household_id,actor_id,key_hash,request,response)
 VALUES($1,$2,sha256(convert_to($3::text,'UTF8')),$4::text::jsonb,$5::text::jsonb)",
        )
        .bind(h)
        .bind(actor)
        .bind(key)
        .bind(request)
        .bind(item.to_string())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        item
    };
    tx.commit().await.map_err(db)?;
    let id = doc["id"].as_str().ok_or(Failure::Unavailable)?;
    let path = format!("/api/v1/households/{h}/pantry-lots/{id}");
    let mut out = response(doc)?;
    *out.status_mut() = StatusCode::CREATED;
    out.headers_mut().insert(
        header::LOCATION,
        path.parse().map_err(|_| Failure::Unavailable)?,
    );
    Ok(out)
}
