//! Shares the household guard, rate limits, request IDs and problem responses.
use super::*;
use repo::members::{self as store, Change, Member};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/households/{id}/members", get(index))
        .route(
            "/api/v1/households/{id}/members/{user_id}",
            axum::routing::patch(update).delete(remove),
        )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    role: String,
}

pub(super) fn assignment(value: &str) -> Result<Change, Failure> {
    Ok(Change::Assign(match value {
        "EDITOR" => Role::Editor,
        "SHOPPER" => Role::Shopper,
        "COOK" => Role::Cook,
        "VIEWER" => Role::Viewer,
        _ => return Err(Failure::Invalid),
    }))
}

fn project_member(m: &Member) -> Value {
    json!({"user_id":m.user_id.to_string(),"display_name":m.display_name,"role":role(&m.role),"etag":m.etag})
}

// Cursors carry a position only. The repository always checks the current caller.
fn encode(actor: Uuid, id: Uuid, last: Uuid) -> String {
    let mut bytes = [0u8; 48];
    bytes[..16].copy_from_slice(actor.as_bytes());
    bytes[16..32].copy_from_slice(id.as_bytes());
    bytes[32..].copy_from_slice(last.as_bytes());
    B64.encode(bytes)
}
fn decode(actor: Uuid, id: Uuid, raw: &str) -> Result<Uuid, Failure> {
    if raw.len() != 64 {
        return Err(bad());
    }
    let bytes = B64.decode(raw).map_err(|_| bad())?;
    if bytes.len() != 48 || &bytes[..16] != actor.as_bytes() || &bytes[16..32] != id.as_bytes() {
        return Err(bad());
    }
    Uuid::from_slice(&bytes[32..]).map_err(|_| bad())
}

async fn index(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    query: Result<Query<Page>, QueryRejection>,
) -> Result<Response, Failure> {
    let id = target(path)?;
    let Query(page) = query.map_err(|_| bad())?;
    let actor = auth.account_id();
    let after = page
        .cursor
        .as_deref()
        .map(|v| decode(actor, id, v))
        .transpose()?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    let result = store::list(
        &mut db,
        auth.credential(),
        id,
        after,
        page.limit.unwrap_or(20),
    )
    .await
    .map_err(map)?;
    let items: Vec<_> = result.items.iter().map(project_member).collect();
    let next = result.next.map(|v| encode(actor, id, v));
    Ok(finish(
        Json(json!({"items":items,"next_cursor":next})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

fn condition(headers: &HeaderMap) -> Result<&str, Failure> {
    let value = single(headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    if value == "*" || value.contains(',') {
        return Err(bad());
    }
    if !value.starts_with('"') || !value.ends_with('"') {
        return Err(stale());
    }
    Ok(value)
}

type Pair = Result<Path<(String, String)>, PathRejection>;

async fn apply(
    state: AppState,
    auth: Registered,
    path: Pair,
    headers: HeaderMap,
    change: Change,
) -> Result<Response, Failure> {
    let Path((household, user)) = path.map_err(|_| bad())?;
    let id = target(Ok(Path(household)))?;
    let user = target(Ok(Path(user)))?;
    let expected = condition(&headers)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    let result = store::change(&mut db, auth.credential(), id, user, expected, change)
        .await
        .map_err(map)?;
    let response = if let Some(m) = result {
        let mut response = Json(project_member(&m)).into_response();
        response.headers_mut().insert(
            header::ETAG,
            m.etag.parse().map_err(|_| Failure::Unavailable)?,
        );
        response
    } else {
        StatusCode::NO_CONTENT.into_response()
    };
    Ok(finish(response, Uuid::new_v4().to_string()))
}
async fn update(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    path: Pair,
    headers: HeaderMap,
    payload: Result<Json<Patch>, JsonRejection>,
) -> Result<Response, Failure> {
    apply(
        state,
        auth,
        path,
        headers,
        assignment(&body(payload)?.role)?,
    )
    .await
}
async fn remove(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    path: Pair,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    apply(state, auth, path, headers, Change::Remove).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn role_allowlist() {
        for role in ["OWNER", "GUEST", "ADMIN", "editor", ""] {
            assert!(assignment(role).is_err())
        }
        for role in ["EDITOR", "VIEWER", "COOK", "SHOPPER"] {
            assert!(assignment(role).is_ok())
        }
    }
    #[test]
    fn member_cursor_scope() {
        let a = Uuid::new_v4();
        let h = Uuid::new_v4();
        let u = Uuid::new_v4();
        let c = encode(a, h, u);
        assert_eq!(decode(a, h, &c).unwrap(), u);
        assert!(decode(u, h, &c).is_err());
        assert!(decode(a, u, &c).is_err());
        assert!(decode(a, h, "bad").is_err());
    }
    #[test]
    fn single_strong_condition() {
        let mut h = HeaderMap::new();
        assert!(condition(&h).is_err());
        for tag in ["*", "W/\"abc\"", "\"abc\",\"def\""] {
            h.insert(header::IF_MATCH, tag.parse().unwrap());
            assert!(condition(&h).is_err());
        }
        h.insert(header::IF_MATCH, "\"a\"".parse().unwrap());
        h.append(header::IF_MATCH, "\"b\"".parse().unwrap());
        assert!(condition(&h).is_err());
    }
}
