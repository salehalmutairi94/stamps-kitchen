//! HTTP transport for public measurement and nutrient lookup operations.
//! Nutrition calculation is intentionally unavailable until session auth exists.
use crate::{
    AppState,
    catalogue::{arabic, problem, success},
};
use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use sk_conversions::{ConversionError, ConversionRequest, convert};
use sk_grocery::Uuid;
use std::time::Duration;

// Bound database work and the body accepted by the conversion extractor.
const DEADLINE: Duration = Duration::from_secs(5);
const BODY_LIMIT: usize = 4096;

fn unavailable() -> Response {
    problem(
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
        "Measurement service temporarily unavailable.",
    )
}

fn invalid() -> Response {
    problem(
        StatusCode::UNPROCESSABLE_ENTITY,
        "INVALID_INPUT",
        "Invalid measurement or nutrient request.",
    )
}

// Reuse the established problem envelope; never return raw SQL or credentials.
fn conversion_failure(error: ConversionError) -> Response {
    match error {
        ConversionError::InvalidQuantity(_) | ConversionError::Arithmetic(_) => invalid(),
        ConversionError::ResourceNotFound => problem(
            StatusCode::NOT_FOUND,
            "RESOURCE_NOT_FOUND",
            "Ingredient or unit not found.",
        ),
        ConversionError::IncompatibleUnit => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "INCOMPATIBLE_UNIT",
            "Incompatible ingredient measurement unit.",
        ),
        ConversionError::RuleUnavailable => problem(
            StatusCode::UNPROCESSABLE_ENTITY,
            "CONVERSION_UNAVAILABLE",
            "No eligible directed conversion is available.",
        ),
        ConversionError::InvalidStoredData => {
            tracing::error!("Invalid stored measurement data");
            unavailable()
        }
        ConversionError::Database(_) => {
            tracing::error!("Measurement database operation failed");
            unavailable()
        }
    }
}

fn json_failure(status: StatusCode) -> Response {
    match status {
        StatusCode::PAYLOAD_TOO_LARGE => problem(
            status,
            "PAYLOAD_TOO_LARGE",
            "Request body exceeds the allowed size.",
        ),
        StatusCode::UNSUPPORTED_MEDIA_TYPE => problem(
            status,
            "UNSUPPORTED_MEDIA_TYPE",
            "Expected application/json.",
        ),
        StatusCode::BAD_REQUEST => problem(status, "INVALID_INPUT", "Malformed JSON request."),
        StatusCode::UNPROCESSABLE_ENTITY => invalid(),
        _ => problem(
            StatusCode::BAD_REQUEST,
            "INVALID_INPUT",
            "Request body could not be read.",
        ),
    }
}

async fn convert_units(
    State(state): State<AppState>,
    headers: HeaderMap,
    payload: Result<Json<ConversionRequest>, JsonRejection>,
) -> Response {
    let request = match payload {
        Ok(Json(request)) => request,
        Err(error) => return json_failure(error.status()),
    };
    // One existing service call resolves exact units and the selected rule.
    let result = tokio::time::timeout(DEADLINE, async {
        let mut connection = state
            .db
            .acquire()
            .await
            .map_err(ConversionError::Database)?;
        convert(&mut connection, &request).await
    })
    .await;
    match result {
        Ok(Ok(value)) => success(value, arabic(&headers)),
        Ok(Err(error)) => conversion_failure(error),
        Err(_) => unavailable(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookupParams {
    limit: Option<u16>,
    cursor: Option<String>,
    q: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    resource: String,
    q: String,
    arabic: bool,
    after: String,
}

// Public lookup cursors are unsigned positions, never authorization tokens.
fn encode_cursor(q: &str, arabic: bool, after: &str) -> Result<String, serde_json::Error> {
    let cursor = Cursor {
        resource: "nutrients-v1".to_owned(),
        q: q.to_owned(),
        arabic,
        after: after.to_owned(),
    };
    serde_json::to_vec(&cursor).map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
}

fn decode_cursor(value: &str, q: &str, arabic: bool) -> Option<String> {
    if value.len() > 2048 {
        return None;
    }
    let bytes = URL_SAFE_NO_PAD.decode(value).ok()?;
    let cursor: Cursor = serde_json::from_slice(&bytes).ok()?;
    if cursor.resource != "nutrients-v1"
        || cursor.q != q
        || cursor.arabic != arabic
        || cursor.after.is_empty()
        || cursor.after.len() > 64
        || !cursor
            .after
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    {
        return None;
    }
    Some(cursor.after)
}

#[derive(Serialize)]
struct LookupItem {
    id: Uuid,
    code: String,
    name: String,
}

#[derive(Serialize)]
struct LookupPage {
    items: Vec<LookupItem>,
    next_cursor: Option<String>,
}

async fn list_nutrients(
    State(state): State<AppState>,
    headers: HeaderMap,
    params: Result<Query<LookupParams>, QueryRejection>,
) -> Response {
    let Ok(Query(params)) = params else {
        return invalid();
    };
    let is_arabic = arabic(&headers);
    let limit = params.limit.unwrap_or(20);
    let q = params.q.unwrap_or_default().trim().to_owned();
    if !(1..=100).contains(&limit) || q.len() > 256 || q.chars().any(char::is_control) {
        return invalid();
    }
    let after = match params.cursor {
        None => String::new(),
        Some(cursor) => match decode_cursor(&cursor, &q, is_arabic) {
            Some(after) => after,
            None => return invalid(),
        },
    };
    // Bind every value; literal substring search avoids treating % and _ as wildcards.
    // Filter out inactive canonical units as well as inactive nutrient definitions.
    let query = sqlx::query_as::<_, (Uuid, String, String)>(
        r#"
        SELECT n.id, n.code, CASE WHEN $1 THEN n.name_ar ELSE n.name_en END AS name
        FROM nutrition.nutrients n
        JOIN food.units u ON u.id=n.canonical_unit_id AND u.active
        WHERE n.active AND n.code > $3
          AND ($2 = '' OR strpos(lower(n.code), lower($2)) > 0
            OR strpos(lower(n.name_en), lower($2)) > 0
            OR strpos(lower(n.name_ar), lower($2)) > 0)
        ORDER BY n.code LIMIT $4
        "#,
    )
    .bind(is_arabic)
    .bind(&q)
    .bind(&after)
    .bind(i64::from(limit) + 1);
    let result = tokio::time::timeout(DEADLINE, query.fetch_all(&state.db)).await;
    let mut rows = match result {
        Ok(Ok(rows)) => rows,
        _ => return unavailable(),
    };
    let has_more = rows.len() > usize::from(limit);
    rows.truncate(usize::from(limit));
    let next_cursor = if has_more {
        let Some(last) = rows.last() else {
            return unavailable();
        };
        match encode_cursor(&q, is_arabic, &last.1) {
            Ok(cursor) => Some(cursor),
            Err(_) => return unavailable(),
        }
    } else {
        None
    };
    let items = rows
        .into_iter()
        .map(|(id, code, name)| LookupItem { id, code, name })
        .collect();
    success(LookupPage { items, next_cursor }, is_arabic)
}

// No authentication has been implemented yet. Do not inspect or trust bearer tokens,
// parse the body, access the database, or call the nutrition service on this route.
async fn nutrition_disabled() -> Response {
    problem(
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
        "Nutrition calculation is not enabled yet.",
    )
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/units/convert",
            post(convert_units).layer(DefaultBodyLimit::max(BODY_LIMIT)),
        )
        .route("/api/v1/nutrients", get(list_nutrients))
        .route("/api/v1/nutrition/calculate", post(nutrition_disabled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nutrient_cursor_is_bound_to_filters() {
        let cursor = encode_cursor("vitamin", true, "VITAMIN_B1").unwrap();
        assert_eq!(
            decode_cursor(&cursor, "vitamin", true).as_deref(),
            Some("VITAMIN_B1")
        );
        assert!(decode_cursor(&cursor, "vitamin", false).is_none());
        assert!(decode_cursor(&cursor, "iron", true).is_none());
    }

    #[test]
    fn malformed_cursor_is_rejected() {
        assert!(decode_cursor("!", "", false).is_none());
        assert!(decode_cursor(&"A".repeat(2049), "", false).is_none());
        let invalid = encode_cursor("", false, "not-a-code").unwrap();
        assert!(decode_cursor(&invalid, "", false).is_none());
    }

    #[test]
    fn errors_have_stable_statuses() {
        assert_eq!(
            conversion_failure(ConversionError::ResourceNotFound).status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            conversion_failure(ConversionError::RuleUnavailable).status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            conversion_failure(ConversionError::InvalidStoredData).status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            json_failure(StatusCode::PAYLOAD_TOO_LARGE).status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }

    #[tokio::test]
    async fn nutrition_is_disabled_without_authentication() {
        assert_eq!(
            nutrition_disabled().await.status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
    }
}
