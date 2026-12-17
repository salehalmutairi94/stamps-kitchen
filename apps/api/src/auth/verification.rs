//! These handlers inherit the local development guard and body limit.
use super::*;
use sk_auth::{email::EmailToken, mailbox::MailboxKey};
use sk_identity::email as store;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TokenInput {
    token: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Address {
    email: String,
}

pub(super) fn routes(operator: Option<MailboxKey>) -> Router<AppState> {
    let public = Router::new()
        .route("/api/v1/auth/email/verify", post(verify))
        .route("/api/v1/auth/email/resend", post(resend));
    match operator {
        Some(key) if cfg!(debug_assertions) => public.merge(
            Router::new()
                .route("/api/v1/dev/email-verifications/pickup", post(pickup))
                .route(
                    "/api/v1/dev/password-resets/pickup",
                    post(super::recovery::pickup),
                )
                .layer(Extension(Arc::new(key))),
        ),
        _ => public,
    }
}

async fn verify(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    payload: Result<Json<TokenInput>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.verify(peer.ip())?;
    let token = EmailToken::parse(body(payload)?.token).map_err(|_| Failure::Invalid)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    if !store::consume(&mut db, &token)
        .await
        .map_err(service::map_error)?
    {
        return Err(Failure::Invalid);
    }
    Ok(finish(
        StatusCode::NO_CONTENT.into_response(),
        Uuid::new_v4().to_string(),
    ))
}

async fn resend(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    Extension(delivery): Extension<Arc<Option<EmailKey>>>,
    payload: Result<Json<Address>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.resend_ip(peer.ip())?;
    let email = service::email(&body(payload)?.email)?;
    limits.resend_address(&email)?;
    let key = delivery.as_ref().as_ref().ok_or(Failure::Unavailable)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    store::resend(&mut db, &email, key)
        .await
        .map_err(service::map_error)?;
    // Missing, disabled and verified principals receive the same acknowledgement.
    Ok(finish(
        (StatusCode::ACCEPTED, Json(json!({"accepted":true}))).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

// Only an operator with the separate local mailbox key can read synthetic messages.
async fn pickup(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    Extension(delivery): Extension<Arc<Option<EmailKey>>>,
    Extension(operator): Extension<Arc<MailboxKey>>,
    headers: axum::http::HeaderMap,
    payload: Result<Json<Address>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.pickup(peer.ip())?;
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let supplied = values
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));
    if !peer.ip().to_canonical().is_loopback()
        || values.next().is_some()
        || !supplied.is_some_and(|raw| operator.accepts(raw))
    {
        return Err(Failure::MailboxDenied);
    }
    let email = service::email(&body(payload)?.email)?;
    if !email.ends_with(".invalid") {
        return Err(Failure::Invalid);
    }
    let key = delivery.as_ref().as_ref().ok_or(Failure::Unavailable)?;
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    let token = store::take_local(&mut db, &email, key)
        .await
        .map_err(service::map_error)?
        .ok_or(Failure::NoMessage)?;
    Ok(finish(
        Json(json!({"token":token.expose_for_delivery()})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_verification_payloads() {
        assert!(serde_json::from_value::<TokenInput>(json!({"token":"x","email":"y"})).is_err());
        assert!(serde_json::from_value::<Address>(json!({"email":"x","id":"y"})).is_err());
    }
}
