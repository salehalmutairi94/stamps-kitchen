//! End-to-end invitation checks in a disposable database with three registered accounts.
use super::*;
const ACCEPT: &str = "/api/v1/household-invitations/accept";
const REISSUE: &str = "invitation-reissue-02";
const JOIN: &str = "accept-invitation-01";
const ALT: &str = "accept-invitation-02";

#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn invitation_http() {
    isolated(scenario).await;
}

fn inbox(invite: &Value) -> String {
    format!(
        "/api/v1/dev/household-invitations/{}/token",
        invite["id"].as_str().unwrap()
    )
}

async fn scenario(pool: PgPool) {
    prepare(&pool).await;
    let app = enabled(&pool).with_state(AppState { db: pool.clone() });
    let (owner, a) = account(&app, &pool, "owner@example.invalid").await;
    let (member, b) = account(&app, &pool, "join@example.invalid").await;
    let (_, c) = account(&app, &pool, "other@example.invalid").await;
    let (home, _) = call(&app, "POST", ROOT, &a, KEY, json!({"name":"بيتنا"}), 201).await;
    let id = Uuid::parse_str(home["id"].as_str().unwrap()).unwrap();
    let base = format!("{ROOT}/{id}");
    let path = format!("{base}/invitations");
    let data = json!({"email":" Join@EXAMPLE.invalid ","role":"COOK"});
    let other = json!({"email":"other@example.invalid","role":"EDITOR"});
    call(&app, "POST", &path, "", KEY, data.clone(), 401).await;
    call(&app, "POST", &path, &c, KEY, data.clone(), 404).await;
    call(&app, "POST", &path, &a, "", data.clone(), 400).await;
    call(
        &app,
        "POST",
        &path,
        &a,
        KEY,
        json!({"email":"bad","role":"COOK"}),
        422,
    )
    .await;
    call(
        &app,
        "POST",
        &path,
        &a,
        KEY,
        json!({"email":"join@example.invalid","role":"OWNER"}),
        422,
    )
    .await;
    call(
        &app,
        "POST",
        &path,
        &a,
        KEY,
        json!({"email":"owner@example.invalid","role":"EDITOR"}),
        409,
    )
    .await;
    let ((first, h), (retry, _)) = tokio::join!(
        call(&app, "POST", &path, &a, KEY, data.clone(), 201),
        call(&app, "POST", &path, &a, KEY, data.clone(), 201)
    );
    assert_eq!(first, retry);
    assert_eq!(first.as_object().unwrap().len(), 2);
    assert!(first["expires_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(
        h["location"],
        format!("{path}/{}", first["id"].as_str().unwrap())
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM household.invitations")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    call(&app, "POST", &path, &a, KEY, other.clone(), 409).await;
    let box1 = inbox(&first);
    for wrong in [&a, &c] {
        call(&app, "POST", &box1, wrong, "", Value::Null, 404).await;
    }
    let (old, _) = call(&app, "POST", &box1, &b, "", Value::Null, 200).await;
    let (second, _) = call(&app, "POST", &path, &a, REISSUE, data.clone(), 201).await;
    assert_ne!(first, second);
    call(&app, "POST", &box1, &b, "", Value::Null, 404).await;
    call(&app, "POST", ACCEPT, &b, JOIN, old, 404).await;
    let box2 = inbox(&second);
    let (secret, _) = call(&app, "POST", &box2, &b, "", Value::Null, 200).await;
    call(&app, "POST", ACCEPT, &c, JOIN, secret.clone(), 404).await;
    call(&app, "POST", ACCEPT, &b, "", secret.clone(), 400).await;
    call(&app, "POST", ACCEPT, &b, JOIN, json!({"token":"bad"}), 422).await;
    call(
        &app,
        "POST",
        ACCEPT,
        &b,
        JOIN,
        json!({"token":secret["token"],"role":"EDITOR"}),
        422,
    )
    .await;
    // A late write failure must also roll back the trigger's membership insert.
    sqlx::query("ALTER TABLE household.invitation_keys ADD CONSTRAINT probe CHECK(operation<>'ACCEPT') NOT VALID").execute(&pool).await.unwrap();
    call(&app, "POST", ACCEPT, &b, JOIN, secret.clone(), 503).await;
    call(&app, "GET", &base, &b, "", Value::Null, 404).await;
    sqlx::query("ALTER TABLE household.invitation_keys DROP CONSTRAINT probe")
        .execute(&pool)
        .await
        .unwrap();

    let race = |key: &str| {
        let req = Request::post(ACCEPT)
            .header("authorization", &b)
            .header("idempotency-key", key)
            .header("content-type", "application/json")
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
            .body(Body::from(secret.to_string()))
            .unwrap();
        app.clone().oneshot(req)
    };
    let (left, right) = tokio::join!(race(JOIN), race(ALT));
    let winner = match (
        left.unwrap().status().as_u16(),
        right.unwrap().status().as_u16(),
    ) {
        (200, 404) => JOIN,
        (404, 200) => ALT,
        other => panic!("Unexpected acceptance statuses {other:?}"),
    };
    let (joined, _) = call(&app, "POST", ACCEPT, &b, winner, secret.clone(), 200).await;
    assert_eq!(joined["id"], home["id"]);
    assert_eq!(joined["role"], "COOK");
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM household.memberships WHERE user_id=$1")
            .bind(member)
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    call(&app, "POST", &box2, &b, "", Value::Null, 404).await;
    call(&app, "POST", &path, &b, KEY, other, 403).await;
    call(&app, "POST", &path, &a, "already-joined-001", data, 409).await;
    sqlx::query("DELETE FROM household.memberships WHERE user_id=$1 AND household_id=$2")
        .bind(member)
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    call(&app, "POST", ACCEPT, &b, winner, secret, 404).await;
    // Exercise expiry using a deliberately short-lived test row.
    let token = sk_auth::invitations::DeliveryKey::random()
        .unwrap()
        .derive(Uuid::new_v4().as_bytes());
    sqlx::query("INSERT INTO household.invitations(household_id,invited_by,email_key,role,token_digest,expires_at)
        VALUES ($1,$2,'join@example.invalid','VIEWER',$3,statement_timestamp()+interval '30 milliseconds')")
        .bind(id).bind(owner).bind(&token.digest().for_storage()[..]).execute(&pool).await.unwrap();
    sqlx::query("SELECT pg_sleep(0.06)")
        .execute(&pool)
        .await
        .unwrap();
    let expired = json!({"token":token.expose_for_delivery()});
    call(&app, "POST", ACCEPT, &b, winner, expired.clone(), 409).await;
    call(&app, "POST", ACCEPT, &b, "expired-request-01", expired, 404).await;
    call(&app, "GET", &base, &b, "", Value::Null, 404).await;
    use sqlx::Connection;
    let mut conn = pool.acquire().await.unwrap();
    let mut tx = conn.begin().await.unwrap();
    let error = sqlx::raw_sql(include_str!(
        "../../../../../migrations/20261217011000_household_invitation_keys.down.sql"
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
