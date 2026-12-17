use crate::auth::delivery::{Provider, tick};
use sk_auth::email::EmailKey;
use sqlx::PgPool;

async fn state(pool: &PgPool) -> (String, i32) {
    sqlx::query_as("SELECT mail_state,mail_attempts FROM identity.email_verifications")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn due(pool: &PgPool) {
    sqlx::query("UPDATE identity.email_verifications SET mail_due=clock_timestamp() WHERE mail_state='QUEUED'")
        .execute(pool).await.unwrap();
}

pub(super) async fn exercise(pool: &PgPool, key: &EmailKey, email: &str) {
    let resend = || async {
        let mut conn = pool.acquire().await.unwrap();
        sk_identity::email::resend(&mut conn, email, key)
            .await
            .unwrap();
    };
    assert_eq!(state(pool).await, ("QUEUED".into(), 0));
    let wrong = EmailKey::random().unwrap();
    assert!(tick(pool, &wrong, Provider::Local).await.unwrap());
    assert_eq!(state(pool).await, ("FAILED".into(), 1));
    resend().await;
    sqlx::query("UPDATE identity.email_verifications SET issued_at=now()-interval '31 minutes',expires_at=now()-interval '1 minute'")
        .execute(pool).await.unwrap();
    assert!(tick(pool, key, Provider::Local).await.unwrap());
    assert_eq!(state(pool).await, ("EXPIRED".into(), 0));
    resend().await;
    for n in 1..=5 {
        due(pool).await;
        assert!(tick(pool, key, Provider::Unavailable).await.unwrap());
        if n < 5 {
            assert_eq!(state(pool).await, ("QUEUED".into(), n));
            assert!(!tick(pool, key, Provider::Local).await.unwrap());
        }
    }
    assert_eq!(state(pool).await, ("FAILED".into(), 5));
    resend().await;
    assert_eq!(state(pool).await, ("QUEUED".into(), 0));
    let (a, b) = tokio::join!(
        tick(pool, key, Provider::Local),
        tick(pool, key, Provider::Local)
    );
    assert_ne!(a.unwrap(), b.unwrap());
    assert_eq!(state(pool).await, ("READY".into(), 1));
    assert!(
        sqlx::query_scalar::<_, bool>(
            "SELECT mail_template LIKE '%تأكيد%' FROM identity.email_verifications"
        )
        .fetch_one(pool)
        .await
        .unwrap()
    );
    // Replacing an unread ready message must also hide it.
    resend().await;
    assert_eq!(state(pool).await, ("QUEUED".into(), 0));
    ready(pool, key).await;
}

pub(super) async fn ready(pool: &PgPool, key: &EmailKey) {
    assert!(tick(pool, key, Provider::Local).await.unwrap());
    assert!(!tick(pool, key, Provider::Local).await.unwrap());
}
