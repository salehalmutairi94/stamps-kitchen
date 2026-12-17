use super::*;
const LIST: &str = "/api/v1/me/sessions";
const REVOKE: &str = "/api/v1/me/sessions/revoke";
const CHANGE: &str = "/api/v1/me/password";
const DISABLE: &str = "/api/v1/me/deactivate";
const OLD: &str = "a synthetic passphrase only";
const NEW: &str = "different synthetic passphrase only";

async fn login(app: &Router, email: &str, password: &str) -> String {
    let (pair, _) = call(
        app,
        "POST",
        "/api/v1/auth/login",
        "",
        "",
        json!({"email":email,"password":password}),
        200,
    )
    .await;
    format!("Bearer {}", pair["access_token"].as_str().unwrap())
}
async fn sessions(app: &Router, bearer: &str) -> Value {
    let (value, _) = call(app, "GET", LIST, bearer, "", Value::Null, 200).await;
    assert_eq!(value["sessions"][0]["current"], true);
    assert!(value["sessions"][0].get("digest").is_none());
    value
}
pub(super) async fn check(pool: &PgPool) {
    let app = with_delivery(pool, Arc::new(Some(EmailKey::random().unwrap())))
        .with_state(AppState { db: pool.clone() });
    let email = "manager@sample.invalid";
    let (id, a) = account(&app, pool, email).await;
    let (_, b) = account(&app, pool, "second@sample.invalid").await;
    call(&app, "GET", LIST, "", "", Value::Null, 401).await;
    let foreign = sessions(&app, &b).await;
    call(
        &app,
        "POST",
        REVOKE,
        &a,
        "",
        json!({"session_id":foreign["sessions"][0]["session_id"]}),
        204,
    )
    .await;
    sessions(&app, &b).await;
    let other = login(&app, email, OLD).await;
    let both = sessions(&app, &a).await;
    assert_eq!(both["sessions"].as_array().unwrap().len(), 2);
    let target = json!({"session_id":both["sessions"][1]["session_id"]});
    for _ in 0..2 {
        call(&app, "POST", REVOKE, &a, "", target.clone(), 204).await;
    }
    call(&app, "GET", LIST, &other, "", Value::Null, 401).await;
    let disable = json!({"current_password":OLD,"confirm_deactivation":true});
    call(
        &app,
        "POST",
        ROOT,
        &b,
        KEY,
        json!({"name":"Protected"}),
        201,
    )
    .await;
    let (blocked, _) = call(&app, "POST", DISABLE, &b, "", disable.clone(), 409).await;
    assert_eq!(blocked["code"], "TRANSFER_OWNERSHIP_FIRST");
    sessions(&app, &b).await;
    call(
        &app,
        "POST",
        CHANGE,
        &a,
        "",
        json!({"current_password":OLD,"new_password":OLD}),
        422,
    )
    .await;
    call(
        &app,
        "POST",
        CHANGE,
        &a,
        "",
        json!({"current_password":"wrong synthetic secret","new_password":NEW}),
        401,
    )
    .await;
    call(
        &app,
        "POST",
        "/api/v1/auth/password/forgot",
        "",
        "",
        json!({"email":email}),
        202,
    )
    .await;
    let pending = || {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT FROM identity.password_resets WHERE account_id=$1)",
        )
        .bind(id)
        .fetch_one(pool)
    };
    assert!(pending().await.unwrap());
    call(
        &app,
        "POST",
        CHANGE,
        &a,
        "",
        json!({"current_password":OLD,"new_password":NEW}),
        204,
    )
    .await;
    assert!(!pending().await.unwrap());
    call(&app, "GET", LIST, &a, "", Value::Null, 401).await;
    // A fresh router isolates the next rate-limit window.
    let app = with_delivery(pool, Arc::new(Some(EmailKey::random().unwrap())))
        .with_state(AppState { db: pool.clone() });
    let fresh = login(&app, email, NEW).await;
    call(
        &app,
        "POST",
        DISABLE,
        &fresh,
        "",
        json!({"current_password":NEW,"confirm_deactivation":false}),
        422,
    )
    .await;
    call(
        &app,
        "POST",
        DISABLE,
        &fresh,
        "",
        json!({"current_password":NEW,"confirm_deactivation":true}),
        204,
    )
    .await;
    call(&app, "GET", LIST, &fresh, "", Value::Null, 401).await;
    assert!(sqlx::query_scalar::<_,bool>("SELECT disabled_at IS NOT NULL AND NOT EXISTS(SELECT FROM identity.sessions WHERE account_id=$1 AND revoked_at IS NULL) FROM identity.accounts WHERE id=$1").bind(id).fetch_one(pool).await.unwrap());
    sessions(&app, &b).await;
}
