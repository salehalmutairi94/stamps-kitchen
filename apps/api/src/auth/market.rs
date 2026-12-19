//! Public read models for the Kuwait market. The planner uses a stricter view.
use super::*;
use axum::{
    extract::{Query, rejection::QueryRejection},
    http::{HeaderMap, Uri},
    routing::get,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::Value;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/retailers", get(read))
        .route("/api/v1/stores", get(read))
        .route("/api/v1/stores/{store_id}", get(read))
        .route("/api/v1/products", get(read))
        .route("/api/v1/products/{product_id}", get(read))
        .route("/api/v1/offers", get(read))
        .route("/api/v1/offers/{offer_id}", get(read))
        .route("/api/v1/offers/{offer_id}/history", get(read))
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Filters {
    limit: Option<i32>,
    cursor: Option<String>,
    q: String,
    area: String,
    retailer_id: Option<String>,
    ingredient_id: Option<String>,
    store_id: Option<String>,
    item_type_id: Option<String>,
    category_id: Option<String>,
}
fn bad() -> Failure {
    Failure::Household(StatusCode::BAD_REQUEST, "INVALID_REQUEST")
}
fn missing() -> Failure {
    Failure::Household(StatusCode::NOT_FOUND, "MARKET_RECORD_NOT_FOUND")
}
fn uuid(value: &str) -> Result<Uuid, Failure> {
    Uuid::parse_str(value).map_err(|_| bad())
}
fn parse(value: Option<&str>) -> Result<Option<Uuid>, Failure> {
    value.map(uuid).transpose()
}
fn decode(s: &str) -> Result<Value, Failure> {
    serde_json::from_str(s).map_err(|_| Failure::Unavailable)
}
fn after(cursor: Option<&str>, prefix: &str) -> Result<Option<Uuid>, Failure> {
    let Some(c) = cursor else { return Ok(None) };
    if c.len() > 2048 {
        return Err(bad());
    }
    let bytes = B64.decode(c).map_err(|_| bad())?;
    let raw = std::str::from_utf8(&bytes).map_err(|_| bad())?;
    uuid(raw.strip_prefix(prefix).ok_or_else(bad)?).map(Some)
}
async fn read(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
    params: Result<Query<Filters>, QueryRejection>,
) -> Result<Response, Failure> {
    let Query(p) = params.map_err(|_| bad())?;
    let path = uri.path().strip_prefix("/api/v1/").ok_or_else(bad)?;
    let mut parts = path.split('/');
    let group = parts.next().ok_or_else(bad)?;
    let record = parse(parts.next())?;
    let kind = if parts.next() == Some("history") {
        "history"
    } else {
        group
    };
    let detail = record.is_some() && kind != "history";
    let n = p.limit.unwrap_or(20);
    let product_filter = p.ingredient_id.is_some()
        || p.store_id.is_some()
        || p.item_type_id.is_some()
        || p.category_id.is_some();
    let store_filter = p.retailer_id.is_some() || !p.area.is_empty();
    if !(1..=100).contains(&n)
        || (detail && uri.query().is_some())
        || (kind == "history" && !p.q.is_empty())
        || (product_filter && !matches!(kind, "offers" | "products"))
        || (store_filter && kind != "stores")
        || [&p.q, &p.area]
            .iter()
            .any(|s| s.chars().count() > 100 || s.chars().any(char::is_control))
    {
        return Err(bad());
    }
    let ar = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|s| {
            s.split([',', ';', '-'])
                .next()
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("ar"))
        });
    let ingredient = parse(p.ingredient_id.as_deref())?;
    let store = parse(p.store_id.as_deref())?;
    let item = parse(p.item_type_id.as_deref())?;
    let category = parse(p.category_id.as_deref())?;
    let retailer = parse(p.retailer_id.as_deref())?;
    let prefix = format!(
        "{}:",
        json!([
            path,
            p.q,
            p.area,
            p.ingredient_id,
            p.store_id,
            p.item_type_id,
            p.category_id,
            p.retailer_id
        ])
    );
    let anchor = after(p.cursor.as_deref(), &prefix)?;
    let rows = sqlx::query_as::<_, (Uuid, String, String)>(include_str!("market/page.sql"))
        .bind(kind)
        .bind(ar)
        .bind(record)
        .bind(anchor)
        .bind(&p.q)
        .bind(ingredient)
        .bind(store)
        .bind(item)
        .bind(category)
        .bind(retailer)
        .bind(&p.area)
        .bind(n + 1)
        .fetch_all(&state.db)
        .await
        .map_err(|_| Failure::Unavailable)?;
    let mut response = if detail {
        let (_, raw, hash) = rows.first().ok_or_else(missing)?;
        let mut out = Json(decode(raw)?).into_response();
        out.headers_mut().insert(
            header::ETAG,
            format!(r#""mk1.{hash}""#)
                .parse()
                .map_err(|_| Failure::Unavailable)?,
        );
        out
    } else {
        if kind == "history" && rows.is_empty() && anchor.is_none() {
            return Err(missing());
        }
        let count = n as usize;
        let next =
            (rows.len() > count).then(|| B64.encode(format!("{prefix}{}", rows[count - 1].0)));
        let items = rows
            .iter()
            .take(count)
            .map(|row| decode(&row.1))
            .collect::<Result<Vec<_>, _>>()?;
        Json(json!({"items":items,"next_cursor":next})).into_response()
    };
    response.headers_mut().insert(
        header::VARY,
        header::HeaderValue::from_static("Accept-Language"),
    );
    Ok(finish(response, Uuid::new_v4().to_string()))
}
