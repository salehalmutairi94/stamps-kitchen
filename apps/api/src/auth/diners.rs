//! Diner profiles are scoped to one household, independently of login membership.
use super::{guard::Registered, *};
use axum::{
    extract::{
        Path, Query,
        rejection::{PathRejection, QueryRejection},
    },
    http::HeaderMap,
    routing::{get, put},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};

pub(in crate::auth) mod basket;
mod cooking;
mod equipment;
mod food_waste;
mod monthly_spending;
mod nutrition_coverage;
mod pantry;
mod recipes;
mod restrictions;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .merge(restrictions::routes())
        .merge(equipment::routes())
        .merge(recipes::routes())
        .merge(basket::routes())
        .merge(basket::preview::routes())
        .merge(basket::planner::routes())
        .merge(pantry::routes())
        .merge(basket::market_coverage::routes())
        .merge(basket::price_reports::routes())
        .merge(nutrition_coverage::routes())
        .merge(cooking::routes())
        .merge(monthly_spending::routes())
        .merge(food_waste::routes())
        .route("/api/v1/households/{id}/diners", get(list).post(create))
        .route(
            "/api/v1/households/{id}/diners/{diner_id}",
            put(replace).delete(remove),
        )
}

type Tx = Transaction<'static, Postgres>;
type Row = (Uuid, Option<String>, String, Option<String>, i64);
type ItemPath = Result<Path<(String, String)>, PathRejection>;
fn bad() -> Failure {
    Failure::Household(StatusCode::BAD_REQUEST, "INVALID_REQUEST")
}
fn missing() -> Failure {
    Failure::Household(StatusCode::NOT_FOUND, "DINER_NOT_FOUND")
}
fn conflict() -> Failure {
    Failure::Household(StatusCode::CONFLICT, "IDEMPOTENCY_CONFLICT")
}
fn db(_: sqlx::Error) -> Failure {
    Failure::Unavailable
}
fn single<'a>(h: &'a HeaderMap, k: &str) -> Result<Option<&'a str>, Failure> {
    let mut it = h.get_all(k).iter();
    let first = it.next();
    if it.next().is_some() {
        return Err(bad());
    }
    first.map(|v| v.to_str().map_err(|_| bad())).transpose()
}

// Explicit null is not a string. Absent properties stay absent.
fn optional<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    age_group: String,
    #[serde(default, deserialize_with = "optional")]
    nickname: Option<String>,
    #[serde(default, deserialize_with = "optional")]
    portion_factor: Option<String>,
}
impl Input {
    fn checked(mut self) -> Result<Self, Failure> {
        if !matches!(
            self.age_group.as_str(),
            "ADULT" | "CHILD" | "INFANT" | "UNSPECIFIED"
        ) {
            return Err(Failure::Invalid);
        }
        if let Some(n) = self.nickname.as_mut() {
            if n.trim().is_empty()
                || n.chars().any(char::is_control)
                || n.trim().chars().count() > 80
            {
                return Err(Failure::Invalid);
            }
            *n = n.trim().to_owned();
        }
        if let Some(p) = self.portion_factor.as_mut() {
            let (w, f) = match p.split_once('.') {
                Some((w, f)) if !f.is_empty() && f.len() <= 6 => (w, f),
                Some(_) => return Err(Failure::Invalid),
                None => (p.as_str(), ""),
            };
            let digits = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
            if w.is_empty() || !digits(w) || !digits(f) {
                return Err(Failure::Invalid);
            }
            let whole = w.trim_start_matches('0');
            let frac = f.trim_end_matches('0');
            if whole.len() > 6 || (whole.is_empty() && frac.is_empty()) {
                return Err(Failure::Invalid);
            }
            let whole = if whole.is_empty() { "0" } else { whole };
            *p = if frac.is_empty() {
                whole.to_owned()
            } else {
                format!("{whole}.{frac}")
            };
        }
        Ok(self)
    }
}

async fn open(pool: &PgPool, user: &Registered, h: Uuid) -> Result<Tx, Failure> {
    let mut tx = pool.begin().await.map_err(db)?;
    let actor = user.account_id();
    let principal = sk_identity::resolve(&mut tx, user.credential())
        .await
        .map_err(service::map_error)?
        .ok_or(Failure::Denied)?;
    sqlx::query("SELECT id FROM identity.accounts WHERE id=$1 FOR SHARE")
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(Failure::Denied)?;
    sqlx::query("SELECT id FROM identity.sessions WHERE id=$1 AND account_id=$2 FOR SHARE")
        .bind(principal.session_id)
        .bind(actor)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(Failure::Denied)?;
    // Serialize changes with household membership and idempotent creation.
    sqlx::query("SELECT h.id FROM household.households h JOIN household.memberships m ON h.id=m.household_id
 WHERE h.id=$1 AND m.user_id=$2 FOR UPDATE OF h")
 .bind(h).bind(actor).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(missing)?;
    let role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM household.memberships WHERE household_id=$1 AND user_id=$2 FOR SHARE",
    )
    .bind(h)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?
    .ok_or_else(missing)?;
    sk_identity::resolve(&mut tx, user.credential())
        .await
        .map_err(service::map_error)?
        .filter(|p| p.account_id == actor && p.session_id == principal.session_id)
        .ok_or(Failure::Denied)?;
    if !matches!(role.as_str(), "OWNER" | "EDITOR") {
        return Err(Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"));
    }
    Ok(tx)
}

fn tag(id: Uuid, revision: i64) -> String {
    format!(r#""dn1.{id}.{revision}""#)
}
fn project(r: &Row) -> Value {
    let mut v = json!({"id":r.0.to_string(),"age_group":r.2,"etag":tag(r.0,r.4)});
    if let Some(n) = &r.1 {
        v["nickname"] = json!(n)
    }
    if let Some(f) = &r.3 {
        v["portion_factor"] = json!(f)
    }
    v
}
fn render(h: Uuid, r: &Row, created: bool) -> Result<Response, Failure> {
    let mut out = Json(project(r)).into_response();
    out.headers_mut().insert(
        header::ETAG,
        tag(r.0, r.4).parse().map_err(|_| Failure::Unavailable)?,
    );
    if created {
        *out.status_mut() = StatusCode::CREATED;
        out.headers_mut().insert(
            header::LOCATION,
            format!("/api/v1/households/{h}/diners/{}", r.0)
                .parse()
                .map_err(|_| Failure::Unavailable)?,
        );
    }
    Ok(finish(out, Uuid::new_v4().to_string()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    limit: Option<i32>,
    cursor: Option<String>,
}
async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    query: Result<Query<Page>, QueryRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let h = Uuid::parse_str(&raw).map_err(|_| bad())?;
    let Query(page) = query.map_err(|_| bad())?;
    let limit = page.limit.unwrap_or(20);
    if !(1..=100).contains(&limit) {
        return Err(bad());
    }
    let prefix = format!("{}.{}.", user.account_id(), h);
    let after = match page.cursor {
        None => Uuid::nil(),
        Some(s) => {
            if s.len() != 147 {
                return Err(bad());
            }
            let data = B64.decode(s).map_err(|_| bad())?;
            let text = std::str::from_utf8(&data).map_err(|_| bad())?;
            Uuid::parse_str(text.strip_prefix(&prefix).ok_or_else(bad)?).map_err(|_| bad())?
        }
    };
    let mut tx = open(&state.db, &user, h).await?;
    let rows = sqlx::query_as::<_, Row>(
        "SELECT id,nickname,age_group,portion_factor::text,revision FROM household.diners
 WHERE household_id=$1 AND id>$2 ORDER BY id LIMIT $3",
    )
    .bind(h)
    .bind(after)
    .bind(i64::from(limit) + 1)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    tx.commit().await.map_err(db)?;
    let size = limit as usize;
    let next = (rows.len() > size).then(|| B64.encode(format!("{prefix}{}", rows[size - 1].0)));
    let items: Vec<_> = rows.iter().take(size).map(project).collect();
    Ok(finish(
        Json(json!({"items":items,"next_cursor":next})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}
async fn fetch(tx: &mut Tx, h: Uuid, id: Uuid) -> Result<Option<Row>, Failure> {
    sqlx::query_as::<_, Row>(
        "SELECT id,nickname,age_group,portion_factor::text,revision FROM household.diners
 WHERE household_id=$1 AND id=$2 FOR UPDATE",
    )
    .bind(h)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)
}
async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
    payload: Result<Json<Input>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let h = Uuid::parse_str(&raw).map_err(|_| bad())?;
    let key = single(&headers, "idempotency-key")?.ok_or_else(bad)?;
    if !(16..=128).contains(&key.len()) || key.trim().is_empty() {
        return Err(bad());
    }
    let data = body(payload)?.checked()?;
    let fingerprint = json!([data.nickname, data.age_group, data.portion_factor]).to_string();
    let mut tx = open(&state.db, &user, h).await?;
    let actor = user.account_id();
    sqlx::query("DELETE FROM household.diner_keys WHERE household_id=$1 AND created_at<=clock_timestamp()-interval '24 hours'")
 .bind(h).execute(&mut *tx).await.map_err(db)?;
    let prior=sqlx::query_as::<_,(Uuid,bool)>("SELECT diner_id,input_hash=sha256(convert_to($4::text,'UTF8'))
 FROM household.diner_keys WHERE household_id=$1 AND actor_id=$2 AND key_hash=sha256(convert_to($3::text,'UTF8'))")
 .bind(h).bind(actor).bind(key).bind(&fingerprint).fetch_optional(&mut *tx).await.map_err(db)?;
    let row = match prior {
        Some((id, true)) => fetch(&mut tx, h, id)
            .await?
            .filter(|r| r.4 == 1)
            .ok_or_else(conflict)?,
        Some((_, false)) => return Err(conflict()),
        None => {
            let r = sqlx::query_as::<_, Row>(
                "INSERT INTO household.diners(household_id,nickname,age_group,portion_factor)
 VALUES($1,$2,$3,$4::text::numeric) RETURNING id,nickname,age_group,portion_factor::text,revision",
            )
            .bind(h)
            .bind(data.nickname)
            .bind(data.age_group)
            .bind(data.portion_factor)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query("INSERT INTO household.diner_keys(household_id,actor_id,key_hash,input_hash,diner_id)
 VALUES($1,$2,sha256(convert_to($3::text,'UTF8')),sha256(convert_to($4::text,'UTF8')),$5)")
 .bind(h).bind(actor).bind(key).bind(fingerprint).bind(r.0).execute(&mut *tx).await.map_err(db)?;
            r
        }
    };
    let response = render(h, &row, true)?;
    tx.commit().await.map_err(db)?;
    Ok(response)
}

async fn matched(
    pool: &PgPool,
    user: &Registered,
    h: Uuid,
    id: Uuid,
    headers: &HeaderMap,
) -> Result<Tx, Failure> {
    let validator = single(headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    if validator == "*" || validator.contains(',') {
        return Err(bad());
    }
    let mut tx = open(pool, user, h).await?;
    let row = fetch(&mut tx, h, id).await?.ok_or_else(missing)?;
    if validator != tag(id, row.4) {
        return Err(Failure::Household(
            StatusCode::PRECONDITION_FAILED,
            "PRECONDITION_FAILED",
        ));
    }
    Ok(tx)
}
async fn replace(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ItemPath,
    headers: HeaderMap,
    payload: Result<Json<Input>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path((home, diner)) = path.map_err(|_| bad())?;
    let h = Uuid::parse_str(&home).map_err(|_| bad())?;
    let id = Uuid::parse_str(&diner).map_err(|_| bad())?;
    let data = body(payload)?.checked()?;
    let mut tx = matched(&state.db, &user, h, id, &headers).await?;
    let row = sqlx::query_as::<_, Row>(
        "UPDATE household.diners SET nickname=$3,age_group=$4,
 portion_factor=$5::text::numeric,revision=revision+1 WHERE household_id=$1 AND id=$2
 RETURNING id,nickname,age_group,portion_factor::text,revision",
    )
    .bind(h)
    .bind(id)
    .bind(data.nickname)
    .bind(data.age_group)
    .bind(data.portion_factor)
    .fetch_one(&mut *tx)
    .await
    .map_err(db)?;
    let response = render(h, &row, false)?;
    tx.commit().await.map_err(db)?;
    Ok(response)
}
async fn remove(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: ItemPath,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    let Path((home, diner)) = path.map_err(|_| bad())?;
    let h = Uuid::parse_str(&home).map_err(|_| bad())?;
    let id = Uuid::parse_str(&diner).map_err(|_| bad())?;
    let mut tx = matched(&state.db, &user, h, id, &headers).await?;
    sqlx::query("DELETE FROM household.diners WHERE household_id=$1 AND id=$2")
        .bind(h)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(
                e.as_database_error().and_then(|err| err.code()).as_deref(),
                Some("23001" | "23503")
            ) {
                Failure::Household(StatusCode::CONFLICT, "DINER_IN_USE")
            } else {
                Failure::Unavailable
            }
        })?;
    tx.commit().await.map_err(db)?;
    Ok(finish(
        StatusCode::NO_CONTENT.into_response(),
        Uuid::new_v4().to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_contract() {
        for raw in [
            "",
            "0",
            "0.000000",
            "-2",
            "1e3",
            "1.",
            ".5",
            "0.1234567",
            "1000000",
            "NaN",
        ] {
            let data: Input =
                serde_json::from_value(json!({"age_group":"ADULT","portion_factor":raw})).unwrap();
            assert!(data.checked().is_err());
        }
        for value in [Value::Null, json!(1.25)] {
            assert!(
                serde_json::from_value::<Input>(
                    json!({"age_group":"ADULT","portion_factor":value})
                )
                .is_err()
            );
        }
        let d: Input = serde_json::from_value(
            json!({"age_group":"UNSPECIFIED","portion_factor":"000.000001"}),
        )
        .unwrap();
        assert_eq!(
            d.checked()
                .unwrap_or_else(|_| panic!("valid factor rejected"))
                .portion_factor
                .as_deref(),
            Some("0.000001")
        );
    }
}
