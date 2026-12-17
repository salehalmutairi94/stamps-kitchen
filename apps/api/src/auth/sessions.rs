//! Only mounted inside the existing opt-in development router.
use super::*;

use sk_auth::{Purpose, Token};
use sk_identity::sessions::{Scope, rotate};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Refresh {
    refresh_token: String,
}

pub(super) async fn refresh(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    payload: Result<Json<Refresh>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.refresh(peer.ip())?;
    let token = Token::parse(Purpose::Refresh, body(payload)?.refresh_token)
        .map_err(|_| Failure::Denied)?;
    let (pair, ttl) = rotate(&state.db, &token, service::ACCESS)
        .await
        .map_err(service::map_error)?;
    let response = Json(
        json!({"token_type":"Bearer","access_token":pair.access.expose_for_delivery(),
        "refresh_token":pair.refresh.expose_for_delivery(),"expires_in":ttl}),
    )
    .into_response();
    Ok(finish(response, Uuid::new_v4().to_string()))
}

async fn end(state: AppState, auth: guard::Registered, scope: Scope) -> Result<Response, Failure> {
    // The repository rechecks the bearer under lock before mutating sessions.
    sk_identity::sessions::logout(&state.db, auth.credential(), scope)
        .await
        .map_err(service::map_error)?;
    Ok(finish(
        StatusCode::NO_CONTENT.into_response(),
        Uuid::new_v4().to_string(),
    ))
}
pub(super) async fn logout(
    State(state): State<AppState>,
    Extension(auth): Extension<guard::Registered>,
) -> Result<Response, Failure> {
    end(state, auth, Scope::Current).await
}
pub(super) async fn logout_all(
    State(state): State<AppState>,
    Extension(auth): Extension<guard::Registered>,
) -> Result<Response, Failure> {
    end(state, auth, Scope::All).await
}

#[cfg(test)]
mod tests {
    use super::guard::bearer;
    use super::*;
    use axum::http::HeaderMap;
    #[test]
    fn strict_authorization() {
        let mut h = HeaderMap::new();
        assert!(bearer(&h).is_err());
        let refresh = Token::issue(Purpose::Refresh).unwrap();
        let access = Token::issue(Purpose::Access).unwrap();
        let add = |t: &Token| {
            header::HeaderValue::from_str(&format!("Bearer {}", t.expose_for_delivery())).unwrap()
        };
        h.insert(header::AUTHORIZATION, add(&refresh));
        assert!(bearer(&h).is_err());
        h.insert(header::AUTHORIZATION, add(&access));
        assert!(bearer(&h).is_ok());
        h.append(header::AUTHORIZATION, add(&access));
        assert!(bearer(&h).is_err());
    }
    #[test]
    fn renewal_limits_are_separate() {
        let l = Limits::default();
        let ip = std::net::IpAddr::from([127, 0, 0, 1]);
        for _ in 0..60 {
            l.refresh(ip).unwrap();
            l.principal(Uuid::nil()).unwrap();
        }
        assert!(matches!(l.refresh(ip), Err(Failure::Limited(_))));
        assert!(matches!(l.principal(Uuid::nil()), Err(Failure::Limited(_))));
        l.logout(ip).unwrap();
        l.login(ip).unwrap();
    }
}
