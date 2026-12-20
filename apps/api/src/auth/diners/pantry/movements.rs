//! Apply exact quantities to one lot at a time under the household write lock.
use super::*;

pub(super) fn routes() -> Router<AppState> {
    let mut app = Router::new();
    for kind in [Resource::Food, Resource::Supplies] {
        let path = format!(
            "/api/v1/households/{{id}}/{}/{{entry_id}}/movements",
            kind.name()
        );
        app = app.route(&path, get(history).post(record).layer(Extension(kind)));
    }
    app
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Movement {
    kind: String,
    quantity: String,
    unit_id: String,
    #[serde(default, deserialize_with = "optional")]
    expected_etag: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    limit: Option<i32>,
    cursor: Option<String>,
}

fn ids(path: ItemPath) -> Result<(Uuid, Uuid), Failure> {
    let Path((home, lot)) = path.map_err(|_| bad())?;
    Ok((uuid(&home)?, uuid(&lot)?))
}
fn reply(item: Value) -> Result<Response, Failure> {
    let tag = item["etag"]
        .as_str()
        .ok_or(Failure::Unavailable)?
        .parse()
        .map_err(|_| Failure::Unavailable)?;
    let mut out = output(item);
    out.headers_mut().insert(header::ETAG, tag);
    Ok(out)
}
fn valid_quantity(q: &str) -> bool {
    let (whole, frac) = q.split_once('.').unwrap_or((q, ""));
    !whole.is_empty()
        && whole.len() <= 12
        && frac.len() <= 6
        && !q.ends_with('.')
        && whole
            .bytes()
            .chain(frac.bytes())
            .all(|b| b.is_ascii_digit())
}

async fn record(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    Extension(resource): Extension<Resource>,
    path: ItemPath,
    headers: HeaderMap,
    payload: Result<Json<Value>, JsonRejection>,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let actor = user.account_id();
    let key = single(&headers, "idempotency-key")?.ok_or_else(bad)?;
    if !(16..=128).contains(&key.len()) || key.trim() != key {
        return Err(bad());
    }
    let raw = body(payload)?;
    let precondition = single(&headers, "if-match")?;
    let request = json!([
        "movement",
        resource.name(),
        id.to_string(),
        precondition,
        raw
    ])
    .to_string();
    let data: Movement = serde_json::from_value(raw).map_err(|_| Failure::Invalid)?;
    if !matches!(
        data.kind.as_str(),
        "ADD" | "CONSUME" | "WASTE" | "SPOILAGE" | "CORRECT"
    ) || !valid_quantity(&data.quantity)
    {
        return Err(Failure::Invalid);
    }
    let unit = uuid(&data.unit_id)?;
    let mut tx = open(&state.db, &user, h).await?;
    let current = fetch(&mut tx, h, resource, id).await?;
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
    if let Some((same, raw)) = replay {
        if !same {
            return Err(conflict());
        }
        tx.commit().await.map_err(db)?;
        return reply(decode(&raw)?);
    }
    if data.kind == "CORRECT" && precondition.is_none() && data.expected_etag.is_none() {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_REQUIRED,
            "PRECONDITION_REQUIRED",
        ));
    }
    for tag in [precondition, data.expected_etag.as_deref()]
        .into_iter()
        .flatten()
    {
        if current["etag"] != tag {
            return Err(Failure::Household(
                StatusCode::PRECONDITION_FAILED,
                "PRECONDITION_FAILED",
            ));
        }
    }
    let result = sqlx::query(include_str!("move.sql"))
        .bind(h)
        .bind(id)
        .bind(unit)
        .bind(data.quantity)
        .bind(data.kind)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    if result.rows_affected() != 1 {
        return Err(Failure::Invalid);
    }
    let item = fetch(&mut tx, h, resource, id).await?;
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
    tx.commit().await.map_err(db)?;
    reply(item)
}

async fn history(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    Extension(resource): Extension<Resource>,
    path: ItemPath,
    query: Result<Query<Window>, QueryRejection>,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let Query(page) = query.map_err(|_| bad())?;
    let limit = page.limit.unwrap_or(20);
    if !(1..=100).contains(&limit) {
        return Err(bad());
    }
    let prefix = format!("mv.{}.{h}.{id}.", user.account_id());
    let before = if let Some(cursor) = page.cursor {
        if cursor.len() > 220 {
            return Err(bad());
        }
        let bytes = B64.decode(cursor).map_err(|_| bad())?;
        let raw = std::str::from_utf8(&bytes).map_err(|_| bad())?;
        raw.strip_prefix(&prefix)
            .ok_or_else(bad)?
            .parse::<i64>()
            .map_err(|_| bad())?
    } else {
        i64::MAX
    };
    let mut tx = open(&state.db, &user, h).await?;
    let item = fetch(&mut tx, h, resource, id).await?;
    let rows = sqlx::query_as::<_, (i64, String)>(
        "SELECT revision,jsonb_build_object('id',id,'revision',revision,'kind',kind,
 'before',trim_scale(prior)::text,'after',trim_scale(balance)::text,'delta',trim_scale(delta)::text,
 'unit_id',unit_id,'unmatched',trim_scale(unmatched)::text,'recorded_at',recorded_at,
 'by_me',coalesce(actor_id=$5,false))::text FROM household.pantry_movements
 WHERE household_id=$1 AND stock_id=$2 AND revision<$3 ORDER BY revision DESC LIMIT $4",
    )
    .bind(h)
    .bind(id)
    .bind(before)
    .bind(i64::from(limit) + 1)
    .bind(user.account_id())
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let audit = sqlx::query_scalar::<_, String>(
        "SELECT jsonb_build_object('ledger_quantity',ledger_quantity::text,
 'balanced',balanced,'consumed',consumed::text,'wasted',wasted::text,'spoiled',spoiled::text,
 'returned',returned::text,'correction_delta',correction_delta::text)::text
 FROM household.pantry_audit WHERE household_id=$1 AND stock_id=$2",
    )
    .bind(h)
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    let size = limit as usize;
    let next = (rows.len() > size).then(|| B64.encode(format!("{prefix}{}", rows[size - 1].0)));
    let entries = rows
        .iter()
        .take(size)
        .map(|r| decode(&r.1))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(output(
        json!({"stock":item,"audit":decode(&audit)?,"items":entries,"next_cursor":next}),
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn decimal_syntax() {
        for valid in ["0", "0.000001", "999999999999.999999"] {
            assert!(super::valid_quantity(valid))
        }
        for invalid in [
            "",
            ".1",
            "1.",
            "1e2",
            "-1",
            " 1",
            "1.0000001",
            "1..1",
            "1000000000000",
        ] {
            assert!(!super::valid_quantity(invalid))
        }
    }
}
