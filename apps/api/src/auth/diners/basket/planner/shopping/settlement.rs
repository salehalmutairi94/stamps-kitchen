//! Events are immutable. Each adjustment stores the resulting purchase balance.
use super::*;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/shopping-lists/{list_id}/purchase-history",
            get(purchases),
        )
        .route(
            "/api/v1/households/{id}/shopping-lists/{list_id}/trip-events",
            get(events).post(append),
        )
}
fn conflict() -> Failure {
    Failure::Household(StatusCode::CONFLICT, "TRIP_CONFLICT")
}
pub(super) async fn require_open(tx: &mut Tx, id: Uuid) -> Result<(), Failure> {
    let closed = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT FROM household.trip_events WHERE list_id=$1 AND kind='COMPLETE')",
    )
    .bind(id)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    if closed {
        return Err(conflict());
    }
    Ok(())
}

pub(super) async fn summarize(tx: &mut Tx, id: Uuid, doc: &mut Value) -> Result<(), Failure> {
    trips::spending(tx, id, doc).await?;
    let bought = doc["spending"]["items"]
        .as_array()
        .ok_or(Failure::Unavailable)?;
    let mut missing_items = Vec::new();
    let mut covered = 0;
    for item in trips::items(doc) {
        let quantity = item["packages"].as_i64().ok_or(Failure::Unavailable)?;
        let got = bought
            .iter()
            .find(|row| row["position"] == item["position"])
            .and_then(|row| row["packages"].as_i64())
            .unwrap_or(0);
        if quantity == got {
            covered += 1
        } else {
            missing_items.push(json!({"position":item["position"],"packages":quantity-got,"essential":item["essential"]}));
        }
    }
    doc["spending"]["fulfilled_positions"] = json!(covered);
    doc["spending"]["outstanding"] = json!(missing_items);
    Ok(())
}

type Paging = Result<Query<Page>, QueryRejection>;
async fn purchases(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ListPath,
    query: Paging,
) -> Result<Response, Failure> {
    history(state, user, path, query, false).await
}
async fn events(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ListPath,
    query: Paging,
) -> Result<Response, Failure> {
    history(state, user, path, query, true).await
}
async fn history(
    state: AppState,
    user: Registered,
    path: ListPath,
    query: Paging,
    events: bool,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let Query(page) = query.map_err(|_| bad())?;
    let before = page.before.as_deref().map(parse_id).transpose()?;
    let mut tx = open(&state.db, &user, h).await?;
    sqlx::query("SELECT id FROM household.shopping_lists WHERE id=$1 AND household_id=$2 AND (author_id=$3 OR shared) FOR SHARE")
 .bind(id).bind(h).bind(user.account_id()).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    let sql = if events {
        "SELECT (to_jsonb(e)-'key_hash'-'actor_id'-'list_id')::text FROM household.trip_events e
 WHERE list_id=$1 AND ($2::uuid IS NULL OR id<$2) ORDER BY id DESC LIMIT 51"
    } else {
        "SELECT (to_jsonb(p)-'list_id')::text FROM household.net_purchases p
 WHERE list_id=$1 AND ($2::uuid IS NULL OR id<$2) ORDER BY id DESC LIMIT 51"
    };
    let rows = sqlx::query_scalar::<_, String>(sql)
        .bind(id)
        .bind(before)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
    let items = rows
        .iter()
        .take(50)
        .map(|s| decode(s))
        .collect::<Result<Vec<_>, _>>()?;
    tx.commit().await.map_err(db)?;
    Ok(finish(
        Json(json!({"items":items,"has_more":rows.len()>50})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE", deny_unknown_fields)]
enum Action {
    Correction {
        version: i64,
        purchase_id: String,
        packages: i64,
        paid_fils: i64,
        delivery_fils: i64,
    },
    Refund {
        version: i64,
        purchase_id: String,
        packages: i64,
        paid_fils: i64,
        delivery_fils: i64,
    },
    Complete {
        version: i64,
        accept_outstanding: bool,
    },
}

async fn append(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ListPath,
    headers: HeaderMap,
    payload: Result<Json<Value>, JsonRejection>,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let actor = user.account_id();
    let key = jobs::key(&headers)?;
    let raw = body(payload)?;
    let request = raw.to_string();
    let action: Action = serde_json::from_value(raw).map_err(|_| Failure::Invalid)?;
    let mut tx = open(&state.db, &user, h).await?;
    let (version, text) = sqlx::query_as::<_, (i64, String)>(
        "SELECT version,document::text FROM household.shopping_lists
 WHERE id=$1 AND household_id=$2 AND author_id=$3 FOR UPDATE",
    )
    .bind(id)
    .bind(h)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    let replay = sqlx::query_scalar::<_, bool>(
        "SELECT request=$4::text::jsonb FROM household.trip_events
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
            return Err(conflict());
        }
        return show(tx, h, actor, id).await;
    }
    let supplied = match &action {
        Action::Complete { version, .. }
        | Action::Correction { version, .. }
        | Action::Refund { version, .. } => *version,
    };
    if version != supplied {
        return Err(conflict());
    }
    let mut doc = decode(&text)?;
    let refund = matches!(&action, Action::Refund { .. });
    if !refund {
        require_open(&mut tx, id).await?
    }
    let (kind, purchase, qty, paid, fee, summary) = match action {
        Action::Complete {
            accept_outstanding, ..
        } => {
            summarize(&mut tx, id, &mut doc).await?;
            let s = &doc["spending"];
            if s["items"].as_array().is_none_or(Vec::is_empty) {
                return Err(conflict());
            }
            if s["fulfilled_positions"] != doc["item_count"] && !accept_outstanding {
                return Err(conflict());
            }
            ("COMPLETE", None, None, None, None, Some(s.to_string()))
        }
        Action::Correction {
            purchase_id,
            packages,
            paid_fils,
            delivery_fils,
            ..
        }
        | Action::Refund {
            purchase_id,
            packages,
            paid_fils,
            delivery_fils,
            ..
        } => {
            let pid = parse_id(&purchase_id)?;
            let values = [packages, paid_fils, delivery_fils];
            let [q, p, d] = adjust(&mut tx, id, pid, &doc, values, refund).await?;
            (
                if refund { "REFUND" } else { "CORRECTION" },
                Some(pid),
                Some(q),
                Some(p),
                Some(d),
                None,
            )
        }
    };
    sqlx::query("INSERT INTO household.trip_events(list_id,actor_id,purchase_id,kind,list_version,key_hash,request,packages,paid_fils,delivery_fils,summary)
 VALUES($1,$2,$3,$4,$5,sha256(convert_to($6::text,'UTF8')),$7::text::jsonb,$8,$9,$10,$11::text::jsonb)")
 .bind(id).bind(actor).bind(purchase).bind(kind).bind(version+1).bind(key).bind(request)
 .bind(qty).bind(paid).bind(fee).bind(summary).execute(&mut *tx).await.map_err(db)?;
    sqlx::query("UPDATE household.shopping_lists SET version=version+1 WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    show(tx, h, actor, id).await
}

async fn adjust(
    tx: &mut Tx,
    id: Uuid,
    pid: Uuid,
    doc: &Value,
    values: [i64; 3],
    refund: bool,
) -> Result<[i64; 3], Failure> {
    if values.iter().any(|v| !(0..=MAX).contains(v)) {
        return Err(Failure::Invalid);
    }
    let (pos, q, p, d, owns_fee) = sqlx::query_as::<_, (i32, i64, i64, i64, bool)>(
        "SELECT item_position,packages,paid_fils,delivery_fils,original_delivery_fils IS NOT NULL
 FROM household.net_purchases WHERE list_id=$1 AND id=$2",
    )
    .bind(id)
    .bind(pid)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    let [n, c, f] = if refund {
        [q - values[0], p - values[1], d - values[2]]
    } else {
        values
    };
    if n < 0 || c < 0 || f < 0 || (!owns_fee && f != 0) || [n, c, f] == [q, p, d] {
        return Err(conflict());
    }
    let limit = trips::items(doc)
        .find(|i| i["position"] == pos)
        .and_then(|i| i["packages"].as_i64())
        .ok_or(Failure::Unavailable)?;
    let (others,spent)=sqlx::query_as::<_,(i64,i64)>("SELECT coalesce(sum(packages) FILTER(WHERE item_position=$3),0)::bigint,
 coalesce(sum(paid_fils+delivery_fils),0)::bigint FROM household.net_purchases WHERE list_id=$1 AND id<>$2")
 .bind(id).bind(pid).bind(pos).fetch_one(&mut **tx).await.map_err(db)?;
    if n > limit - others || spent + c + f > MAX {
        return Err(conflict());
    }
    Ok([n, c, f])
}
