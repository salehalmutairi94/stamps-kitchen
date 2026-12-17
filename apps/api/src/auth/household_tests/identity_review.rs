//! Extra lifecycle checks on the isolated database created by email_journey.
use super::*;

const LOGIN: &str = "/api/v1/auth/login";
const CHANGE: &str = "/api/v1/me/password";
const FORGOT: &str = "/api/v1/auth/password/forgot";
const OLD: &str = "a synthetic passphrase only";
const NEW: &str = "replacement for a disposable fixture";

fn fresh(pool: &PgPool) -> Router {
    with_delivery(pool, Arc::new(Some(EmailKey::random().unwrap())))
        .with_state(AppState { db: pool.clone() })
}

// Login and refresh denials do not use the protected profile's bearer challenge.
async fn denied(app: &Router, path: &str, data: Value) {
    let request = Request::post(path)
        .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
        .header("content-type", "application/json")
        .body(Body::from(data.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 401, "{path}");
    assert_eq!(response.headers()["cache-control"], "no-store");
}

async fn pending(pool: &PgPool, id: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS(SELECT FROM identity.password_resets WHERE account_id=$1)")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub(super) async fn check(pool: &PgPool) {
    let app = fresh(pool);
    let email = "lifecycle@sample.invalid";
    let (id, first) = account(&app, pool, email).await;
    let login = |password: &str| json!({"email":email,"password":password});
    let address = json!({"email":email});
    let (pair, _) = call(&app, "POST", LOGIN, "", "", login(OLD), 200).await;
    let second = format!("Bearer {}", pair["access_token"].as_str().unwrap());
    let (listing, _) = call(
        &app,
        "GET",
        "/api/v1/me/sessions",
        &first,
        "",
        Value::Null,
        200,
    )
    .await;
    let rows = listing["sessions"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows.iter()
            .filter(|s| s["current"].as_bool() == Some(true))
            .count(),
        1
    );
    for row in rows {
        let fields = row.as_object().unwrap();
        assert_eq!(fields.len(), 4);
        for field in [
            "session_id",
            "current",
            "created_at_unix",
            "expires_at_unix",
        ] {
            assert!(fields.contains_key(field));
        }
    }
    let change = json!({"current_password":OLD,"new_password":NEW});
    call(&app, "POST", CHANGE, &first, "", change, 204).await;
    for token in [&first, &second] {
        call(&app, "GET", "/api/v1/me", token, "", Value::Null, 401).await;
    }
    denied(
        &app,
        "/api/v1/auth/refresh",
        json!({"refresh_token":pair["refresh_token"]}),
    )
    .await;
    denied(&app, LOGIN, login(OLD)).await;

    // New in-memory limits keep this phase independent of login quota tests.
    let app = fresh(pool);
    let (pair, _) = call(&app, "POST", LOGIN, "", "", login(NEW), 200).await;
    let current = format!("Bearer {}", pair["access_token"].as_str().unwrap());
    let (before, _) = call(&app, "POST", FORGOT, "", "", address.clone(), 202).await;
    assert!(pending(pool, id).await);
    let confirm = |pw: &str| json!({"current_password":pw,"confirm_deactivation":true});
    call(
        &app,
        "POST",
        "/api/v1/me/deactivate",
        &current,
        "",
        confirm(OLD),
        401,
    )
    .await;
    assert!(pending(pool, id).await);
    call(&app, "GET", "/api/v1/me", &current, "", Value::Null, 200).await;
    call(
        &app,
        "POST",
        "/api/v1/me/deactivate",
        &current,
        "",
        confirm(NEW),
        204,
    )
    .await;
    assert!(!pending(pool, id).await);
    let (after, _) = call(&app, "POST", FORGOT, "", "", address, 202).await;
    assert_eq!(before, after);
    assert!(!pending(pool, id).await);
    denied(&app, LOGIN, login(NEW)).await;
    denied(
        &app,
        "/api/v1/auth/refresh",
        json!({"refresh_token":pair["refresh_token"]}),
    )
    .await;
}

// No database access. Check that the development router is absent off loopback.
#[tokio::test]
async fn non_loopback_has_no_identity_routes() {
    let db = PgPool::connect_lazy("postgresql://localhost/unused").unwrap();
    db.close().await;
    for host in ["0.0.0.0", "::", "192.0.2.1"] {
        let app: Router = crate::auth::routes(host, &db).with_state(AppState { db: db.clone() });
        for (method, path) in [
            ("GET", "/api/v1/me"),
            ("POST", LOGIN),
            ("POST", FORGOT),
            ("POST", CHANGE),
            ("POST", "/api/v1/dev/password-resets/pickup"),
            ("POST", "/api/v1/dev/email-verifications/pickup"),
        ] {
            let req = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            assert_eq!(
                app.clone().oneshot(req).await.unwrap().status(),
                404,
                "{host} {path}"
            );
        }
    }
}
