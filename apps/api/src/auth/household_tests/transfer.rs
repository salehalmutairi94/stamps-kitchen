//! Exercise ownership, retries and isolation through the authenticated router.
use super::*;
use sqlx::Connection;

#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn transfer_http() {
    isolated(scenario).await
}

async fn state(pool: &PgPool, id: Uuid) -> (Uuid, i64, i64, i64, i64) {
    sqlx::query_as("SELECT h.owner_user_id,h.revision,
        (SELECT count(*) FROM household.memberships WHERE household_id=h.id AND role='OWNER' AND user_id=h.owner_user_id),
        (SELECT count(*) FROM household.invitations WHERE household_id=h.id AND revoked_at IS NULL AND accepted_at IS NULL),
        (SELECT count(*) FROM household.transfer_keys WHERE household_id=h.id)
        FROM household.households h WHERE id=$1").bind(id).fetch_one(pool).await.unwrap()
}

async fn scenario(pool: PgPool) {
    prepare(&pool).await;
    let app = enabled(&pool).with_state(AppState { db: pool.clone() });
    let (owner, a) = account(&app, &pool, "owner@example.invalid").await;
    let (member, b) = account(&app, &pool, "next@example.invalid").await;
    let (other, c) = account(&app, &pool, "other@example.invalid").await;
    let mut homes = Vec::new();
    for key in [KEY, "second-house-key-02"] {
        let (home, _) = call(&app, "POST", ROOT, &a, key, json!({"name":"بيتنا"}), 201).await;
        let id = Uuid::parse_str(home["id"].as_str().unwrap()).unwrap();
        sqlx::query(
            "INSERT INTO household.memberships(household_id,user_id,role) VALUES ($1,$2,'EDITOR')",
        )
        .bind(id)
        .bind(member)
        .execute(&pool)
        .await
        .unwrap();
        let (invite, _) = call(
            &app,
            "POST",
            &format!("{ROOT}/{id}/invitations"),
            &a,
            key,
            json!({"email":"other@example.invalid","role":"COOK"}),
            201,
        )
        .await;
        let inbox = format!(
            "/api/v1/dev/household-invitations/{}/token",
            invite["id"].as_str().unwrap()
        );
        let (secret, _) = call(&app, "POST", &inbox, &c, "", Value::Null, 200).await;
        homes.push((id, secret));
    }
    let (first, secret) = homes.remove(0);
    let (second, second_secret) = homes.remove(0);
    let base = format!("{ROOT}/{first}");
    let path = format!("{base}/ownership-transfer");
    let alt = format!("{ROOT}/{second}/ownership-transfer");
    let data = json!({"new_owner_user_id":member.to_string()});
    let back = json!({"new_owner_user_id":owner.to_string()});
    let third = json!({"new_owner_user_id":other.to_string()});
    for (auth, key, body, status) in [
        ("", KEY, data.clone(), 401),
        (&a, "", data.clone(), 400),
        (&a, "short", data.clone(), 400),
        (&a, KEY, json!({"new_owner_user_id":"invalid"}), 422),
        (&a, KEY, back.clone(), 409),
        (&b, KEY, back.clone(), 403),
        (&c, KEY, data.clone(), 404),
        (&a, KEY, third.clone(), 404),
    ] {
        call(&app, "POST", &path, auth, key, body, status).await;
    }
    for update in ["disabled_at=now()", "disabled_at=NULL,verified_at=NULL"] {
        sqlx::query(&format!(
            "UPDATE identity.accounts SET {update} WHERE id=$1"
        ))
        .bind(member)
        .execute(&pool)
        .await
        .unwrap();
        call(&app, "POST", &path, &a, KEY, data.clone(), 409).await;
    }
    sqlx::query("UPDATE identity.accounts SET verified_at=now() WHERE id=$1")
        .bind(member)
        .execute(&pool)
        .await
        .unwrap();
    // Fail after role changes and invitation revocation to verify atomic rollback.
    sqlx::query("ALTER TABLE household.transfer_keys ADD CONSTRAINT probe CHECK(false) NOT VALID")
        .execute(&pool)
        .await
        .unwrap();
    call(&app, "POST", &path, &a, KEY, data.clone(), 503).await;
    assert_eq!(state(&pool, first).await, (owner, 1, 1, 1, 0));
    assert_eq!(
        call(&app, "GET", &base, &b, "", Value::Null, 200).await.0["role"],
        "EDITOR"
    );
    sqlx::query("ALTER TABLE household.transfer_keys DROP CONSTRAINT probe")
        .execute(&pool)
        .await
        .unwrap();
    let ((result, h), (retry, r)) = tokio::join!(
        call(&app, "POST", &path, &a, KEY, data.clone(), 200),
        call(&app, "POST", &path, &a, KEY, data.clone(), 200)
    );
    assert_eq!(result, retry);
    assert_eq!(h["etag"], r["etag"]);
    assert_eq!(result["role"], "VIEWER");
    assert_eq!(state(&pool, first).await, (member, 2, 1, 0, 1));
    assert_eq!(state(&pool, second).await, (owner, 1, 1, 1, 0));
    assert_eq!(
        call(&app, "GET", &base, &b, "", Value::Null, 200).await.0["role"],
        "OWNER"
    );
    call(&app, "POST", &path, &a, KEY, third.clone(), 409).await;
    call(&app, "POST", &alt, &a, KEY, data.clone(), 409).await;
    call(
        &app,
        "POST",
        &path,
        &a,
        "unauthorized-try-01",
        data.clone(),
        403,
    )
    .await;
    let accept = "/api/v1/household-invitations/accept";
    call(&app, "POST", accept, &c, KEY, secret, 404).await;
    call(&app, "POST", accept, &c, KEY, second_secret, 200).await;
    // The same key belongs to a separate namespace for the next owner.
    call(&app, "POST", &path, &b, KEY, back, 200).await;
    call(&app, "POST", &path, &a, KEY, data.clone(), 409).await;
    assert_eq!(state(&pool, first).await, (owner, 3, 1, 0, 2));
    // Two distinct successors compete for the other household.
    let race = |key: &str, body: &Value| {
        let req = Request::post(&alt)
            .header("authorization", &a)
            .header("idempotency-key", key)
            .header("content-type", "application/json")
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
            .body(Body::from(body.to_string()))
            .unwrap();
        app.clone().oneshot(req)
    };
    let (l, r) = tokio::join!(
        race("transfer-race-key-1", &data),
        race("transfer-race-key-2", &third)
    );
    let winner = match (l.unwrap().status().as_u16(), r.unwrap().status().as_u16()) {
        (200, 403) => member,
        (403, 200) => other,
        pair => panic!("Unexpected transfer statuses {pair:?}"),
    };
    assert_eq!(state(&pool, second).await, (winner, 2, 1, 0, 1));
    // The down script must refuse a rollback while live receipts exist.
    let mut conn = pool.acquire().await.unwrap();
    let mut tx = conn.begin().await.unwrap();
    let err = sqlx::raw_sql(include_str!(
        "../../../../../migrations/20261217013500_household_transfer_keys.down.sql"
    ))
    .execute(&mut *tx)
    .await
    .unwrap_err();
    assert_eq!(
        err.as_database_error().unwrap().code().as_deref(),
        Some("P0001")
    );
    tx.rollback().await.unwrap();
    conn.close().await.unwrap();
    // Once the receipt expires, the current owner can intentionally reuse the key.
    sqlx::query("UPDATE household.transfer_keys SET created_at=now()-interval '25 hours' WHERE household_id=$1 AND account_id=$2")
        .bind(first).bind(owner).execute(&pool).await.unwrap();
    call(&app, "POST", &path, &a, KEY, data, 200).await;
    assert_eq!(state(&pool, first).await, (member, 4, 1, 0, 2));
}
