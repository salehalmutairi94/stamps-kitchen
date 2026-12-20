use super::*;

pub(super) fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/v1/households/{id}/shopping-lists/{list_id}/substitutions",
        axum::routing::post(substitute),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Swap {
    version: i64,
    position: i32,
    offer_id: String,
    expected: Option<Value>,
    #[serde(default)]
    label_reviewed: bool,
}

async fn substitute(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ListPath,
    payload: Result<Json<Swap>, JsonRejection>,
) -> Result<Response, Failure> {
    let (h, id) = ids(path)?;
    let actor = user.account_id();
    let data = body(payload)?;
    let mut tx = consistent(&state, &user, h).await?;
    let (version,raw,request,original)=sqlx::query_as::<_,(i64,String,String,String)>(
 "SELECT l.version,l.document::text,r.request::text,r.snapshot::text FROM household.shopping_lists l
 JOIN household.plan_revisions r USING(household_id,author_id,plan_id,revision)
 WHERE l.household_id=$1 AND l.author_id=$2 AND l.id=$3 FOR UPDATE OF l")
 .bind(h).bind(actor).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    let started = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT FROM household.shopping_purchases WHERE list_id=$1)",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    if started || version != data.version {
        return Err(changed());
    }
    let input: InputPlan = serde_json::from_str(&request).map_err(|_| Failure::Unavailable)?;
    if input.allergy_declaration != "NONE_DECLARED" {
        return Err(changed());
    }
    let mut source = decode(&original)?;
    if plan(&mut tx, h, actor, &input, input.validate()?).await? != source {
        return Err(changed());
    }
    let mut doc = decode(&raw)?;
    let quote = reprice(&mut tx, h, &input, &doc, &data).await?;
    source["basket"] = quote;
    let optional = input
        .optional_product_id
        .as_deref()
        .map(parse_id)
        .transpose()?;
    let grouped = sqlx::query_scalar::<_, String>(include_str!("../shopping.sql"))
        .bind(source.to_string())
        .bind(optional)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(changed)?;
    let proposed = json!({"version":version,"position":data.position,"stores":decode(&grouped)?,
 "previous_fils":doc["total_fils"],"total_fils":source["basket"]["total_fils"],
 "remaining_fils":source["basket"]["remaining_fils"],"requires_label_review":true});
    let Some(expected) = data.expected else {
        tx.commit().await.map_err(db)?;
        return Ok(finish(
            Json(proposed).into_response(),
            Uuid::new_v4().to_string(),
        ));
    };
    if !data.label_reviewed {
        return Err(Failure::Invalid);
    }
    if expected != proposed {
        return Err(changed());
    }
    if doc.get("original_fils").is_none() {
        doc["original_fils"] = doc["total_fils"].clone()
    }
    for field in ["stores", "total_fils", "remaining_fils"] {
        doc[field] = proposed[field].clone()
    }
    sqlx::query(
        "UPDATE household.shopping_lists SET document=$1::text::jsonb,version=version+1,
 checked=array_remove(checked,$2) WHERE id=$3",
    )
    .bind(doc.to_string())
    .bind(data.position)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(db)?;
    show(tx, h, actor, id).await
}

// Pin every other offer. A split line cannot be treated as a full ingredient demand.
async fn reprice(
    tx: &mut Tx,
    h: Uuid,
    input: &InputPlan,
    doc: &Value,
    data: &Swap,
) -> Result<Value, Failure> {
    let offer = parse_id(&data.offer_id)?;
    let requirements = doc["requirements"].as_array().ok_or(Failure::Unavailable)?;
    let mut items = trips::items(doc).collect::<Vec<_>>();
    items.sort_by_key(|item| item["position"].as_i64());
    if items.len() != requirements.len() {
        return Err(changed());
    }
    let rows = sqlx::query_as::<_, Candidate>(OPTIONS)
        .bind(doc["requirements"].to_string())
        .bind(input.strategy == "SELECTED_STORES")
        .bind(h)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    if rows.len() > 1024 {
        return Err(changed());
    }
    let mut lines = Vec::new();
    let mut replaced = false;
    for (index, item) in items.iter().enumerate() {
        if item["line"] != index + 1 {
            return Err(changed());
        }
        let old = parse_id(item["offer_id"].as_str().ok_or(Failure::Unavailable)?)?;
        let wanted = if item["position"] == data.position {
            if item["kind"] != "RECIPE" || offer == old {
                return Err(Failure::Invalid);
            }
            replaced = true;
            offer
        } else {
            old
        };
        let &(_, store, offer_id, snapshot, packs, cost, min, fee, waiver, terms, product) = rows
            .iter()
            .find(|row| row.0 == index as i64 + 1 && row.2 == wanted)
            .ok_or_else(changed)?;
        lines.push(vec![Pick {
            store,
            offer: offer_id,
            snapshot,
            packs,
            cost,
            min,
            fee,
            waiver,
            terms,
            product,
        }]);
    }
    if !replaced {
        return Err(Failure::Invalid);
    }
    let result = solve(&lines, input.strategy == "SINGLE_STORE", input.budget_fils);
    if result["status"] != "OK" {
        return Err(changed());
    }
    Ok(result)
}
