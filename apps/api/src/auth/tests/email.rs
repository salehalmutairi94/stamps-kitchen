//! Test-only access to the same delivery key used by the isolated router.
use super::*;
use sqlx::Connection;

pub(super) async fn failure_probe(app: &Router, db: &PgPool) {
    sqlx::query("ALTER TABLE identity.email_verifications ADD CONSTRAINT fail_delivery CHECK(delivery_nonce IS NULL)")
        .execute(db).await.unwrap();
    call(app, "register", registration().to_string(), 1, 503).await;
    let counts:(i64,i64,i64)=sqlx::query_as("SELECT (SELECT count(*) FROM identity.accounts),
        (SELECT count(*) FROM identity.passwords),(SELECT count(*) FROM identity.email_verifications)")
        .fetch_one(db).await.unwrap();
    assert_eq!(counts, (0, 0, 0));
    sqlx::query("ALTER TABLE identity.email_verifications DROP CONSTRAINT fail_delivery")
        .execute(db)
        .await
        .unwrap();
}

pub(super) async fn pending(db: &PgPool) -> (Uuid, Uuid) {
    sqlx::query_as(
        "SELECT a.id,v.delivery_nonce FROM identity.accounts a
        JOIN identity.email_verifications v ON v.account_id=a.id
        WHERE a.email_key='case@sample.invalid' AND a.locale='ar-KW' AND a.verified_at IS NULL",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

pub(super) async fn verify(db: &PgPool, key: &EmailKey, original: (Uuid, Uuid)) {
    let (id, nonce) = pending(db).await;
    assert_eq!(original, (id, nonce));
    let mut conn = db.acquire().await.unwrap();
    let mut tx = conn.begin().await.unwrap();
    let error = sqlx::raw_sql(include_str!(
        "../../../../../migrations/20261217034500_email_delivery.down.sql"
    ))
    .execute(&mut *tx)
    .await
    .unwrap_err();
    assert_eq!(
        error.as_database_error().unwrap().code().as_deref(),
        Some("P0001")
    );
    tx.rollback().await.unwrap();
    // A replacement through H1 clears the stale delivery marker.
    let mut tx = conn.begin().await.unwrap();
    assert!(sqlx::query_scalar::<_,bool>("SELECT identity.issue_email_verification($1,'case@sample.invalid',sha256(uuid_send(uuidv7())))")
        .bind(id).fetch_one(&mut *tx).await.unwrap());
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT delivery_nonce IS NULL FROM identity.email_verifications WHERE account_id=$1"
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .unwrap()
    );
    tx.rollback().await.unwrap();
    let wrong = EmailKey::random()
        .unwrap()
        .derive(id.as_bytes(), nonce.as_bytes());
    assert!(
        !sk_identity::email::consume(&mut conn, &wrong)
            .await
            .unwrap()
    );
    let token = key.derive(id.as_bytes(), nonce.as_bytes());
    let parsed = sk_auth::email::EmailToken::parse(token.expose_for_delivery().into()).unwrap();
    assert!(
        sk_identity::email::consume(&mut conn, &parsed)
            .await
            .unwrap()
    );
    assert!(
        !sk_identity::email::consume(&mut conn, &parsed)
            .await
            .unwrap()
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM identity.email_verifications")
            .fetch_one(&mut *conn)
            .await
            .unwrap(),
        0
    );
    conn.close().await.unwrap();
}
