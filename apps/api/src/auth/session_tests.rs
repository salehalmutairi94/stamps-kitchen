//! All account and token fixtures live in a randomly named disposable database.
use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::Value;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use tower::ServiceExt;

async fn send(app: &Router, path: &str, data: Value, bearer: Option<&str>) -> (u16, Value) {
    let peer = if data["email"] == "b@sample.invalid" {
        2
    } else {
        1
    };
    let mut builder = Request::post(format!("/api/v1/auth/{path}"))
        .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, peer], 8123))))
        .header("content-type", "application/json");
    if let Some(raw) = bearer {
        builder = builder.header("authorization", format!("Bearer {raw}"));
    }
    let req = builder
        .body(if data.is_null() {
            Body::empty()
        } else {
            Body::from(data.to_string())
        })
        .unwrap();
    let response = app.clone().oneshot(req).await.unwrap();
    let status = response.status().as_u16();
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert!(response.headers().contains_key("x-request-id"));
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    if status == 204 {
        assert!(bytes.is_empty());
        return (status, Value::Null);
    }
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    if status >= 400 {
        assert!(body.get("access_token").is_none());
        assert_eq!(body["status"], status);
    }
    (status, body)
}

async fn login(app: &Router, email: &str) -> Value {
    let (status, result) = send(
        app,
        "login",
        json!({"email":email,"password":"only a synthetic test fixture"}),
        None,
    )
    .await;
    assert_eq!(status, 200);
    result
}

async fn refresh(app: &Router, pair: &Value) -> (u16, Value) {
    send(
        app,
        "refresh",
        json!({"refresh_token":pair["refresh_token"]}),
        None,
    )
    .await
}

async fn logout(app: &Router, pair: &Value, all: bool) -> u16 {
    send(
        app,
        if all { "logout-all" } else { "logout" },
        Value::Null,
        pair["access_token"].as_str(),
    )
    .await
    .0
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn session_lifecycle() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let options: PgConnectOptions = std::env::var("SK_AUTH_TEST_URL").unwrap().parse().unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options.clone())
        .await
        .unwrap();
    let name = format!("sk004e_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let db = PgPoolOptions::new()
        .max_connections(5)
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
    let a = "a@sample.invalid";
    let b = "b@sample.invalid";
    for email in [a, b] {
        let data = json!({"email":email,"password":"only a synthetic test fixture","display_name":"Fixture","locale":"en","terms_version":"dev-v1"});
        assert_eq!(send(&app, "register", data, None).await.0, 202);
    }
    sqlx::query("UPDATE identity.accounts SET verified_at=now()")
        .execute(&db)
        .await
        .unwrap();
    let first = login(&app, a).await;
    assert_eq!(send(&app, "logout", Value::Null, None).await.0, 401);
    assert_eq!(
        send(
            &app,
            "refresh",
            json!({"refresh_token":first["access_token"]}),
            None
        )
        .await
        .0,
        401
    );
    assert_eq!(
        send(&app, "logout", Value::Null, first["refresh_token"].as_str())
            .await
            .0,
        401
    );

    // Force issuance to fail after consumption. The same credential must still work.
    sqlx::query(
        "ALTER TABLE identity.tokens ADD CONSTRAINT sk_probe CHECK (purpose='REFRESH') NOT VALID",
    )
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(refresh(&app, &first).await.0, 503);
    sqlx::query("ALTER TABLE identity.tokens DROP CONSTRAINT sk_probe")
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE identity.sessions SET expires_at=now()+interval '120 seconds'")
        .execute(&db)
        .await
        .unwrap();
    let (status, next) = refresh(&app, &first).await;
    assert_eq!(status, 200);
    assert!((1..=120).contains(&next["expires_in"].as_i64().unwrap()));
    assert!(
        next["refresh_token"] != first["refresh_token"]
            && next["access_token"] != first["access_token"]
    );
    assert_eq!(logout(&app, &first, false).await, 401);
    let bounded:bool=sqlx::query_scalar("SELECT bool_and(t.expires_at<=s.expires_at) FROM identity.tokens t JOIN identity.sessions s ON s.id=t.session_id WHERE t.consumed_at IS NULL").fetch_one(&db).await.unwrap();
    assert!(bounded);
    let second = login(&app, a).await;
    assert_eq!(refresh(&app, &first).await.0, 401);
    assert_eq!(refresh(&app, &next).await.0, 401);
    assert_eq!(logout(&app, &next, false).await, 401);

    // Hold the account row until both transactions are blocked on independent connections.
    let mut holder = db.begin().await.unwrap();
    sqlx::query("SELECT id FROM identity.accounts WHERE email_key=$1 FOR UPDATE")
        .bind(a)
        .execute(&mut *holder)
        .await
        .unwrap();
    let release = async {
        let mut overlap = false;
        for _ in 0..200 {
            let blocked:i64=sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock' AND state='active'").fetch_one(&db).await.unwrap();
            if blocked >= 2 {
                overlap = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        holder.rollback().await.unwrap();
        assert!(overlap, "refresh calls did not overlap");
    };
    let (x, y, ()) = tokio::join!(refresh(&app, &second), refresh(&app, &second), release);
    let winner = match (x.0, y.0) {
        (200, 401) => x.1,
        (401, 200) => y.1,
        other => panic!("unexpected statuses {other:?}"),
    };
    assert_eq!(refresh(&app, &winner).await.0, 401);
    assert_eq!(logout(&app, &winner, false).await, 401);

    let current = login(&app, a).await;
    let other = login(&app, a).await;
    let tablet = login(&app, a).await;
    let independent = login(&app, b).await;
    assert_eq!(logout(&app, &current, false).await, 204);
    assert_eq!(refresh(&app, &current).await.0, 401);
    assert_eq!(logout(&app, &other, true).await, 204);
    assert_eq!(refresh(&app, &other).await.0, 401);
    assert_eq!(refresh(&app, &tablet).await.0, 401);
    assert_eq!(logout(&app, &tablet, false).await, 401);
    let (status, rotated) = refresh(&app, &independent).await;
    assert_eq!(status, 200);
    sqlx::query("UPDATE identity.accounts SET disabled_at=now() WHERE email_key=$1")
        .bind(b)
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(refresh(&app, &rotated).await.0, 401);
    sqlx::query("UPDATE identity.accounts SET disabled_at=NULL WHERE email_key=$1")
        .bind(b)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE identity.tokens SET issued_at=now()-interval '1 hour',expires_at=now()-interval '1 minute' WHERE purpose='REFRESH' AND consumed_at IS NULL").execute(&db).await.unwrap();
    assert_eq!(refresh(&app, &rotated).await.0, 401);
    let expired = login(&app, b).await;
    sqlx::query("UPDATE identity.sessions SET created_at=now()-interval '2 hours', last_used_at=NULL, expires_at=now()-interval '1 hour' WHERE revoked_at IS NULL").execute(&db).await.unwrap();
    assert_eq!(refresh(&app, &expired).await.0, 401);
    assert_eq!(logout(&app, &expired, false).await, 401);
    drop(app);
    db.close().await;
    sqlx::query(&format!("DROP DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
}
