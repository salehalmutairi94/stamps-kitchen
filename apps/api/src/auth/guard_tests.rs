use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::Value;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use tower::ServiceExt;

async fn request(
    app: &Router,
    path: &str,
    data: Option<Value>,
    headers: &[&str],
    expected: u16,
) -> (Value, String) {
    let builder = if data.is_some() {
        Request::post(path)
    } else {
        Request::get(path)
    };
    let mut builder = builder
        .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8123))))
        .header("content-type", "application/json")
        .header("x-account-id", Uuid::nil().to_string());
    for value in headers {
        builder = builder.header(header::AUTHORIZATION, *value);
    }
    let response = app
        .clone()
        .oneshot(
            builder
                .body(data.map_or_else(Body::empty, |v| Body::from(v.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), expected);
    assert_eq!(response.headers()["cache-control"], "no-store");
    let id = response.headers()["x-request-id"]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(Uuid::parse_str(&id).is_ok());
    if expected == 401 {
        assert_eq!(response.headers()["www-authenticate"], "Bearer");
    }
    let etag = response
        .headers()
        .get(header::ETAG)
        .map(|h| h.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    if expected == 204 {
        assert!(bytes.is_empty());
        return (Value::Null, etag);
    }
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    if expected >= 400 {
        assert_eq!(value["request_id"], id);
        assert!(value.get("email").is_none() && value.get("access_token").is_none());
    }
    (value, etag)
}

#[tokio::test]
async fn bad_credentials_stop_before_database() {
    let db = PgPool::connect_lazy("postgresql://localhost/unused").unwrap();
    db.close().await;
    let app = enabled(&db).with_state(AppState { db: db.clone() });
    let raw = sk_auth::Token::issue(sk_auth::Purpose::Access).unwrap();
    let bearer = format!("Bearer {}", raw.expose_for_delivery());
    for headers in [
        &[][..],
        &["Basic bad"],
        &["Bearer bad"],
        &[bearer.as_str(), bearer.as_str()],
    ] {
        request(&app, "/api/v1/me", None, headers, 401).await;
    }
    request(&app, "/api/v1/me", None, &[&bearer], 503).await;
    // Public handlers still reach input validation without authentication.
    for route in ["login", "register", "refresh"] {
        request(
            &app,
            &format!("/api/v1/auth/{route}"),
            Some(json!({})),
            &[],
            422,
        )
        .await;
    }
}

#[test]
fn profile_and_logout_budgets_are_independent() {
    let limits = Limits::default();
    let id = Uuid::new_v4();
    for _ in 0..60 {
        limits.profile_account(id).unwrap();
    }
    assert!(matches!(
        limits.profile_account(id),
        Err(Failure::Limited(_))
    ));
    limits.principal(id).unwrap();
    limits.profile_account(Uuid::new_v4()).unwrap();
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn protected_profile() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let options: PgConnectOptions = std::env::var("SK_AUTH_TEST_URL").unwrap().parse().unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .unwrap();
    let name = format!("sk004f_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let db = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.database(&name))
        .await
        .unwrap();
    sqlx::query("CREATE SCHEMA identity")
        .execute(&db)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../migrations/20261216060000_account_sessions.up.sql"
    )))
    .execute(&db)
    .await
    .unwrap();
    for migration in [
        include_str!("../../../../migrations/20261217023000_email_verification.up.sql"),
        include_str!("../../../../migrations/20261217034500_email_delivery.up.sql"),
    ] {
        sqlx::raw_sql(migration).execute(&db).await.unwrap();
    }
    let app = enabled(&db).with_state(AppState { db: db.clone() });
    let mut credentials = Vec::new();
    for (email, name, locale) in [
        ("one@example.invalid", "صالح", "ar-KW"),
        ("two@example.invalid", "Second", "en"),
    ] {
        let pass = "a synthetic passphrase only";
        let data = json!({"email":email,"display_name":name,"locale":locale,"password":pass,"terms_version":"dev-v1"});
        request(&app, "/api/v1/auth/register", Some(data), &[], 202).await;
        let id: Uuid = sqlx::query_scalar(
            "UPDATE identity.accounts SET verified_at=now() WHERE email_key=$1 RETURNING id",
        )
        .bind(email)
        .fetch_one(&db)
        .await
        .unwrap();
        let (pair, _) = request(
            &app,
            "/api/v1/auth/login",
            Some(json!({"email":email,"password":pass})),
            &[],
            200,
        )
        .await;
        let auth = format!("Bearer {}", pair["access_token"].as_str().unwrap());
        let wrong = format!("Bearer {}", pair["refresh_token"].as_str().unwrap());
        request(&app, "/api/v1/me", None, &[&wrong], 401).await;
        let (profile, tag) =
            request(&app, "/api/v1/me?account_id=ignored", None, &[&auth], 200).await;
        assert_eq!(
            profile,
            json!({"id":id.to_string(),"email":email,"display_name":name,"locale":locale,"email_verified":true})
        );
        assert!(tag.starts_with("W/\"") && tag.ends_with('"'));
        credentials.push((auth, pair, id, tag));
    }
    let (auth, pair, id, tag) = &credentials[0];
    sqlx::query("UPDATE identity.accounts SET display_name='Changed' WHERE id=$1")
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    let (profile, new_tag) = request(&app, "/api/v1/me", None, &[auth], 200).await;
    assert_eq!(profile["display_name"], "Changed");
    assert_ne!(&new_tag, tag);
    let (next, _) = request(
        &app,
        "/api/v1/auth/refresh",
        Some(json!({"refresh_token":pair["refresh_token"]})),
        &[],
        200,
    )
    .await;
    request(&app, "/api/v1/me", None, &[auth], 401).await;
    let fresh = format!("Bearer {}", next["access_token"].as_str().unwrap());
    request(&app, "/api/v1/me", None, &[&fresh], 200).await;
    request(
        &app,
        "/api/v1/auth/logout",
        Some(Value::Null),
        &[&fresh],
        204,
    )
    .await;
    request(&app, "/api/v1/me", None, &[&fresh], 401).await;
    let (other, _, other_id, _) = &credentials[1];
    request(&app, "/api/v1/me", None, &[other], 200).await;
    for sql in [
        "UPDATE identity.accounts SET verified_at=NULL WHERE id=$1",
        "UPDATE identity.accounts SET verified_at=now(),disabled_at=now() WHERE id=$1",
    ] {
        sqlx::query(sql).bind(other_id).execute(&db).await.unwrap();
        request(&app, "/api/v1/me", None, &[other], 401).await;
    }
    sqlx::query("UPDATE identity.accounts SET disabled_at=NULL WHERE id=$1")
        .bind(other_id)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE identity.tokens SET issued_at=now()-interval '2 hours',expires_at=now()-interval '1 hour' WHERE purpose='ACCESS'").execute(&db).await.unwrap();
    request(&app, "/api/v1/me", None, &[other], 401).await;
    drop(app);
    db.close().await;
    sqlx::query(&format!("DROP DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
