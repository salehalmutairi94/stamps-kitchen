mod email;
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

fn registration() -> Value {
    json!({"email":"Case@sample.invalid","password":"مطبخ العائلة 2026 🍏","display_name":"صالح","terms_version":"dev-v1","locale":"ar-KW"})
}

async fn call(app: &Router, route: &str, data: String, ip: u8, status: u16) -> Value {
    let addr = SocketAddr::from(([127, 0, 0, ip], 9999));
    let req = Request::post(format!("/api/v1/auth/{route}"))
        .header("content-type", "application/json")
        .extension(ConnectInfo(addr))
        .body(Body::from(data))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status().as_u16(), status);
    assert_eq!(res.headers()["cache-control"], "no-store");
    let id = res.headers()["x-request-id"].to_str().unwrap().to_owned();
    assert!(Uuid::parse_str(&id).is_ok());
    if status == 429 {
        assert!(
            res.headers()["retry-after"]
                .to_str()
                .unwrap()
                .parse::<u64>()
                .unwrap()
                > 0
        );
    }
    if status >= 400 {
        assert_eq!(res.headers()["content-type"], "application/problem+json");
    }
    let bytes = to_bytes(res.into_body(), 8192).await.unwrap();
    let mut body: Value = serde_json::from_slice(&bytes).unwrap();
    if status >= 400 {
        assert_eq!(body["request_id"], id);
        assert_eq!(body["status"], status);
        body.as_object_mut().unwrap().remove("request_id");
    }
    body
}

#[tokio::test]
async fn invalid_requests_do_not_need_postgres() {
    let db = PgPool::connect_lazy("postgresql://localhost/unused").unwrap();
    let app = enabled(&db).with_state(AppState { db: db.clone() });
    call(&app, "login", "{".into(), 1, 400).await;
    call(&app, "register", " ".repeat(9000), 1, 413).await;
    for (field, bad) in [
        ("password", "short"),
        ("display_name", " "),
        ("terms_version", "old"),
        ("email", "bad@@sample.invalid"),
        ("locale", "xx"),
        ("role", "ADMIN"),
    ] {
        let mut data = registration();
        data[field] = json!(bad);
        call(&app, "register", data.to_string(), 1, 422).await;
    }
}

#[test]
fn email_window_is_case_insensitive() {
    let limits = Limits::default();
    for _ in 0..5 {
        limits.account("A@example.invalid").unwrap();
    }
    assert!(matches!(
        limits.account("a@example.invalid"),
        Err(Failure::Limited(_))
    ));
    limits.account("b@example.invalid").unwrap();
}

// A fresh database owned by the disposable CI role. No fixtures enter the pilot DB.
#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn auth_http_flow() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let options: PgConnectOptions = std::env::var("SK_AUTH_TEST_URL").unwrap().parse().unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .unwrap();
    let name = format!("sk004d_{}", Uuid::new_v4().simple());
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
    let key = Arc::new(Some(EmailKey::random().unwrap()));
    let app = with_delivery(&db, key.clone()).with_state(AppState { db: db.clone() });
    email::failure_probe(&app, &db).await;
    let mut fields = registration();
    let ack = call(&app, "register", fields.to_string(), 1, 202).await;
    assert_eq!(ack, json!({"status":"accepted"}));
    let original = email::pending(&db).await;
    let good = json!({"email":"case@sample.invalid","password":fields["password"]});
    fields["email"] = good["email"].clone();
    fields["password"] = json!("a different passphrase");
    assert_eq!(
        call(&app, "register", fields.to_string(), 1, 202).await,
        ack
    );
    let denied = call(&app, "login", good.to_string(), 1, 401).await;
    for email in ["missing@sample.invalid", "CASE@sample.invalid"] {
        let bad = json!({"email":email,"password":"incorrect passphrase"});
        assert_eq!(call(&app, "login", bad.to_string(), 1, 401).await, denied);
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM identity.sessions")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(count, 0);
    email::verify(&db, key.as_ref().as_ref().unwrap(), original).await;
    let success = call(&app, "login", good.to_string(), 1, 200).await;
    assert_eq!(success["token_type"], "Bearer");
    assert_eq!(success["expires_in"], service::ACCESS);
    let access = sk_auth::Token::parse(
        sk_auth::Purpose::Access,
        success["access_token"].as_str().unwrap().into(),
    )
    .unwrap();
    let refresh = sk_auth::Token::parse(
        sk_auth::Purpose::Refresh,
        success["refresh_token"].as_str().unwrap().into(),
    )
    .unwrap();
    {
        let mut conn = db.acquire().await.unwrap();
        assert!(
            sk_identity::resolve(&mut conn, &access)
                .await
                .unwrap()
                .is_some()
        );
        assert!(
            sk_identity::resolve(&mut conn, &refresh)
                .await
                .unwrap()
                .is_none()
        );
    }
    sqlx::query("UPDATE identity.accounts SET disabled_at=now()")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(call(&app, "login", good.to_string(), 1, 401).await, denied);
    call(&app, "login", good.to_string(), 1, 429).await;
    call(&app, "login", good.to_string(), 2, 401).await;
    call(&app, "login", good.to_string(), 3, 429).await;
    drop(app);
    db.close().await;
    sqlx::query(&format!("DROP DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
