//! Reuse the diner transaction and planner permissions for the entire set.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Set {
    preferences: Vec<Preference>,
    restrictions: Vec<Rule>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preference {
    kind: String,
    ingredient_id: String,
    #[serde(default, deserialize_with = "optional")]
    diner_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    kind: String,
    #[serde(default, deserialize_with = "optional")]
    diner_id: Option<String>,
    #[serde(default, deserialize_with = "optional")]
    target_id: Option<String>,
    #[serde(default, deserialize_with = "optional")]
    custom_text: Option<String>,
}
struct Entry {
    kind: String,
    diner: Option<Uuid>,
    ingredient: Option<Uuid>,
    target: Option<Uuid>,
    text: Option<String>,
}
fn uuid(v: &str) -> Result<Uuid, Failure> {
    Uuid::parse_str(v).map_err(|_| Failure::Invalid)
}
fn entries(input: Set) -> Result<Vec<Entry>, Failure> {
    let mut rows = Vec::new();
    for p in input.preferences {
        if !matches!(p.kind.as_str(), "LIKE" | "AVOID") {
            return Err(Failure::Invalid);
        }
        rows.push(Entry {
            kind: p.kind,
            diner: p.diner_id.as_deref().map(uuid).transpose()?,
            ingredient: Some(uuid(&p.ingredient_id)?),
            target: None,
            text: None,
        });
    }
    for rule in input.restrictions {
        let mut e = Entry {
            kind: rule.kind,
            diner: rule.diner_id.as_deref().map(uuid).transpose()?,
            ingredient: None,
            target: None,
            text: None,
        };
        match (e.kind.as_str(), rule.target_id, rule.custom_text) {
            ("INGREDIENT", Some(s), None) => e.ingredient = Some(uuid(&s)?),
            ("ALLERGEN" | "DIETARY_RULE", Some(s), None) => e.target = Some(uuid(&s)?),
            ("CUSTOM", None, Some(s))
                if !s.trim().is_empty()
                    && s.trim().chars().count() <= 200
                    && !s.chars().any(char::is_control) =>
            {
                e.text = Some(s.trim().to_owned())
            }
            _ => return Err(Failure::Invalid),
        }
        rows.push(e);
    }
    Ok(rows)
}
pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/api/v1/households/{id}/restrictions", get(read).put(save))
}
fn etag(h: Uuid, v: i64) -> String {
    format!(r#""diet1.{h}.{v}""#)
}
async fn version(tx: &mut Tx, h: Uuid) -> Result<i64, Failure> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT revision FROM household.restriction_versions WHERE household_id=$1",
    )
    .bind(h)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    .unwrap_or(0))
}
async fn render_set(mut tx: Tx, h: Uuid, v: i64) -> Result<Response, Failure> {
    let rows=sqlx::query_as::<_,(String,Option<Uuid>,Option<Uuid>,Option<Uuid>,Option<String>)>(
 "SELECT kind,diner_id,ingredient_id,target_id,custom_text FROM household.diet_entries WHERE household_id=$1 ORDER BY ordinal_no")
 .bind(h).fetch_all(&mut *tx).await.map_err(db)?;
    let mut preferences = Vec::new();
    let mut restrictions = Vec::new();
    for (kind, diner, ingredient, target, text) in rows {
        let mut item = json!({"kind":kind});
        if let Some(id) = diner {
            item["diner_id"] = json!(id.to_string())
        }
        if matches!(kind.as_str(), "LIKE" | "AVOID") {
            item["ingredient_id"] = json!(ingredient.ok_or(Failure::Unavailable)?.to_string());
            preferences.push(item);
        } else {
            if let Some(id) = ingredient.or(target) {
                item["target_id"] = json!(id.to_string())
            }
            if let Some(s) = text {
                item["custom_text"] = json!(s)
            }
            restrictions.push(item);
        }
    }
    let mut out =
        Json(json!({"preferences":preferences,"restrictions":restrictions})).into_response();
    out.headers_mut().insert(
        header::ETAG,
        etag(h, v).parse().map_err(|_| Failure::Unavailable)?,
    );
    tx.commit().await.map_err(db)?;
    Ok(finish(out, Uuid::new_v4().to_string()))
}
async fn read(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let h = uuid(&raw)?;
    let mut tx = open(&state.db, &user, h).await?;
    let v = version(&mut tx, h).await?;
    render_set(tx, h, v).await
}
fn write_error(error: sqlx::Error) -> Failure {
    match error.as_database_error().and_then(|e| e.code()).as_deref() {
        Some("23503" | "23505" | "23514") => Failure::Invalid,
        _ => Failure::Unavailable,
    }
}
async fn save(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
    payload: Result<Json<Set>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let h = uuid(&raw)?;
    let validator = single(&headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    if validator == "*" || validator.contains(',') {
        return Err(bad());
    }
    let rows = entries(body(payload)?)?;
    let mut tx = open(&state.db, &user, h).await?;
    let v = version(&mut tx, h).await?;
    if validator != etag(h, v) {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_FAILED,
            "PRECONDITION_FAILED",
        ));
    }
    let new = sqlx::query_scalar::<_, i64>(
        "INSERT INTO household.restriction_versions AS t(household_id,revision) VALUES ($1,1)
 ON CONFLICT(household_id) DO UPDATE SET revision=t.revision+1 RETURNING revision",
    )
    .bind(h)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    sqlx::query("DELETE FROM household.diet_entries WHERE household_id=$1")
        .bind(h)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    for (index, e) in rows.into_iter().enumerate() {
        let inserted=sqlx::query("INSERT INTO household.diet_entries(household_id,ordinal_no,diner_id,kind,ingredient_id,target_id,custom_text)
 SELECT $1,$2,$3,$4,$5,$6,$7 WHERE $5::uuid IS NULL OR EXISTS(SELECT FROM food.v_active_ingredients WHERE id=$5)")
 .bind(h).bind(index as i32).bind(e.diner).bind(e.kind).bind(e.ingredient).bind(e.target).bind(e.text)
 .execute(&mut *tx).await.map_err(write_error)?;
        if inserted.rows_affected() != 1 {
            return Err(Failure::Invalid);
        }
    }
    render_set(tx, h, new).await
}
