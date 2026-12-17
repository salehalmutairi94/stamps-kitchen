//! Route middleware for verified, active registered sessions only.
use super::*;
use axum::{
    extract::Request,
    http::HeaderMap,
    middleware::{Next, from_fn_with_state},
    routing::get,
};
use sk_auth::{Purpose, Token};
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Registered {
    principal: Arc<sk_identity::Principal>,
    credential: Arc<Token>,
}

impl Registered {
    pub(super) fn account_id(&self) -> Uuid {
        self.principal.account_id
    }

    pub(super) fn credential(&self) -> &Token {
        &self.credential
    }
}

#[derive(Clone, Copy)]
enum Budget {
    Household,
    Profile,
    Logout,
}

pub(super) fn bearer(headers: &HeaderMap) -> Result<Token, Failure> {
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

// Only attach this layer to routes which require a registered session.
pub(super) fn protected(db: &PgPool) -> Router<AppState> {
    let me = Router::new()
        .route("/api/v1/me", get(profile))
        .merge(super::security::routes())
        .route_layer(from_fn_with_state(
            (db.clone(), Budget::Profile),
            authenticate,
        ));
    let logout = Router::new()
        .route("/api/v1/auth/logout", post(sessions::logout))
        .route("/api/v1/auth/logout-all", post(sessions::logout_all))
        .route_layer(from_fn_with_state(
            (db.clone(), Budget::Logout),
            authenticate,
        ));
    let households = households::routes().route_layer(from_fn_with_state(
        (db.clone(), Budget::Household),
        authenticate,
    ));
    me.merge(logout).merge(households)
}

async fn authenticate(
    State((db, budget)): State<(PgPool, Budget)>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    mut request: Request,
    next: Next,
) -> Response {
    let result = authorize(&db, budget, &limits, peer, request.headers()).await;
    let mut response = match result {
        Err(failure) => failure.into_response(),
        Ok(registered) => {
            request.headers_mut().remove(header::AUTHORIZATION);
            request.extensions_mut().insert(registered);
            next.run(request).await
        }
    };
    if response.status() == StatusCode::UNAUTHORIZED {
        response.headers_mut().insert(
            header::WWW_AUTHENTICATE,
            header::HeaderValue::from_static("Bearer"),
        );
    }
    response
}

async fn authorize(
    pool: &PgPool,
    budget: Budget,
    limits: &Limits,
    peer: SocketAddr,
    headers: &HeaderMap,
) -> Result<Registered, Failure> {
    match budget {
        Budget::Household => limits.household_ip(peer.ip())?,
        Budget::Profile => limits.profile_ip(peer.ip())?,
        Budget::Logout => limits.logout(peer.ip())?,
    }
    let token = bearer(headers)?;
    let principal = {
        // Release this checkout before handing off to a handler or transaction.
        let mut db = pool.acquire().await.map_err(|_| Failure::Unavailable)?;
        sk_identity::resolve(&mut db, &token)
            .await
            .map_err(service::map_error)?
            .ok_or(Failure::Denied)?
    };
    match budget {
        Budget::Household => limits.household_account(principal.account_id)?,
        Budget::Profile => limits.profile_account(principal.account_id)?,
        Budget::Logout => limits.principal(principal.account_id)?,
    }
    Ok(Registered {
        principal: Arc::new(principal),
        credential: Arc::new(token),
    })
}

async fn profile(
    State(state): State<AppState>,
    Extension(auth): Extension<Registered>,
) -> Result<Response, Failure> {
    let mut db = state.db.acquire().await.map_err(|_| Failure::Unavailable)?;
    let user = sk_identity::own_profile(&mut db, &auth.principal, auth.credential())
        .await
        .map_err(service::map_error)?
        .ok_or(Failure::Denied)?;
    let mut response = Json(
        json!({"id":user.id.to_string(),"display_name":user.display_name,
        "email":user.email,"locale":user.locale,"email_verified":true}),
    )
    .into_response();
    let tag = format!("W/\"{}\"", user.version)
        .parse()
        .map_err(|_| Failure::Unavailable)?;
    response.headers_mut().insert(header::ETAG, tag);
    Ok(finish(response, Uuid::new_v4().to_string()))
}
