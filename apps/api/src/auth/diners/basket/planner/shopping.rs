//! Import only immutable, server-priced sources. Checklist progress is separate from spending.
use super::*;
mod settlement;
mod swap;
mod trips;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .merge(trips::routes())
        .merge(settlement::routes())
        .merge(swap::routes())
        .route(
            "/api/v1/households/{id}/shopping-lists",
            get(history_page).post(create_list),
        )
        .route(
            "/api/v1/households/{id}/shopping-lists/{list_id}",
            get(detail).put(update),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    plan_id: Option<String>,
    revision: Option<i32>,
    job_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Progress {
    checked: Vec<i32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    before: Option<String>,
}
type ListPath = Result<Path<(String, String)>, PathRejection>;
fn ids(path: ListPath) -> Result<(Uuid, Uuid), Failure> {
    let Path((h, id)) = path.map_err(|_| bad())?;
    Ok((parse_id(&h)?, parse_id(&id)?))
}
fn absent() -> Failure {
    Failure::Household(StatusCode::NOT_FOUND, "SHOPPING_SOURCE_NOT_FOUND")
}
fn changed() -> Failure {
    Failure::Household(StatusCode::CONFLICT, "REFRESH_PLAN")
}
fn decode(raw: &str) -> Result<Value, Failure> {
    serde_json::from_str(raw).map_err(|_| Failure::Unavailable)
}
fn etag(id: Uuid, v: i64) -> String {
    format!(r#""sl1.{id}.{v}""#)
}
async fn show(mut tx: Tx, h: Uuid, actor: Uuid, id: Uuid) -> Result<Response, Failure> {
    let (raw,v)=sqlx::query_as::<_,(String,i64)>("SELECT ((CASE WHEN author_id=$2 THEN document ELSE document-'uncovered_meal_occasions' END)
 ||jsonb_build_object('shared',shared,'is_author',author_id=$2,'id',id,'checked',checked,'created_at',created_at,
 'plan_id',CASE WHEN author_id=$2 THEN plan_id END,'revision',CASE WHEN author_id=$2 THEN revision END,
 'job_id',CASE WHEN author_id=$2 THEN job_id END,'version',version))::text,version
 FROM household.shopping_lists WHERE household_id=$1 AND (author_id=$2 OR shared) AND id=$3")
 .bind(h).bind(actor).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    let mut doc = decode(&raw)?;
    settlement::summarize(&mut tx, id, &mut doc).await?;
    let closing = sqlx::query_scalar::<_, String>(
        "SELECT summary::text FROM household.trip_events WHERE list_id=$1 AND kind='COMPLETE'",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    doc["trip_state"] = json!(if closing.is_some() {
        "COMPLETED"
    } else {
        "OPEN"
    });
    doc["closing_summary"] = closing
        .as_deref()
        .map(decode)
        .transpose()?
        .unwrap_or(Value::Null);
    let mut response = Json(doc).into_response();
    response.headers_mut().insert(
        header::ETAG,
        etag(id, v).parse().map_err(|_| Failure::Unavailable)?,
    );
    tx.commit().await.map_err(db)?;
    Ok(finish(response, Uuid::new_v4().to_string()))
}
async fn detail(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ListPath,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    show(open(&state.db, &user, h).await?, h, user.account_id(), id).await
}
async fn history_page(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    query: Result<Query<Page>, QueryRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let Query(page) = query.map_err(|_| bad())?;
    let cursor = page.before.as_deref().map(parse_id).transpose()?;
    let mut tx = open(&state.db, &user, h).await?;
    let rows=sqlx::query_scalar::<_,String>("SELECT jsonb_build_object('id',id,'created_at',created_at,
 'total_fils',document->'total_fils','item_count',document->'item_count','checked_count',cardinality(checked),
 'completed',EXISTS(SELECT FROM household.trip_events e WHERE e.list_id=shopping_lists.id AND e.kind='COMPLETE'))::text
 FROM household.shopping_lists WHERE household_id=$1 AND (author_id=$2 OR shared) AND ($3::uuid IS NULL OR id<$3)
 ORDER BY id DESC LIMIT 51").bind(h).bind(user.account_id()).bind(cursor).fetch_all(&mut *tx).await.map_err(db)?;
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
async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ListPath,
    headers: HeaderMap,
    payload: Result<Json<Progress>, JsonRejection>,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let actor = user.account_id();
    let tag = single(&headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    let mut data = body(payload)?;
    let mut tx = open(&state.db, &user, h).await?;
    let (v, n) = sqlx::query_as::<_, (i64, i32)>(
        "SELECT version,(document->>'item_count')::int FROM household.shopping_lists
 WHERE household_id=$1 AND (author_id=$2 OR shared) AND id=$3 FOR UPDATE",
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
    settlement::require_open(&mut tx, id).await?;
    data.checked.sort_unstable();
    if data.checked.iter().any(|i| !(1..=n).contains(i))
        || data.checked.windows(2).any(|p| p[0] == p[1])
    {
        return Err(Failure::Invalid);
    }
    sqlx::query("UPDATE household.shopping_lists SET checked=$1,version=version+1 WHERE id=$2 AND checked<>$1")
 .bind(data.checked).bind(id).execute(&mut *tx).await.map_err(db)?;
    show(tx, h, actor, id).await
}

async fn create_list(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Home,
    payload: Result<Json<Source>, JsonRejection>,
) -> Result<Response, Failure> {
    let h = home(path)?;
    let source = body(payload)?;
    let (pid, rev, jid) = match (source.plan_id, source.revision, source.job_id) {
        (Some(raw), Some(r), None) if r > 0 => (Some(parse_id(&raw)?), Some(r), None),
        (None, None, Some(raw)) => (None, None, Some(parse_id(&raw)?)),
        _ => return Err(Failure::Invalid),
    };
    let actor = user.account_id();
    let mut tx = consistent(&state, &user, h).await?;
    if let Some(id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM household.shopping_lists WHERE household_id=$1 AND author_id=$2
 AND ((plan_id=$3 AND revision=$4) OR job_id=$5)",
    )
    .bind(h)
    .bind(actor)
    .bind(pid)
    .bind(rev)
    .bind(jid)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    {
        return show(tx, h, actor, id).await;
    }
    let (request,raw)=sqlx::query_as::<_,(String,String)>("SELECT request::text,snapshot::text FROM household.plan_revisions
 WHERE household_id=$1 AND author_id=$2 AND plan_id=$3 AND revision=$4
 UNION ALL SELECT j.request::text,a.snapshot::text FROM household.accepted_alternatives a
 JOIN household.planning_jobs j ON j.id=a.job_id WHERE a.household_id=$1 AND a.author_id=$2 AND a.job_id=$5")
 .bind(h).bind(actor).bind(pid).bind(rev).bind(jid).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    let input: InputPlan = serde_json::from_str(&request).map_err(|_| Failure::Unavailable)?;
    let mut snapshot = decode(&raw)?;
    let fresh = plan(&mut tx, h, actor, &input, input.validate()?).await?;
    if jid.is_some() {
        let card = snapshot.as_object_mut().ok_or(Failure::Unavailable)?;
        card.remove("id");
        card.remove("expires_at");
        if fresh["alternative"] != snapshot {
            return Err(changed());
        }
    } else if fresh != snapshot {
        return Err(changed());
    }
    if input.use_pantry
        && snapshot["basket"]["items"]
            .as_array()
            .is_some_and(Vec::is_empty)
    {
        tx.commit().await.map_err(db)?;
        return Ok(finish(
            Json(
                json!({"status":"NO_PURCHASE_REQUIRED","historical":true,"total_fils":0,
 "pantry":snapshot["pantry"]}),
            )
            .into_response(),
            Uuid::new_v4().to_string(),
        ));
    }
    let optional = input
        .optional_product_id
        .as_deref()
        .map(parse_id)
        .transpose()?;
    let grouped = sqlx::query_scalar::<_, String>(include_str!("shopping.sql"))
        .bind(raw)
        .bind(optional)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(changed)?;
    let basket = &snapshot["basket"];
    let count = basket["items"]
        .as_array()
        .ok_or(Failure::Unavailable)?
        .len();
    let mut document = json!({"historical":true,"currency":"KWD","budget_fils":input.budget_fils,
 "total_fils":basket["total_fils"],"remaining_fils":basket["remaining_fils"],"item_count":count,
 "requirements":snapshot["requirements"],"stores":decode(&grouped)?,
 "coverage":snapshot["kind"].as_str().unwrap_or("FULL"),
 "uncovered_meal_occasions":snapshot["uncovered_meal_occasions"],"optional_reductions":snapshot["optional_reductions"]});
    if input.use_pantry {
        document["pantry_mode"] = snapshot["pantry"]["mode"].clone()
    }
    let id=sqlx::query_scalar::<_,Uuid>("INSERT INTO household.shopping_lists(household_id,author_id,plan_id,revision,job_id,document)
 VALUES($1,$2,$3,$4,$5,$6::text::jsonb) RETURNING id").bind(h).bind(actor).bind(pid).bind(rev).bind(jid)
 .bind(document.to_string()).fetch_one(&mut *tx).await.map_err(|e|match e.as_database_error().and_then(|d|d.code()).as_deref(){
 Some("23505"|"40001")=>changed(),_=>Failure::Unavailable})?;
    show(tx, h, actor, id).await
}

async fn consistent(state: &AppState, user: &Registered, h: Uuid) -> Result<Tx, Failure> {
    let actor = user.account_id();
    let mut tx = state.db.begin().await.map_err(db)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    sk_identity::resolve(&mut tx, user.credential())
        .await
        .map_err(service::map_error)?
        .filter(|p| p.account_id == actor)
        .ok_or(Failure::Denied)?;
    let role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM household.memberships WHERE household_id=$1 AND user_id=$2 FOR SHARE",
    )
    .bind(h)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(absent)?;
    if !matches!(role.as_str(), "OWNER" | "EDITOR") {
        return Err(Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"));
    }
    Ok(tx)
}
