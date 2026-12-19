//! A write creates and seals an entire version atomically.
use super::*;
use serde::Serialize;
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    title: String,
    language: String,
    description: Option<String>,
    visibility: String,
    household_id: String,
    meal_type_ids: Vec<String>,
    #[serde(default)]
    cuisine_ids: Vec<String>,
    methods: Vec<Method>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Method {
    name: String,
    base_servings: String,
    required_equipment_ids: Vec<String>,
    optional_equipment_ids: Vec<String>,
    no_appliance_method: bool,
    preparation_minutes: i32,
    cooking_minutes: i32,
    ingredients: Vec<Line>,
    steps: Vec<Step>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Line {
    ingredient_id: String,
    unit_id: String,
    quantity: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Step {
    order: i32,
    instruction: String,
    duration_seconds: Option<i32>,
    equipment_id: Option<String>,
}

fn decimal(s: &str) -> bool {
    let digits = |v: &str| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
    let (w, f) = s.split_once('.').map_or((s, None), |(w, f)| (w, Some(f)));
    digits(w)
        && w.len() <= 12
        && f.is_none_or(|v| v.len() <= 6 && digits(v))
        && s.bytes().any(|c| c != b'0' && c != b'.')
}
impl Draft {
    fn validate(&self) -> Result<(), Failure> {
        if !matches!(self.visibility.as_str(), "FAMILY" | "PRIVATE")
            || !matches!(self.language.as_str(), "en" | "ar-KW")
            || self.title.trim().is_empty()
            || self.title.len() > 512
            || self.description.as_ref().is_some_and(|s| s.len() > 4096)
            || !(1..=8).contains(&self.methods.len())
            || self.meal_type_ids.is_empty()
            || self.meal_type_ids.len() + self.cuisine_ids.len() > 32
        {
            return Err(Failure::Invalid);
        }
        for m in &self.methods {
            if !decimal(&m.base_servings)
                || m.name.trim().is_empty()
                || m.name.len() > 256
                || !(1..=256).contains(&m.ingredients.len())
                || !(1..=200).contains(&m.steps.len())
                || m.required_equipment_ids.len() + m.optional_equipment_ids.len() > 64
                || m.ingredients.iter().any(|l| !decimal(&l.quantity))
                || m.steps
                    .iter()
                    .any(|s| s.instruction.trim().is_empty() || s.instruction.len() > 2048)
            {
                return Err(Failure::Invalid);
            }
        }
        Ok(())
    }
}
fn input_error(e: sqlx::Error) -> Failure {
    if e.as_database_error()
        .and_then(|v| v.code())
        .is_some_and(|c| c.starts_with("22") || c.starts_with("23"))
    {
        Failure::Invalid
    } else {
        Failure::Unavailable
    }
}
pub(super) async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    headers: HeaderMap,
    payload: Result<Json<Draft>, JsonRejection>,
) -> Result<Response, Failure> {
    save(&state.db, &user, None, &headers, body(payload)?).await
}
pub(super) async fn append(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: One,
    headers: HeaderMap,
    payload: Result<Json<Draft>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    save(&state.db, &user, Some(id(&raw)?), &headers, body(payload)?).await
}
async fn save(
    pool: &PgPool,
    user: &Registered,
    recipe: Option<Uuid>,
    headers: &HeaderMap,
    draft: Draft,
) -> Result<Response, Failure> {
    draft.validate()?;
    let h = id(&draft.household_id)?;
    let actor = user.account_id();
    let key = single(headers, "idempotency-key")?.ok_or_else(bad)?;
    if !(16..=128).contains(&key.len()) || key.trim().is_empty() {
        return Err(bad());
    }
    let expected = single(headers, "if-match")?;
    if recipe.is_some() && expected.is_none() {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_REQUIRED,
            "PRECONDITION_REQUIRED",
        ));
    }
    let data = serde_json::to_string(&draft).map_err(|_| Failure::Invalid)?;
    let fingerprint = json!([recipe.map(|x| x.to_string()), expected, data]).to_string();
    let mut tx = open(pool, user, h).await?;
    // Serialise the same actor/key across households too.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,0))")
        .bind(format!("{actor}/{key}"))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    let prior = sqlx::query_as::<_, (Uuid, bool)>(
        "SELECT version_id,input_hash=sha256(convert_to($3::text,'UTF8'))
 FROM food.recipe_requests WHERE actor_id=$1 AND key_hash=sha256(convert_to($2::text,'UTF8'))",
    )
    .bind(actor)
    .bind(key)
    .bind(&fingerprint)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let v = match prior {
        Some((_, false)) => return Err(conflict()),
        Some((v, true)) => v,
        None => {
            let r = if let Some(r) = recipe {
                let current = sqlx::query_as::<_, (Uuid, bool)>(
                    "SELECT coalesce(c.access_tag,s.version_id),
 EXISTS(SELECT FROM food.recipe_reviews WHERE id=c.review_id AND state='PENDING')
 FROM food.recipe_cards c JOIN food.v_recipe_summaries s ON s.id=c.id
 WHERE c.id=$1 AND c.household_id=$2 AND c.visibility=$3 AND (c.source='COMMUNITY' OR (c.source='ADAPTED' AND c.visibility='PRIVATE'))
 AND c.visibility IN ('FAMILY','PRIVATE') AND food.recipe_visible(c,$4) FOR UPDATE OF c",
                )
                .bind(r)
                .bind(h)
                .bind(&draft.visibility)
                .bind(actor)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(absent)?;
                if expected != Some(etag(current.0).as_str()) {
                    return Err(Failure::Household(
                        StatusCode::PRECONDITION_FAILED,
                        "PRECONDITION_FAILED",
                    ));
                }
                if current.1 {
                    return Err(Failure::Household(
                        StatusCode::CONFLICT,
                        "RECIPE_STATE_CONFLICT",
                    ));
                }
                r
            } else {
                sqlx::query_scalar::<_, Uuid>(
                    "INSERT INTO food.recipe_cards(creator_id,household_id,visibility,source)
 VALUES($1,$2,$3,'COMMUNITY') RETURNING id",
                )
                .bind(actor)
                .bind(h)
                .bind(&draft.visibility)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?
            };
            let v = sqlx::query_scalar::<_, Uuid>("SELECT food.append_recipe($1,$2::text::jsonb)")
                .bind(r)
                .bind(&data)
                .fetch_one(&mut *tx)
                .await
                .map_err(input_error)?;
            sqlx::query(
                "INSERT INTO food.recipe_requests(actor_id,key_hash,input_hash,version_id)
 VALUES($1,sha256(convert_to($2::text,'UTF8')),sha256(convert_to($3::text,'UTF8')),$4)",
            )
            .bind(actor)
            .bind(key)
            .bind(fingerprint)
            .bind(v)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            v
        }
    };
    let result=sqlx::query_scalar::<_,String>("SELECT CASE WHEN $3 THEN food.recipe_document(v.id) ELSE
 jsonb_build_object('id',c.id,'title',v.title,'visibility',c.visibility,'source',c.source,'version_id',v.id,'lifecycle_status','SEALED') END::text
 FROM food.recipe_versions v JOIN food.recipe_cards c ON c.id=v.recipe_id
 WHERE v.id=$1 AND c.household_id=$2 AND c.visibility=$4 AND food.recipe_version_visible(c,v,$5)")
 .bind(v).bind(h).bind(recipe.is_some()).bind(&draft.visibility).bind(actor).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(absent)?;
    let response = tagged(decode(&result)?, v, true)?;
    tx.commit().await.map_err(db)?;
    Ok(response)
}
