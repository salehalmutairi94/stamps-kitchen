//! Only mounted inside the existing opt-in development router.
use super::*;
use axum::http::HeaderMap;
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

fn bearer(headers: &HeaderMap) -> Result<Token, Failure> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let value = values
        .next()
        .and_then(|v| v.to_str().ok())
        .ok_or(Failure::Denied)?;
    let (scheme, raw) = value.split_once(' ').ok_or(Failure::Denied)?;
    if values.next().is_some() || !scheme.eq_ignore_ascii_case("Bearer") || raw.len() != 48 {
        return Err(Failure::Denied);
    }
    Token::parse(Purpose::Access, raw.to_owned()).map_err(|_| Failure::Denied)
}

async fn end(
    state: AppState,
    peer: SocketAddr,
    limits: Limits,
    headers: HeaderMap,
    scope: Scope,
) -> Result<Response, Failure> {
    limits.logout(peer.ip())?;
    let token = bearer(&headers)?;
    let principal = {
        let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
        sk_identity::resolve(&mut db, &token)
            .await
            .map_err(service::map_error)?
            .ok_or(Failure::Denied)?
    };
    limits.principal(principal.account_id)?;
    sk_identity::sessions::logout(&state.db, &token, scope)
        .await
        .map_err(service::map_error)?;
    Ok(finish(
        StatusCode::NO_CONTENT.into_response(),
        Uuid::new_v4().to_string(),
    ))
}

pub(super) async fn logout(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    end(state, peer, limits, headers, Scope::Current).await
}
pub(super) async fn logout_all(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    headers: HeaderMap,
) -> Result<Response, Failure> {
    end(state, peer, limits, headers, Scope::All).await
}

#[cfg(test)]
mod tests {
    use super::*;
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
