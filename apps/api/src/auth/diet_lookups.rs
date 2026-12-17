//! Public bilingual labels only. Never join to household or diner data.
use super::*;
use axum::{
    extract::{Query, rejection::QueryRejection},
    http::HeaderMap,
    routing::get,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    limit: Option<i32>,
    cursor: Option<String>,
    q: Option<String>,
}
pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/allergens", get(allergens))
        .route("/api/v1/dietary-rules", get(rules))
}
type Params = Result<Query<Page>, QueryRejection>;
async fn allergens(
    State(state): State<AppState>,
    headers: HeaderMap,
    page: Params,
) -> Result<Response, Failure> {
    lookup(state, headers, page, "ALLERGEN").await
}
async fn rules(
    State(state): State<AppState>,
    headers: HeaderMap,
    page: Params,
) -> Result<Response, Failure> {
    lookup(state, headers, page, "DIETARY_RULE").await
}
fn bad() -> Failure {
    Failure::Household(StatusCode::BAD_REQUEST, "INVALID_REQUEST")
}
async fn lookup(
    state: AppState,
    headers: HeaderMap,
    page: Params,
    kind: &str,
) -> Result<Response, Failure> {
    let Query(p) = page.map_err(|_| bad())?;
    let limit = p.limit.unwrap_or(20);
    let q = p.q.unwrap_or_default();
    if !(1..=100).contains(&limit) || q.chars().count() > 100 || q.chars().any(char::is_control) {
        return Err(bad());
    }
    let arabic = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|s| s.to_str().ok())
        .is_some_and(|v| {
            v.split([',', ';', '-'])
                .next()
                .is_some_and(|s| s.trim().eq_ignore_ascii_case("ar"))
        });
    let prefix = format!("{kind}:");
    let after = match p.cursor {
        None => Uuid::nil(),
        Some(s) => {
            if s.len() > 80 {
                return Err(bad());
            }
            let bytes = B64.decode(s).map_err(|_| bad())?;
            let raw = std::str::from_utf8(&bytes).map_err(|_| bad())?;
            Uuid::parse_str(raw.strip_prefix(&prefix).ok_or_else(bad)?).map_err(|_| bad())?
        }
    };
    let rows = sqlx::query_as::<_, (Uuid, String, String)>(
        "SELECT id,code,CASE WHEN $1 THEN name_ar ELSE name_en END
 FROM food.restriction_targets WHERE kind=$2 AND id>$3
 AND strpos(grocery.normalize_name(name_ar||' '||name_en||' '||code),grocery.normalize_name($4))>0
 ORDER BY id LIMIT $5",
    )
    .bind(arabic)
    .bind(kind)
    .bind(after)
    .bind(q.trim())
    .bind(i64::from(limit) + 1)
    .fetch_all(&state.db)
    .await
    .map_err(|_| Failure::Unavailable)?;
    let size = limit as usize;
    let next = (rows.len() > size).then(|| B64.encode(format!("{prefix}{}", rows[size - 1].0)));
    let items: Vec<_> = rows
        .iter()
        .take(size)
        .map(|(id, code, name)| json!({"id":id.to_string(),"code":code,"name":name}))
        .collect();
    let mut out = Json(json!({"items":items,"next_cursor":next})).into_response();
    out.headers_mut().insert(
        header::VARY,
        header::HeaderValue::from_static("Accept-Language"),
    );
    Ok(finish(out, Uuid::new_v4().to_string()))
}
