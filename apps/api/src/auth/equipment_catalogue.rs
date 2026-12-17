//! Public active equipment labels and capability codes.
use super::*;
use axum::{
    extract::{
        Path, Query,
        rejection::{PathRejection, QueryRejection},
    },
    http::HeaderMap,
    routing::get,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use serde_json::Value;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    limit: Option<i32>,
    cursor: Option<String>,
    q: Option<String>,
}
type Item = (Uuid, String, String, Vec<String>, String);
pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/equipment", get(list))
        .route("/api/v1/equipment/{equipment_id}", get(detail))
}
fn bad() -> Failure {
    Failure::Household(StatusCode::BAD_REQUEST, "INVALID_REQUEST")
}
fn arabic(h: &HeaderMap) -> bool {
    h.get(header::ACCEPT_LANGUAGE)
        .and_then(|s| s.to_str().ok())
        .is_some_and(|v| {
            v.split([',', ';', '-'])
                .next()
                .is_some_and(|s| s.trim().eq_ignore_ascii_case("ar"))
        })
}
fn project(r: &Item) -> Value {
    json!({"id":r.0.to_string(),"code":r.1,"name":r.2,"capabilities":r.3,"etag":format!(r#""eqc.{}""#,r.4)})
}
fn localized(mut out: Response) -> Response {
    out.headers_mut().insert(
        header::VARY,
        header::HeaderValue::from_static("Accept-Language"),
    );
    finish(out, Uuid::new_v4().to_string())
}
async fn items(
    pool: &sqlx::PgPool,
    ar: bool,
    id: Option<Uuid>,
    after: Uuid,
    q: &str,
    limit: i64,
) -> Result<Vec<Item>, Failure> {
    sqlx::query_as::<_,Item>("SELECT id,code,CASE WHEN $1 THEN name_ar ELSE name_en END,capabilities,
 encode(sha256(convert_to(jsonb_build_array(id,code,name_ar,name_en,capabilities,$1::boolean)::text,'UTF8')),'hex')
 FROM food.equipment WHERE active AND ($2::uuid IS NULL OR id=$2) AND id>$3
 AND strpos(grocery.normalize_name(name_ar||' '||name_en||' '||code),grocery.normalize_name($4))>0
 ORDER BY id LIMIT $5").bind(ar).bind(id).bind(after).bind(q).bind(limit).fetch_all(pool).await.map_err(|_|Failure::Unavailable)
}
async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
    page: Result<Query<Page>, QueryRejection>,
) -> Result<Response, Failure> {
    let Query(p) = page.map_err(|_| bad())?;
    let limit = p.limit.unwrap_or(20);
    let q = p.q.unwrap_or_default();
    if !(1..=100).contains(&limit) || q.chars().count() > 100 || q.chars().any(char::is_control) {
        return Err(bad());
    }
    let after = match p.cursor {
        None => Uuid::nil(),
        Some(s) => {
            if s.len() > 80 {
                return Err(bad());
            }
            let bytes = B64.decode(s).map_err(|_| bad())?;
            let raw = std::str::from_utf8(&bytes).map_err(|_| bad())?;
            Uuid::parse_str(raw.strip_prefix("eq1:").ok_or_else(bad)?).map_err(|_| bad())?
        }
    };
    let rows = items(
        &state.db,
        arabic(&headers),
        None,
        after,
        q.trim(),
        i64::from(limit) + 1,
    )
    .await?;
    let size = limit as usize;
    let next = (rows.len() > size).then(|| B64.encode(format!("eq1:{}", rows[size - 1].0)));
    let items: Vec<_> = rows.iter().take(size).map(project).collect();
    Ok(localized(
        Json(json!({"items":items,"next_cursor":next})).into_response(),
    ))
}
async fn detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let id = Uuid::parse_str(&raw).map_err(|_| bad())?;
    let row = items(&state.db, arabic(&headers), Some(id), Uuid::nil(), "", 1)
        .await?
        .pop()
        .ok_or(Failure::Household(
            StatusCode::NOT_FOUND,
            "EQUIPMENT_NOT_FOUND",
        ))?;
    let mut out = Json(project(&row)).into_response();
    out.headers_mut().insert(
        header::ETAG,
        format!(r#""eqc.{}""#, row.4)
            .parse()
            .map_err(|_| Failure::Unavailable)?,
    );
    Ok(localized(out))
}
