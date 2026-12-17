//! Local delivery and the full account-to-household journey on a disposable DB.
use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sk_auth::mailbox::MailboxKey;
const VERIFY: &str = "/api/v1/auth/email/verify";
const RESEND: &str = "/api/v1/auth/email/resend";
const PICKUP: &str = "/api/v1/dev/email-verifications/pickup";

#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn email_journey() {
    isolated(scenario).await
}

async fn scenario(pool: PgPool) {
    prepare(&pool).await;
    sqlx::raw_sql(include_str!(
        "../../../../../migrations/20261217074500_local_mail_queue.up.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let keys = Arc::new(Some(EmailKey::random().unwrap()));
    let secret = keys.as_ref().as_ref().unwrap();
    let db = AppState { db: pool.clone() };
    let key = URL_SAFE_NO_PAD.encode([7; 32]);
    let operator = format!("Bearer {key}");
    let app = mail_router(&pool, Arc::clone(&keys), MailboxKey::parse(key)).with_state(db.clone());
    let off =
        with_delivery(&pool, Arc::new(Some(EmailKey::random().unwrap()))).with_state(db.clone());
    let req = Request::post(PICKUP).body(Body::empty()).unwrap();
    assert_eq!(off.oneshot(req).await.unwrap().status(), 404);
    let email = "local@sample.invalid";
    let address = json!({"email":email});
    let login = json!({"email":email,"password":"only a synthetic test fixture"});
    let mut fields = login.clone();
    fields["display_name"] = json!("صالح");
    fields["locale"] = json!("ar-KW");
    fields["terms_version"] = json!("dev-v1");
    let (ack, _) = call(&app, "POST", "/api/v1/auth/register", "", "", fields, 202).await;
    assert_eq!(ack, json!({"status":"accepted"}));
    // Password login has no bearer challenge.
    let denied = Request::post("/api/v1/auth/login")
        .header("content-type", "application/json")
        .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
        .body(Body::from(login.to_string()))
        .unwrap();
    assert_eq!(app.clone().oneshot(denied).await.unwrap().status(), 401);
    for bad in ["", "Bearer wrong"] {
        call(&app, "POST", PICKUP, bad, "", address.clone(), 401).await;
    }
    call(
        &app,
        "POST",
        PICKUP,
        &operator,
        "",
        json!({"email":"x@example.com"}),
        422,
    )
    .await;
    call(&app, "POST", PICKUP, &operator, "", address.clone(), 404).await;
    super::queue::exercise(&pool, secret, email).await;
    let (old, _) = call(&app, "POST", PICKUP, &operator, "", address.clone(), 200).await;
    call(&app, "POST", PICKUP, &operator, "", address.clone(), 404).await;
    let (missing, _) = call(
        &app,
        "POST",
        RESEND,
        "",
        "",
        json!({"email":"missing@sample.invalid"}),
        202,
    )
    .await;
    assert_eq!(missing, json!({"accepted":true}));
    let (resent, _) = call(
        &app,
        "POST",
        RESEND,
        "",
        "",
        json!({"email":" LOCAL@sample.invalid "}),
        202,
    )
    .await;
    assert_eq!(missing, resent);
    call(&app, "POST", VERIFY, "", "", old, 422).await;
    call(&app, "POST", VERIFY, "", "", json!({"token":"bad"}), 422).await;
    super::queue::ready(&pool, secret).await;
    let (fresh, _) = call(&app, "POST", PICKUP, &operator, "", address.clone(), 200).await;
    let run = || {
        let req = Request::post(VERIFY)
            .header("content-type", "application/json")
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
            .body(Body::from(fresh.to_string()))
            .unwrap();
        app.clone().oneshot(req)
    };
    let (a, b) = tokio::join!(run(), run());
    let mut results = [a.unwrap(), b.unwrap()];
    results.sort_by_key(|r| r.status());
    let [success, rejected] = results;
    assert_eq!(success.status(), 204);
    assert_eq!(success.headers()["cache-control"], "no-store");
    assert!(Uuid::parse_str(success.headers()["x-request-id"].to_str().unwrap()).is_ok());
    assert!(to_bytes(success.into_body(), 1).await.unwrap().is_empty());
    assert_eq!(rejected.status(), 422);
    call(&app, "POST", VERIFY, "", "", fresh, 422).await;
    let (done, _) = call(&app, "POST", RESEND, "", "", address.clone(), 202).await;
    assert_eq!(done, missing);
    call(&app, "POST", PICKUP, &operator, "", address.clone(), 404).await;
    let (pair, _) = call(&app, "POST", "/api/v1/auth/login", "", "", login, 200).await;
    let bearer = format!("Bearer {}", pair["access_token"].as_str().unwrap());
    let (profile, _) = call(&app, "GET", "/api/v1/me", &bearer, "", Value::Null, 200).await;
    assert_eq!(profile["email_verified"], true);
    let (home, _) = call(
        &app,
        "POST",
        ROOT,
        &bearer,
        KEY,
        json!({"name":"بيتنا"}),
        201,
    )
    .await;
    assert_eq!(home["role"], "OWNER");
    super::recovery::exercise(&pool, Arc::clone(&keys), &operator, email, &bearer, &pair).await;
    for _ in 0..2 {
        call(&app, "POST", RESEND, "", "", address.clone(), 202).await;
    }
    let (_, headers) = call(&app, "POST", RESEND, "", "", address, 429).await;
    assert!(
        headers["retry-after"]
            .to_str()
            .unwrap()
            .parse::<u64>()
            .unwrap()
            > 0
    );
    super::security_checks::check(&pool).await;
    super::identity_review::check(&pool).await;
}
