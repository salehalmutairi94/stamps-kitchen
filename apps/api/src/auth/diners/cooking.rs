//! Read-only cooking previews. No default trial or inferred cooking method.
use super::*;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/households/{id}/cooking-preview",
            axum::routing::post(preview),
        )
        .layer(axum::extract::DefaultBodyLimit::max(4096))
}

#[derive(Deserialize)]
#[serde(tag = "action", deny_unknown_fields)]
enum CookingRequest {
    #[serde(rename = "LIST")]
    List { ingredient_id: String },
    #[serde(rename = "ESTIMATE")]
    Estimate {
        ingredient_id: String,
        trial_id: String,
        grams: String,
        input_state: String,
    },
}

// Validate decimal text before PostgreSQL casts it. Keep all arithmetic in NUMERIC.
fn valid_mass(s: &str) -> bool {
    let (whole, fraction) = match s.split_once('.') {
        Some((_, "")) => return false,
        Some(parts) => parts,
        None => (s, ""),
    };
    if whole.is_empty()
        || whole.len() > 7
        || (whole.len() > 1 && whole.starts_with('0'))
        || fraction.len() > 6
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let Ok(n) = whole.parse::<u32>() else {
        return false;
    };
    let tail = fraction.bytes().any(|b| b != b'0');
    (n > 0 || tail) && (n < 1_000_000 || (n == 1_000_000 && !tail))
}

async fn preview(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    payload: Result<Json<CookingRequest>, JsonRejection>,
) -> Result<Response, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let h = Uuid::parse_str(&raw).map_err(|_| bad())?;
    let (ingredient, trial, grams, mode) = match body(payload)? {
        CookingRequest::List { ingredient_id } => (ingredient_id, None, None, None),
        CookingRequest::Estimate {
            ingredient_id,
            trial_id,
            grams,
            input_state,
        } => {
            if !valid_mass(&grams) || !matches!(input_state.as_str(), "UNCOOKED" | "COOKED") {
                return Err(Failure::Invalid);
            }
            (
                ingredient_id,
                Some(Uuid::parse_str(&trial_id).map_err(|_| Failure::Invalid)?),
                Some(grams),
                Some(input_state),
            )
        }
    };
    let id = Uuid::parse_str(&ingredient).map_err(|_| Failure::Invalid)?;
    let mut tx = open(&state.db, &user, h).await?;
    let raw = sqlx::query_scalar::<_, String>(include_str!("cooking.sql"))
        .bind(id)
        .bind(trial)
        .bind(grams)
        .bind(mode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(Failure::Invalid)?;
    let report: Value = serde_json::from_str(&raw).map_err(|_| Failure::Unavailable)?;
    tx.commit().await.map_err(db)?;
    Ok(finish(
        Json(report).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

#[cfg(test)]
#[test]
fn cooking_decimal_boundaries() {
    for s in ["1", "0.000001", "1000000.000000", "10.25"] {
        assert!(valid_mass(s));
    }
    for s in [
        "",
        "0",
        "0.0",
        "1.",
        "01",
        "1e3",
        "+1",
        "NaN",
        "-1",
        "1.0000001",
        "1000000.1",
        " 1",
        ".1",
        "1.2.3",
    ] {
        assert!(!valid_mass(s));
    }
}
