//! Development-only HTTP adapter for the registered account service.
mod delivery;
pub(crate) mod diet_lookups;
mod diners;
pub(crate) use diners::basket::planner::jobs::start_planning_worker;
pub(crate) mod equipment_catalogue;
mod guard;
#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod household_tests;
mod households;
mod limits;
pub(crate) mod market;
pub(crate) mod recipe_categories;
mod recovery;
mod security;
mod service;
#[cfg(test)]
mod session_tests;
mod sessions;
#[cfg(test)]
mod tests;
mod verification;

use crate::AppState;
use axum::{
    Extension, Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use limits::Limits;
use serde::Deserialize;
use serde_json::json;
use sk_auth::email::EmailKey;
use std::net::SocketAddr;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Register {
    email: String,
    password: String,
    display_name: String,
    locale: String,
    terms_version: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    email: String,
    password: String,
}

#[derive(Debug)]
enum Failure {
    Invalid,
    Denied,
    NoMessage,
    MailboxDenied,
    Limited(u64),
    Unavailable,
    Household(StatusCode, &'static str),
    Body(StatusCode),
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let (status, code, detail) = match self {
            Self::Household(status, code) => (status, code, "Check the household request."),
            Self::Invalid => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "INVALID_INPUT",
                "Check the supplied fields.",
            ),
            Self::MailboxDenied => (
                StatusCode::UNAUTHORIZED,
                "MAILBOX_DENIED",
                "Operator credentials required.",
            ),
            Self::NoMessage => (
                StatusCode::NOT_FOUND,
                "NO_MESSAGE",
                "No pending test message.",
            ),
            Self::Denied => (
                StatusCode::UNAUTHORIZED,
                "AUTH_FAILED",
                "Unable to sign in.",
            ),
            Self::Limited(_) => (
                StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMITED",
                "Try again later.",
            ),
            Self::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "AUTH_UNAVAILABLE",
                "Service temporarily unavailable.",
            ),
            Self::Body(s) => (
                s,
                "INVALID_REQUEST",
                "Check the JSON body and content type.",
            ),
        };
        let id = Uuid::new_v4().to_string();
        let mut response = (
            status,
            Json(
                json!({"type":"about:blank","title":status.canonical_reason().unwrap_or("Error"),
          "status":status.as_u16(),"code":code,"detail":detail,"request_id":id}),
            ),
        )
            .into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/problem+json"),
        );
        if let Self::MailboxDenied = self {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                header::HeaderValue::from_static("Bearer"),
            );
        }
        if let Self::Limited(seconds) = self {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, seconds.into());
        }
        finish(response, id)
    }
}

fn finish(mut response: Response, id: String) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response.headers_mut().insert(
        "x-content-type-options",
        header::HeaderValue::from_static("nosniff"),
    );
    response
        .headers_mut()
        .insert("x-request-id", id.parse().expect("generated UUID"));
    response
}

fn body<T>(value: Result<Json<T>, JsonRejection>) -> Result<T, Failure> {
    value
        .map(|Json(data)| data)
        .map_err(|e| Failure::Body(e.status()))
}

async fn register(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    Extension(delivery): Extension<Arc<Option<EmailKey>>>,
    payload: Result<Json<Register>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.register(peer.ip())?;
    let key = delivery.as_ref().as_ref().ok_or(Failure::Unavailable)?;
    service::register(&state.db, body(payload)?, key).await?;
    // Both new and duplicate submissions get an indistinguishable acknowledgement.
    Ok(finish(
        (StatusCode::ACCEPTED, Json(json!({"status":"accepted"}))).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    payload: Result<Json<Login>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.login(peer.ip())?;
    let issued = service::login(&state.db, &limits, body(payload)?).await?;
    let response = Json(
        json!({"token_type":"Bearer","access_token":issued.access.expose_for_delivery(),
        "refresh_token":issued.refresh.expose_for_delivery(),"expires_in":service::ACCESS}),
    )
    .into_response();
    Ok(finish(response, Uuid::new_v4().to_string()))
}

fn enabled(db: &sqlx::PgPool) -> Router<AppState> {
    let operator = std::env::var("SK_DEV_MAILBOX_KEY")
        .ok()
        .and_then(sk_auth::mailbox::MailboxKey::parse);
    let delivery = delivery::configure(db, operator.is_some());
    mail_router(db, delivery, operator)
}

#[cfg(test)]
fn with_delivery(db: &sqlx::PgPool, delivery: Arc<Option<EmailKey>>) -> Router<AppState> {
    mail_router(db, delivery, None)
}

fn mail_router(
    db: &sqlx::PgPool,
    delivery: Arc<Option<EmailKey>>,
    operator: Option<sk_auth::mailbox::MailboxKey>,
) -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/register", post(register))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/refresh", post(sessions::refresh))
        .merge(recovery::routes())
        .merge(verification::routes(operator))
        .merge(guard::protected(db))
        .layer(DefaultBodyLimit::max(8192))
        .layer(Extension(Limits::default()))
        .layer(Extension(delivery))
}

pub(crate) fn routes(host: &str, db: &sqlx::PgPool) -> Router<AppState> {
    if host
        .parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
        && cfg!(debug_assertions)
        && std::env::var("SK_DEV_AUTH").as_deref() == Ok("1")
    {
        enabled(db)
    } else {
        Router::new()
    }
}
