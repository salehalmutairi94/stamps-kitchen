//! Household stock is recorded in exact base units. Opening entries have durable receipts.
use super::*;
mod lots;
mod movements;

#[derive(Clone, Copy)]
enum Resource {
    Food,
    Supplies,
    Locations,
    Balances,
}
impl Resource {
    fn name(self) -> &'static str {
        match self {
            Self::Food => "pantry",
            Self::Supplies => "pantry-supplies",
            Self::Locations => "pantry-locations",
            Self::Balances => "pantry-balances",
        }
    }
}
pub(super) fn routes() -> Router<AppState> {
    let mut app = Router::new()
        .merge(lots::routes())
        .merge(movements::routes());
    for kind in [
        Resource::Food,
        Resource::Supplies,
        Resource::Locations,
        Resource::Balances,
    ] {
        let path = format!("/api/v1/households/{{id}}/{}", kind.name());
        let mut route = get(page);
        if !matches!(kind, Resource::Balances) {
            route = route.post(add);
            app = app.route(
                &format!("{path}/{{entry_id}}"),
                get(detail).layer(Extension(kind)),
            );
        }
        app = app.route(&path, route.layer(Extension(kind)));
    }
    app
}

type HomePath = Result<Path<String>, PathRejection>;
fn uuid(raw: &str) -> Result<Uuid, Failure> {
    Uuid::parse_str(raw).map_err(|_| Failure::Invalid)
}
fn home_id(path: HomePath) -> Result<Uuid, Failure> {
    let Path(s) = path.map_err(|_| bad())?;
    Uuid::parse_str(&s).map_err(|_| bad())
}
fn decode(raw: &str) -> Result<Value, Failure> {
    serde_json::from_str(raw).map_err(|_| Failure::Unavailable)
}
fn absent() -> Failure {
    Failure::Household(StatusCode::NOT_FOUND, "PANTRY_NOT_FOUND")
}
fn output(value: Value) -> Response {
    finish(Json(value).into_response(), Uuid::new_v4().to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Filter {
    limit: Option<i32>,
    cursor: Option<String>,
    location_id: Option<String>,
}

async fn page(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    Extension(kind): Extension<Resource>,
    path: HomePath,
    query: Result<Query<Filter>, QueryRejection>,
) -> Result<Response, Failure> {
    let h = home_id(path)?;
    let Query(filter) = query.map_err(|_| bad())?;
    let limit = filter.limit.unwrap_or(20);
    if !(1..=100).contains(&limit) {
        return Err(bad());
    }
    let location = filter.location_id.as_deref().map(uuid).transpose()?;
    if location.is_some() && matches!(kind, Resource::Locations) {
        return Err(bad());
    }
    let prefix = format!("{}.{}.{}.{location:?}.", h, user.account_id(), kind.name());
    let after = if let Some(cursor) = filter.cursor {
        if cursor.len() > 320 {
            return Err(bad());
        }
        let bytes = B64.decode(cursor).map_err(|_| bad())?;
        let raw = std::str::from_utf8(&bytes).map_err(|_| bad())?;
        Uuid::parse_str(raw.strip_prefix(&prefix).ok_or_else(bad)?).map_err(|_| bad())?
    } else {
        Uuid::nil()
    };
    let mut tx = open(&state.db, &user, h).await?;
    let sql=match kind{
 Resource::Locations=>"SELECT id,jsonb_build_object('id',id,'name',name,'kind',kind)::text
 FROM household.pantry_locations WHERE household_id=$1 AND id>$2 AND $3::uuid IS NULL ORDER BY id LIMIT $4",
 Resource::Balances=>"SELECT b.cursor_id,jsonb_build_object('location_id',b.location_id,'ingredient_id',b.ingredient_id,
 'item_type_id',b.item_type_id,'unit_id',b.unit_id,'unit',u.code,'on_hand',b.on_hand::text,'in_date',b.in_date::text,
 'name_en',coalesce(i.name_en,t.name_en),'name_ar',coalesce(i.name_ar,t.name_ar))::text
 FROM household.pantry_balances b JOIN grocery.item_types t ON t.id=b.item_type_id
 LEFT JOIN food.ingredients i ON i.id=b.ingredient_id JOIN food.units u ON u.id=b.unit_id
 WHERE b.household_id=$1 AND b.cursor_id>$2 AND ($3::uuid IS NULL OR b.location_id=$3)
 ORDER BY b.cursor_id LIMIT $4",
 _=>"SELECT id,doc::text FROM household.pantry_entries WHERE household_id=$1 AND id>$2
 AND ($3::uuid IS NULL OR location_id=$3) AND edible=$5 ORDER BY id LIMIT $4"
 };
    let mut select = sqlx::query_as::<_, (Uuid, String)>(sql)
        .bind(h)
        .bind(after)
        .bind(location)
        .bind(i64::from(limit) + 1);
    if matches!(kind, Resource::Food | Resource::Supplies) {
        select = select.bind(matches!(kind, Resource::Food));
    }
    let rows = select.fetch_all(&mut *tx).await.map_err(db)?;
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

async fn fetch(tx: &mut Tx, h: Uuid, kind: Resource, id: Uuid) -> Result<Value, Failure> {
    let raw = match kind {
        Resource::Locations => {
            sqlx::query_scalar::<_, String>(
                "SELECT jsonb_build_object('id',id,'name',name,'kind',kind)::text
 FROM household.pantry_locations WHERE household_id=$1 AND id=$2",
            )
            .bind(h)
            .bind(id)
            .fetch_optional(&mut **tx)
            .await
        }
        _ => {
            sqlx::query_scalar::<_, String>(
                "SELECT doc::text FROM household.pantry_entries
 WHERE household_id=$1 AND id=$2 AND edible=$3",
            )
            .bind(h)
            .bind(id)
            .bind(matches!(kind, Resource::Food))
            .fetch_optional(&mut **tx)
            .await
        }
    }
    .map_err(db)?
    .ok_or_else(absent)?;
    decode(&raw)
}
async fn detail(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    Extension(kind): Extension<Resource>,
    path: ItemPath,
) -> Result<Response, Failure> {
    let Path((raw, key)) = path.map_err(|_| bad())?;
    let h = uuid(&raw)?;
    let mut tx = open(&state.db, &user, h).await?;
    let doc = fetch(&mut tx, h, kind, uuid(&key)?).await?;
    tx.commit().await.map_err(db)?;
    let mut out = output(doc.clone());
    if let Some(tag) = doc["etag"].as_str() {
        out.headers_mut()
            .insert(header::ETAG, tag.parse().map_err(|_| Failure::Unavailable)?);
    }
    Ok(out)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Place {
    name: String,
    kind: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stock {
    #[serde(default, deserialize_with = "optional")]
    ingredient_id: Option<String>,
    #[serde(default, deserialize_with = "optional")]
    item_type_id: Option<String>,
    #[serde(default, deserialize_with = "optional")]
    location_id: Option<String>,
    #[serde(default, deserialize_with = "optional")]
    expires_on: Option<String>,
    quantity: String,
    unit_id: String,
}

async fn stock(
    tx: &mut Tx,
    h: Uuid,
    actor: Uuid,
    kind: Resource,
    value: Value,
) -> Result<Uuid, Failure> {
    let entry: Stock = serde_json::from_value(value).map_err(|_| Failure::Invalid)?;
    let food = entry.ingredient_id.as_deref().map(uuid).transpose()?;
    let supply = entry.item_type_id.as_deref().map(uuid).transpose()?;
    if !matches!(
        (kind, food, supply),
        (Resource::Food, Some(_), None) | (Resource::Supplies, None, Some(_))
    ) {
        return Err(Failure::Invalid);
    }
    let q = &entry.quantity;
    let (whole, part) = q.split_once('.').unwrap_or((q.as_str(), ""));
    if whole.is_empty()
        || whole.len() > 12
        || part.len() > 6
        || q.ends_with('.')
        || !whole
            .bytes()
            .chain(part.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err(Failure::Invalid);
    }
    if entry.expires_on.as_ref().is_some_and(|date| {
        date.len() != 10
            || !date.bytes().enumerate().all(|(n, b)| {
                if n == 4 || n == 7 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            })
    }) {
        return Err(Failure::Invalid);
    }
    sqlx::query_scalar::<_, Uuid>(include_str!("pantry/add.sql"))
        .bind(h)
        .bind(entry.location_id.as_deref().map(uuid).transpose()?)
        .bind(food)
        .bind(supply)
        .bind(q)
        .bind(uuid(&entry.unit_id)?)
        .bind(entry.expires_on)
        .bind(actor)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?
        .ok_or(Failure::Invalid)
}

async fn add(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    Extension(kind): Extension<Resource>,
    path: HomePath,
    headers: HeaderMap,
    payload: Result<Json<Value>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home_id(path)?;
    let key = single(&headers, "idempotency-key")?.ok_or_else(bad)?;
    if !(16..=128).contains(&key.len()) || key.trim() != key {
        return Err(bad());
    }
    let data = body(payload)?;
    let request = json!([kind.name(), data]).to_string();
    let actor = user.account_id();
    let mut tx = open(&state.db, &user, h).await?;
    let previous = sqlx::query_as::<_, (bool, String)>(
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
    let doc = if let Some((same, raw)) = previous {
        if !same {
            return Err(conflict());
        }
        decode(&raw)?
    } else {
        let id = if matches!(kind, Resource::Locations) {
            let place: Place = serde_json::from_value(data).map_err(|_| Failure::Invalid)?;
            let name = place.name.trim();
            if !matches!(
                place.kind.as_str(),
                "CUPBOARD" | "FRIDGE" | "FREEZER" | "SUPPLIES"
            ) || name.is_empty()
                || name.chars().count() > 80
                || name.chars().any(char::is_control)
            {
                return Err(Failure::Invalid);
            }
            sqlx::query_scalar::<_, Uuid>(
                "INSERT INTO household.pantry_locations(household_id,name,kind)
 VALUES($1,$2,$3) ON CONFLICT DO NOTHING RETURNING id",
            )
            .bind(h)
            .bind(name)
            .bind(place.kind)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or(Failure::Household(StatusCode::CONFLICT, "LOCATION_EXISTS"))?
        } else {
            stock(&mut tx, h, actor, kind, data).await?
        };
        let item = fetch(&mut tx, h, kind, id).await?;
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
    let location = format!("/api/v1/households/{h}/{}/{id}", kind.name());
    let mut out = output(doc);
    *out.status_mut() = StatusCode::CREATED;
    out.headers_mut().insert(
        header::LOCATION,
        location.parse().map_err(|_| Failure::Unavailable)?,
    );
    Ok(out)
}
