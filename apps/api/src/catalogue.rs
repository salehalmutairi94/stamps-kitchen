use crate::AppState;
use axum::{
    Json, Router,
    extract::{
        Path, Query, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sk_grocery::{CatalogueError, Search, Uuid};

// Query parameters for the approved public catalogue endpoints.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListParams {
    limit: Option<u16>,
    cursor: Option<String>,
    q: Option<String>,
    parent_id: Option<Uuid>,
    category_id: Option<Uuid>,
}

// A stable error response; never expose raw database errors to customers.
#[derive(Serialize)]
struct Problem {
    #[serde(rename = "type")]
    kind: &'static str,
    title: &'static str,
    status: u16,
    code: &'static str,
    detail: &'static str,
    request_id: Uuid,
}

pub(super) fn problem(status: StatusCode, code: &'static str, detail: &'static str) -> Response {
    let request_id = Uuid::new_v4();
    let body = Problem {
        kind: "about:blank",
        title: status.canonical_reason().unwrap_or("Error"),
        status: status.as_u16(),
        code,
        detail,
        request_id,
    };
    let mut response = (status, Json(body)).into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/problem+json"),
    );
    response.headers_mut().insert(
        "x-request-id",
        HeaderValue::from_str(&request_id.to_string()).expect("UUID header"),
    );
    response
}

fn invalid() -> Response {
    problem(
        StatusCode::UNPROCESSABLE_ENTITY,
        "INVALID_INPUT",
        "Invalid catalogue query or cursor.",
    )
}

fn failure(error: CatalogueError) -> Response {
    match error {
        CatalogueError::InvalidInput => invalid(),
        CatalogueError::Database(error) => {
            // Record an error category rather than credentials or customer input.
            tracing::error!(
                database_error = error.as_database_error().is_some(),
                "Catalogue query failed"
            );
            problem(
                StatusCode::SERVICE_UNAVAILABLE,
                "SERVICE_UNAVAILABLE",
                "Catalogue temporarily unavailable.",
            )
        }
    }
}

// Initial locale negotiation: use the first supported language preference.
pub(super) fn arabic(headers: &HeaderMap) -> bool {
    let Some(value) = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let mut best = (0.0_f32, false);
    for entry in value.split(',') {
        let mut parts = entry.split(';');
        let language = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        let is_arabic = language == "ar" || language.starts_with("ar-");
        if !is_arabic && language != "en" && !language.starts_with("en-") {
            continue;
        }
        let mut weight = 1.0_f32;
        for parameter in parts {
            if let Some(q) = parameter.trim().strip_prefix("q=") {
                weight = q.parse::<f32>().unwrap_or(0.0);
            }
        }
        if weight <= 1.0 && weight > best.0 {
            best = (weight, is_arabic);
        }
    }
    best.1
}

// Add response tracing and locale headers to successful responses.
pub(super) fn success<T: Serialize>(value: T, is_arabic: bool) -> Response {
    let mut response = Json(value).into_response();
    response.headers_mut().insert(
        "x-request-id",
        HeaderValue::from_str(&Uuid::new_v4().to_string()).expect("UUID header"),
    );
    response.headers_mut().insert(
        header::CONTENT_LANGUAGE,
        HeaderValue::from_static(if is_arabic { "ar" } else { "en" }),
    );
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Accept-Language"));
    response
}

fn search(resource: &str, p: ListParams, is_arabic: bool) -> Result<Search, CatalogueError> {
    // Reject filters unsupported by the selected endpoint.
    let scope = match resource {
        "categories" if p.category_id.is_none() => p.parent_id,
        "items" if p.parent_id.is_none() => p.category_id,
        "ingredients" | "units" if p.parent_id.is_none() && p.category_id.is_none() => None,
        _ => return Err(CatalogueError::InvalidInput),
    };
    Search::new(resource, scope, p.q, p.limit, p.cursor, is_arabic)
}

// The macro keeps identical read-only list handlers small and consistent.
macro_rules! list_handler {
    ($name:ident, $resource:literal, $operation:ident) => {
        async fn $name(
            State(state): State<AppState>,
            headers: HeaderMap,
            params: Result<Query<ListParams>, QueryRejection>,
        ) -> Response {
            let is_arabic = arabic(&headers);
            let Ok(Query(params)) = params else {
                return invalid();
            };
            let search = match search($resource, params, is_arabic) {
                Ok(value) => value,
                Err(error) => return failure(error),
            };
            match sk_grocery::$operation(&state.db, &search).await {
                Ok(page) => success(page, is_arabic),
                Err(error) => failure(error),
            }
        }
    };
}

list_handler!(list_categories, "categories", categories);
list_handler!(list_items, "items", item_types);
list_handler!(list_ingredients, "ingredients", ingredients);
list_handler!(list_units, "units", units);

async fn get_ingredient(
    State(state): State<AppState>,
    headers: HeaderMap,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(id)) = path else {
        return invalid();
    };
    let is_arabic = arabic(&headers);
    match sk_grocery::ingredient(&state.db, id, is_arabic).await {
        Ok(Some(item)) => success(item, is_arabic),
        Ok(None) => problem(
            StatusCode::NOT_FOUND,
            "RESOURCE_NOT_FOUND",
            "Ingredient not found.",
        ),
        Err(error) => failure(error),
    }
}

// Mount this router before calling with_state in the existing main.rs.
pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/grocery/categories", get(list_categories))
        .route("/api/v1/grocery/item-types", get(list_items))
        .route("/api/v1/ingredients", get(list_ingredients))
        .route("/api/v1/ingredients/{ingredient_id}", get(get_ingredient))
        .route("/api/v1/units", get(list_units))
}
