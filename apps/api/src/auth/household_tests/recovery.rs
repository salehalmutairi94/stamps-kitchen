use super::*;
use crate::auth::{delivery::Provider, recovery::tick};
const ASK: &str = "/api/v1/auth/password/forgot";
const TAKE: &str = "/api/v1/dev/password-resets/pickup";
const RESET: &str = "/api/v1/auth/password/reset";
const LOGIN: &str = "/api/v1/auth/login";

pub(super) async fn exercise(
    pool: &PgPool,
    keys: Arc<Option<EmailKey>>,
    operator: &str,
    email: &str,
    bearer: &str,
    pair: &Value,
) {
    sqlx::raw_sql(include_str!(
        "../../../../../migrations/20261217081500_password_recovery.up.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
    let app = mail_router(
        pool,
        Arc::clone(&keys),
        sk_auth::mailbox::MailboxKey::parse(operator.strip_prefix("Bearer ").unwrap().into()),
    )
    .with_state(AppState { db: pool.clone() });
    let secret = keys.as_ref().as_ref().unwrap();
    let address = json!({"email":email});
    let (miss, _) = call(
        &app,
        "POST",
        ASK,
        "",
        "",
        json!({"email":"absent@sample.invalid"}),
        202,
    )
    .await;
    let (hit, _) = call(&app, "POST", ASK, "", "", address.clone(), 202).await;
    assert_eq!(miss, hit);
    call(&app, "POST", TAKE, "", "", address.clone(), 401).await;
    call(&app, "POST", TAKE, operator, "", address.clone(), 404).await;
    assert!(tick(pool, secret, Provider::Unavailable).await.unwrap());
    sqlx::query("UPDATE identity.password_resets SET mail_due=now() WHERE mail_attempts=1")
        .execute(pool)
        .await
        .unwrap();
    assert!(tick(pool, secret, Provider::Local).await.unwrap());
    let (old, _) = call(&app, "POST", TAKE, operator, "", address.clone(), 200).await;
    call(&app, "POST", TAKE, operator, "", address.clone(), 404).await;
    let fresh = "another synthetic fixture for reset";
    let payload = |value: &Value| json!({"token":value["token"],"new_password":fresh});
    call(&app, "POST", ASK, "", "", address.clone(), 202).await;
    call(&app, "POST", RESET, "", "", payload(&old), 422).await;
    assert!(tick(pool, secret, Provider::Local).await.unwrap());
    let (expired, _) = call(&app, "POST", TAKE, operator, "", address.clone(), 200).await;
    sqlx::query("UPDATE identity.password_resets SET issued_at=now()-interval '16 minutes',expires_at=now()-interval '1 minute'").execute(pool).await.unwrap();
    call(&app, "POST", RESET, "", "", payload(&expired), 422).await;
    call(&app, "POST", ASK, "", "", address.clone(), 202).await;
    assert!(tick(pool, secret, Provider::Local).await.unwrap());
    let (valid, _) = call(&app, "POST", TAKE, operator, "", address, 200).await;
    call(
        &app,
        "POST",
        RESET,
        "",
        "",
        json!({"token":valid["token"],"new_password":"weak"}),
        422,
    )
    .await;
    let run = || {
        app.clone().oneshot(
            Request::post(RESET)
                .header("content-type", "application/json")
                .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
                .body(Body::from(payload(&valid).to_string()))
                .unwrap(),
        )
    };
    let (a, b) = tokio::join!(run(), run());
    let mut codes = [a.unwrap().status().as_u16(), b.unwrap().status().as_u16()];
    codes.sort();
    assert_eq!(codes, [204, 422]);
    call(&app, "POST", RESET, "", "", payload(&valid), 422).await;
    call(&app, "GET", "/api/v1/me", bearer, "", Value::Null, 401).await;
    for (path, data) in [
        (
            "/api/v1/auth/refresh",
            json!({"refresh_token":pair["refresh_token"]}),
        ),
        (
            LOGIN,
            json!({"email":email,"password":"only a synthetic test fixture"}),
        ),
    ] {
        let req = Request::post(path)
            .header("content-type", "application/json")
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
            .body(Body::from(data.to_string()))
            .unwrap();
        assert_eq!(app.clone().oneshot(req).await.unwrap().status(), 401);
    }
    call(
        &app,
        "POST",
        LOGIN,
        "",
        "",
        json!({"email":email,"password":fresh}),
        200,
    )
    .await;
}
