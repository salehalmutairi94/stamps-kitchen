//! Exercise the real guarded router and an isolated PostgreSQL database.
mod alternative_checks;
mod basket_checks;
mod calendar_checks;
mod cooking_checks;
mod diet_checks;
mod diner_checks;
mod equipment_checks;
mod identity_review;
mod inventory_checks;
mod invitations;
mod job_checks;
mod lot_checks;
mod market_checks;
mod market_coverage_checks;
mod market_lifecycle;
mod members;
mod movement_checks;
mod nutrition_coverage_checks;
mod pantry_checks;
mod pantry_review;
mod planner_checks;
mod planning_review;
mod preview_checks;
mod price_review_checks;
mod queue;
mod recipe_api;
mod recipe_checks;
mod recipe_library;
mod recipe_lifecycle;
mod recovery;
mod revision_checks;
mod security_checks;
mod settlement_checks;
mod shopping_checks;
mod transfer;
mod trip_checks;
mod verification;
use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{HeaderMap, Request},
};
use serde_json::Value;
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use tower::ServiceExt;

const ROOT: &str = "/api/v1/households";
const KEY: &str = "household-key-001";
async fn call(
    app: &Router,
    method: &str,
    path: &str,
    auth: &str,
    condition: &str,
    data: Value,
    status: u16,
) -> (Value, HeaderMap) {
    let mut b = Request::builder()
        .method(method)
        .uri(path)
        .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
        .header("content-type", "application/json");
    if !auth.is_empty() {
        b = b.header("authorization", auth)
    }
    if !condition.is_empty() {
        b = b.header(
            if method == "POST" {
                "idempotency-key"
            } else {
                "if-match"
            },
            condition,
        )
    }
    let res = app
        .clone()
        .oneshot(
            b.body(if data.is_null() {
                Body::empty()
            } else {
                Body::from(data.to_string())
            })
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), status, "{method} {path}");
    let headers = res.headers().clone();
    assert_eq!(headers["cache-control"], "no-store");
    let request_id = headers["x-request-id"].to_str().unwrap();
    assert!(Uuid::parse_str(request_id).is_ok());
    if status == 401 {
        assert_eq!(headers["www-authenticate"], "Bearer")
    }
    if status == 204 {
        return (Value::Null, headers);
    }
    let value: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 16384).await.unwrap()).unwrap();
    if status >= 400 {
        assert_eq!(headers["content-type"], "application/problem+json");
        assert_eq!(value["request_id"], request_id);
        assert_eq!(value["status"], status);
    }
    (value, headers)
}
async fn account(app: &Router, pool: &PgPool, email: &str) -> (Uuid, String) {
    let pass = "a synthetic passphrase only";
    call(app,"POST","/api/v1/auth/register","","",json!({"email":email,"display_name":"صالح","locale":"ar-KW","password":pass,"terms_version":"dev-v1"}),202).await;
    let id = sqlx::query_scalar(
        "UPDATE identity.accounts SET verified_at=now() WHERE email_key=$1 RETURNING id",
    )
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap();
    let (pair, _) = call(
        app,
        "POST",
        "/api/v1/auth/login",
        "",
        "",
        json!({"email":email,"password":pass}),
        200,
    )
    .await;
    (
        id,
        format!("Bearer {}", pair["access_token"].as_str().unwrap()),
    )
}

async fn prepare(pool: &PgPool) {
    for sql in [
        "CREATE SCHEMA identity; CREATE SCHEMA household;",
        include_str!("../../../../migrations/20261216060000_account_sessions.up.sql"),
        include_str!("../../../../migrations/20261216101000_household_foundation.up.sql"),
        include_str!("../../../../migrations/20261216133000_household_creation_keys.up.sql"),
        include_str!("../../../../migrations/20261217011000_household_invitation_keys.up.sql"),
        include_str!("../../../../migrations/20261217013500_household_transfer_keys.up.sql"),
        include_str!("../../../../migrations/20261217023000_email_verification.up.sql"),
        include_str!("../../../../migrations/20261217034500_email_delivery.up.sql"),
    ] {
        sqlx::raw_sql(sql).execute(pool).await.unwrap();
    }
}

async fn exercise(pool: PgPool) {
    prepare(&pool).await;
    let app = enabled(&pool).with_state(AppState { db: pool.clone() });
    let (owner, a) = account(&app, &pool, "owner@example.invalid").await;
    let (guest, b) = account(&app, &pool, "other@example.invalid").await;
    let data = json!({"name":" بيتنا "});
    let other = json!({"name":"New"});
    call(&app, "GET", ROOT, "", "", Value::Null, 401).await;
    call(&app, "POST", ROOT, &a, "", data.clone(), 400).await;
    call(&app, "POST", ROOT, &a, "short", data.clone(), 400).await;
    call(&app, "POST", ROOT, &a, KEY, json!({"name":"   "}), 422).await;
    call(
        &app,
        "POST",
        ROOT,
        &a,
        KEY,
        json!({"name":"X","role":"OWNER"}),
        422,
    )
    .await;
    call(
        &app,
        "POST",
        ROOT,
        &a,
        KEY,
        json!({"name":"x".repeat(8200)}),
        413,
    )
    .await;
    // A failed replay-record insert must roll back both G2 writes.
    sqlx::query("ALTER TABLE household.creation_keys ADD CONSTRAINT probe CHECK(false) NOT VALID")
        .execute(&pool)
        .await
        .unwrap();
    call(&app, "POST", ROOT, &a, KEY, data.clone(), 503).await;
    sqlx::query("ALTER TABLE household.creation_keys DROP CONSTRAINT probe")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM household.households")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    let ((item, h), (duplicate, _)) = tokio::join!(
        call(&app, "POST", ROOT, &a, KEY, data.clone(), 201),
        call(&app, "POST", ROOT, &a, KEY, data.clone(), 201)
    );
    assert_eq!(item, duplicate);
    let id = Uuid::parse_str(item["id"].as_str().unwrap()).unwrap();
    assert_eq!(
        item,
        json!({"id":id.to_string(),"name":"بيتنا","role":"OWNER","currency":"KWD","timezone":"Asia/Kuwait"})
    );
    let path = format!("{ROOT}/{id}");
    assert_eq!(h["location"], path);
    let tag = h["etag"].to_str().unwrap();
    let (conflict, _) = call(&app, "POST", ROOT, &a, KEY, other.clone(), 409).await;
    assert_eq!(conflict["code"], "IDEMPOTENCY_CONFLICT");
    let (original, read) = call(&app, "GET", &path, &a, "", Value::Null, 200).await;
    assert_eq!(original, item);
    assert_eq!(read["etag"], tag);
    call(&app, "GET", &path, &b, "", Value::Null, 404).await;
    call(&app, "PATCH", &path, &b, tag, other.clone(), 404).await;
    call(&app, "PATCH", &path, &a, "", other.clone(), 428).await;
    call(&app, "PATCH", &path, &a, "*", other.clone(), 400).await;
    let (_, changed) = call(&app, "PATCH", &path, &a, tag, other.clone(), 200).await;
    assert_ne!(changed["etag"], tag);
    call(&app, "PATCH", &path, &a, tag, data.clone(), 412).await;
    let (replay, _) = call(&app, "POST", ROOT, &a, KEY, data.clone(), 201).await;
    assert_eq!(replay, item);
    assert_eq!(
        call(&app, "GET", &path, &a, "", Value::Null, 200).await.0["name"],
        "New"
    );
    let (independent, _) = call(&app, "POST", ROOT, &b, KEY, data.clone(), 201).await;
    assert_ne!(independent["id"], item["id"]);
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES ($1,$2,'SHOPPER')",
    )
    .bind(id)
    .bind(guest)
    .execute(&pool)
    .await
    .unwrap();
    let (view, vh) = call(&app, "GET", &path, &b, "", Value::Null, 200).await;
    assert_eq!(view["role"], "SHOPPER");
    assert_eq!(view.as_object().unwrap().len(), 5);
    call(
        &app,
        "PATCH",
        &path,
        &b,
        vh["etag"].to_str().unwrap(),
        data.clone(),
        403,
    )
    .await;
    // Expire only the owner's key, then verify the same key can create again.
    sqlx::query("UPDATE household.creation_keys SET created_at=now()-interval '25 hours' WHERE account_id=$1").bind(owner).execute(&pool).await.unwrap();
    let (new, _) = call(&app, "POST", ROOT, &a, KEY, other.clone(), 201).await;
    assert_ne!(new["id"], item["id"]);
    let (page, _) = call(
        &app,
        "GET",
        &format!("{ROOT}?limit=1"),
        &a,
        "",
        Value::Null,
        200,
    )
    .await;
    let next = format!(
        "{ROOT}?limit=1&cursor={}",
        page["next_cursor"].as_str().unwrap()
    );
    let (end, _) = call(&app, "GET", &next, &a, "", Value::Null, 200).await;
    assert_ne!(page["items"][0]["id"], end["items"][0]["id"]);
    assert!(end["next_cursor"].is_null());
    call(&app, "GET", &next, &b, "", Value::Null, 400).await;
    for suffix in ["?limit=101", "?cursor=bad", "?limit=1&limit=2", "/bad"] {
        call(
            &app,
            "GET",
            &format!("{ROOT}{suffix}"),
            &a,
            "",
            Value::Null,
            400,
        )
        .await;
    }
    call(
        &app,
        "POST",
        "/api/v1/auth/logout",
        &a,
        "",
        Value::Null,
        204,
    )
    .await;
    call(&app, "GET", &path, &a, "", Value::Null, 401).await;
    // Test rollback protection without touching development data.
    use sqlx::Connection;
    let mut conn = pool.acquire().await.unwrap();
    let mut tx = conn.begin().await.unwrap();
    let error = sqlx::raw_sql(include_str!(
        "../../../../migrations/20261216133000_household_creation_keys.down.sql"
    ))
    .execute(&mut *tx)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("P0001")
    );
    tx.rollback().await.unwrap();
    conn.close().await.unwrap();
}
#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn household_http() {
    isolated(exercise).await;
}

async fn isolated<F>(scenario: impl FnOnce(PgPool) -> F)
where
    F: std::future::Future<Output = ()> + 'static,
{
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let opts: PgConnectOptions = std::env::var("SK_HOUSEHOLD_TEST_URL")
        .unwrap()
        .parse()
        .unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(opts.clone())
        .await
        .unwrap();
    let name = format!("sk004g3_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(opts.database(&name).options([("lock_timeout", "5s")]))
        .await
        .unwrap();
    // Keep cleanup outside the test task so an assertion failure still releases the database.
    let local = tokio::task::LocalSet::new();
    let result = local
        .run_until(local.spawn_local(scenario(pool.clone())))
        .await;
    drop(local);
    // Drain all test checkouts before dropping this run's disposable database.
    // Wait for asynchronous pool returns, then explicitly close each socket.
    let mut connections = Vec::new();
    for _ in 0..pool.size() {
        connections.push(pool.acquire().await.unwrap());
    }
    for connection in connections {
        connection.close().await.unwrap();
    }
    pool.close().await;
    sqlx::query(&format!("DROP DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
    result.unwrap();
}
