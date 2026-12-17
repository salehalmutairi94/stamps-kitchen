//! Development delivery is available only inside the registered loopback router.
use super::*;
use repo::invitations as store;
use sk_auth::invitations::{DeliveryKey, InvitationToken};
use std::sync::Arc;

type Inbox = Arc<Option<DeliveryKey>>;
pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/households/{id}/invitations", post(issue))
        .route("/api/v1/household-invitations/accept", post(accept))
        .route("/api/v1/dev/household-invitations/{id}/token", post(pickup))
        .layer(Extension(Arc::new(DeliveryKey::random().ok())))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Invite {
    email: String,
    role: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Accept {
    token: String,
}

fn key(headers: &HeaderMap) -> Result<&str, Failure> {
    single(headers, "idempotency-key")?.ok_or_else(bad)
}
fn delivery(inbox: &Inbox) -> Result<&DeliveryKey, Failure> {
    inbox.as_ref().as_ref().ok_or(Failure::Unavailable)
}

async fn issue(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    Extension(inbox): Extension<Inbox>,
    path: Result<Path<String>, PathRejection>,
    headers: HeaderMap,
    payload: Result<Json<Invite>, JsonRejection>,
) -> Result<Response, Failure> {
    let id = target(path)?;
    let key = key(&headers)?;
    let input = body(payload)?;
    let email = service::email(&input.email)?;
    let repo::members::Change::Assign(role) = members::assignment(&input.role)? else {
        return Err(Failure::Invalid);
    };
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    let invite = store::issue(
        &mut db,
        auth.credential(),
        id,
        key,
        &email,
        role,
        delivery(&inbox)?,
    )
    .await
    .map_err(map)?;
    let mut response = (
        StatusCode::CREATED,
        Json(json!({"id":invite.id.to_string(),"expires_at":invite.expires_at})),
    )
        .into_response();
    response.headers_mut().insert(
        header::LOCATION,
        format!("/api/v1/households/{id}/invitations/{}", invite.id)
            .parse()
            .map_err(|_| Failure::Unavailable)?,
    );
    Ok(finish(response, Uuid::new_v4().to_string()))
}

async fn pickup(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    Extension(inbox): Extension<Inbox>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, Failure> {
    let id = target(path)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    let token = store::pickup(&mut db, auth.credential(), id, delivery(&inbox)?)
        .await
        .map_err(map)?;
    Ok(finish(
        Json(json!({"token":token.expose_for_delivery()})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

async fn accept(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
    headers: HeaderMap,
    payload: Result<Json<Accept>, JsonRejection>,
) -> Result<Response, Failure> {
    let key = key(&headers)?;
    let token = InvitationToken::parse(body(payload)?.token).map_err(|_| Failure::Invalid)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    render(
        store::accept(&mut db, auth.credential(), key, &token)
            .await
            .map_err(map)?,
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_invitation_fields() {
        assert!(
            serde_json::from_value::<Invite>(
                json!({"email":"x@example.invalid","role":"EDITOR","invited_by":"x"})
            )
            .is_err()
        );
        assert!(serde_json::from_value::<Accept>(json!({"token":"x","role":"OWNER"})).is_err());
    }
    #[test]
    fn exactly_one_key() {
        let mut headers = HeaderMap::new();
        assert!(key(&headers).is_err());
        for _ in 0..2 {
            headers.append("idempotency-key", "one-long-request-key".parse().unwrap());
        }
        assert!(key(&headers).is_err());
    }
}
