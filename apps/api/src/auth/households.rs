//! Registered household routes are available only through the existing development guard.
mod invitations;
mod members;
mod transfer;
use super::{guard::Registered, *};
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
use sk_households::{self as repo, Household, Role};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .merge(invitations::routes())
        .merge(members::routes())
        .merge(transfer::routes())
        .merge(super::diners::routes())
        .route("/api/v1/households", get(list).post(create))
        .route("/api/v1/households/{id}", get(read).patch(rename))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    name: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    limit: Option<i32>,
    cursor: Option<String>,
}

fn bad() -> Failure {
    Failure::Household(StatusCode::BAD_REQUEST, "INVALID_REQUEST")
}
fn stale() -> Failure {
    Failure::Household(StatusCode::PRECONDITION_FAILED, "PRECONDITION_FAILED")
}
fn map(error: repo::Error) -> Failure {
    use repo::Error::*;
    match error {
        Unauthorized => Failure::Denied,
        NotFound => Failure::Household(StatusCode::NOT_FOUND, "HOUSEHOLD_NOT_FOUND"),
        Forbidden => Failure::Household(StatusCode::FORBIDDEN, "FORBIDDEN"),
        StaleRevision => stale(),
        InvalidName => Failure::Invalid,
        InvalidLimit | InvalidKey => bad(),
        KeyConflict => Failure::Household(StatusCode::CONFLICT, "IDEMPOTENCY_CONFLICT"),
        OwnerProtected => Failure::Household(StatusCode::CONFLICT, "OWNER_PROTECTED"),
        MemberUnavailable => Failure::Household(StatusCode::CONFLICT, "MEMBER_UNAVAILABLE"),
        InviteUnavailable => Failure::Household(StatusCode::NOT_FOUND, "INVITATION_UNAVAILABLE"),
        AlreadyMember => Failure::Household(StatusCode::CONFLICT, "ALREADY_MEMBER"),
        SelfTransfer => Failure::Household(StatusCode::CONFLICT, "SELF_TRANSFER"),
        TransferSuperseded => Failure::Household(StatusCode::CONFLICT, "TRANSFER_SUPERSEDED"),
        Database => Failure::Unavailable,
    }
}
fn single<'a>(headers: &'a HeaderMap, key: &str) -> Result<Option<&'a str>, Failure> {
    let mut values = headers.get_all(key).iter();
    let first = values.next();
    if values.next().is_some() {
        return Err(bad());
    }
    first.map(|v| v.to_str().map_err(|_| bad())).transpose()
}

fn role(value: &Role) -> &'static str {
    match value {
        Role::Owner => "OWNER",
        Role::Editor => "EDITOR",
        Role::Viewer => "VIEWER",
        Role::Cook => "COOK",
        Role::Shopper => "SHOPPER",
    }
}
// Project only the fields in the Household schema.
fn project(h: &Household) -> Value {
    json!({"id":h.id.to_string(),"name":h.name,"currency":h.currency,"timezone":h.timezone,"role":role(&h.role)})
}
fn render(h: Household, created: bool) -> Result<Response, Failure> {
    let mut response = Json(project(&h)).into_response();
    let tag = format!("\"hh1.{}.{}.{}\"", h.id, role(&h.role), h.revision);
    response
        .headers_mut()
        .insert(header::ETAG, tag.parse().map_err(|_| Failure::Unavailable)?);
    if created {
        *response.status_mut() = StatusCode::CREATED;
        response.headers_mut().insert(
            header::LOCATION,
            format!("/api/v1/households/{}", h.id)
                .parse()
                .map_err(|_| Failure::Unavailable)?,
        );
    }
    Ok(finish(response, Uuid::new_v4().to_string()))
}

// Require one strong resource validator. The repository checks ownership under lock.
fn expected(headers: &HeaderMap, id: Uuid) -> Result<i64, Failure> {
    let value = single(headers, "if-match")?.ok_or(Failure::Household(
        StatusCode::PRECONDITION_REQUIRED,
        "PRECONDITION_REQUIRED",
    ))?;
    if value.contains(',') || value == "*" {
        return Err(bad());
    }
    let text = value
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(stale)?;
    let mut parts = text.split('.');
    if parts.next() != Some("hh1") || parts.next() != Some(id.to_string().as_str()) {
        return Err(stale());
    }
    let role = parts.next().ok_or_else(stale)?;
    let raw = parts.next().ok_or_else(stale)?;
    let rev = raw.parse::<i64>().map_err(|_| stale())?;
    if parts.next().is_some() || rev < 1 || raw != rev.to_string() {
        return Err(stale());
    }
    // A non-owner's own tag still reaches the role check. It can never match an owner write.
    Ok(if role == "OWNER" { rev } else { 0 })
}

fn cursor(actor: Uuid, last: Uuid) -> String {
    B64.encode([actor.as_bytes().as_slice(), last.as_bytes().as_slice()].concat())
}
fn boundary(actor: Uuid, value: &str) -> Result<Uuid, Failure> {
    if value.len() != 43 {
        return Err(bad());
    }
    let bytes = B64.decode(value).map_err(|_| bad())?;
    if bytes.len() != 32 || &bytes[..16] != actor.as_bytes() {
        return Err(bad());
    }
    Uuid::from_slice(&bytes[16..]).map_err(|_| bad())
}

async fn create(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    headers: HeaderMap,
    payload: Result<Json<Input>, JsonRejection>,
) -> Result<Response, Failure> {
    let key = single(&headers, "idempotency-key")?.ok_or_else(bad)?;
    let input = body(payload)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    render(
        repo::creation::create_once(&mut db, auth.credential(), key, &input.name)
            .await
            .map_err(map)?,
        true,
    )
}
async fn list(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    query: Result<Query<Page>, QueryRejection>,
) -> Result<Response, Failure> {
    let Query(q) = query.map_err(|_| bad())?;
    let actor = auth.account_id();
    let after = q
        .cursor
        .as_deref()
        .map(|v| boundary(actor, v))
        .transpose()?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    let page = repo::list(&mut db, auth.credential(), after, q.limit.unwrap_or(20))
        .await
        .map_err(map)?;
    let items: Vec<_> = page.items.iter().map(project).collect();
    Ok(finish(
        Json(json!({"items":items,"next_cursor":page.next.map(|id|cursor(actor,id))}))
            .into_response(),
        Uuid::new_v4().to_string(),
    ))
}
fn target(path: Result<Path<String>, PathRejection>) -> Result<Uuid, Failure> {
    let Path(raw) = path.map_err(|_| bad())?;
    let id = Uuid::parse_str(&raw).map_err(|_| bad())?;
    if !raw.eq_ignore_ascii_case(&id.to_string()) {
        return Err(bad());
    }
    Ok(id)
}
async fn read(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, Failure> {
    let id = target(path)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    render(
        repo::get(&mut db, auth.credential(), id)
            .await
            .map_err(map)?,
        false,
    )
}
async fn rename(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
    payload: Result<Json<Input>, JsonRejection>,
) -> Result<Response, Failure> {
    let id = target(path)?;
    let rev = expected(&headers, id)?;
    let input = body(payload)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    render(
        repo::rename(&mut db, auth.credential(), id, rev, &input.name)
            .await
            .map_err(map)?,
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_cursor() {
        let actor = Uuid::new_v4();
        let id = Uuid::new_v4();
        let encoded = cursor(actor, id);
        assert_eq!(boundary(actor, &encoded).unwrap(), id);
        assert!(boundary(id, &encoded).is_err());
        assert!(boundary(actor, "bad").is_err());
    }
    #[test]
    fn conditional_write() {
        let id = Uuid::new_v4();
        let mut h = HeaderMap::new();
        assert!(expected(&h, id).is_err());
        let tag = format!("\"hh1.{id}.OWNER.2\"");
        h.insert(header::IF_MATCH, tag.parse().unwrap());
        assert_eq!(expected(&h, id).unwrap(), 2);
        assert!(expected(&h, Uuid::new_v4()).is_err());
        h.append(header::IF_MATCH, tag.parse().unwrap());
        assert!(expected(&h, id).is_err());
    }
    #[test]
    fn independent_household_budget() {
        let limits = Limits::default();
        let user = Uuid::new_v4();
        for _ in 0..60 {
            limits.household_account(user).unwrap()
        }
        assert!(matches!(
            limits.household_account(user),
            Err(Failure::Limited(_))
        ));
        limits.profile_account(user).unwrap();
    }
}
