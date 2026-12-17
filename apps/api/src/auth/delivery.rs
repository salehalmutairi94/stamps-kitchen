//! Debug loopback mailbox only. No network provider or plaintext token storage.
use sk_auth::email::EmailKey;
use sqlx::PgPool;
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub(super) enum Provider {
    Local,
    // Explicit failure injection for retry tests.
    Unavailable,
}

impl Provider {
    fn prepare(self, locale: &str) -> Option<&'static str> {
        match (self, locale) {
            (Self::Local, "ar-KW") => Some(
                "ستامبس كيتشن | تأكيد البريد الإلكتروني\nرمز التحقق هو {token}\nينتهي مفعوله بعد ٣٠ دقيقة من طلبه.",
            ),
            (Self::Local, "en") => Some(
                "Stamps Kitchen | Verify your email\nVerification code: {token}\nExpires 30 minutes after the request.",
            ),
            _ => None,
        }
    }
}

pub(super) fn configure(pool: &PgPool, mailbox: bool) -> Arc<Option<EmailKey>> {
    let provider = match std::env::var("SK_DEV_EMAIL_PROVIDER").as_deref() {
        Ok("local") | Err(std::env::VarError::NotPresent) => Provider::Local,
        Ok("unavailable") => Provider::Unavailable,
        _ => return Arc::new(None),
    };
    let key = match std::env::var("SK_DEV_DELIVERY_KEY") {
        Ok(value) if std::env::var("SK_DEV_MAILBOX_KEY").ok().as_ref() != Some(&value) => {
            EmailKey::from_local_secret(value)
        }
        Err(std::env::VarError::NotPresent) => EmailKey::random().ok(),
        _ => None,
    };
    let key = Arc::new(key);
    if mailbox && cfg!(debug_assertions) && key.is_some() {
        let keys = Arc::clone(&key);
        let db = pool.clone();
        tokio::spawn(async move {
            let Some(secret) = keys.as_ref().as_ref() else {
                return;
            };
            while !db.is_closed() {
                let resets = super::recovery::tick(&db, secret, provider).await;
                let pause = match tick(&db, secret, provider).await {
                    Ok(false) if matches!(resets, Ok(true)) => 20,
                    Ok(false) if resets.is_err() => 5000,
                    Ok(true) => 20,
                    Ok(false) => 500,
                    Err(_) => 5000,
                };
                tokio::time::sleep(Duration::from_millis(pause)).await;
            }
        });
    }
    key
}

// Only local transactional writes under this lock. Never add network IO here.
pub(super) async fn tick(
    pool: &PgPool,
    key: &EmailKey,
    provider: Provider,
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let row: Option<(Uuid, Uuid, String, Vec<u8>)> = sqlx::query_as(
        "SELECT v.account_id,v.delivery_nonce,a.locale,v.token_digest
         FROM identity.email_verifications v JOIN identity.accounts a ON a.id=v.account_id
         WHERE a.kind='REGISTERED' AND a.disabled_at IS NULL AND a.verified_at IS NULL
         AND a.email_key LIKE '%.invalid'
         AND ((v.mail_state='QUEUED' AND v.mail_due<=statement_timestamp())
              OR (v.mail_state IN ('QUEUED','READY') AND v.expires_at<=statement_timestamp()))
         ORDER BY v.mail_due NULLS FIRST,v.account_id LIMIT 1 FOR UPDATE OF v SKIP LOCKED",
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some((id, nonce, locale, digest)) = row else {
        tx.commit().await?;
        return Ok(false);
    };
    let token = key.derive(id.as_bytes(), nonce.as_bytes());
    let matches = &token.digest().for_storage()[..] == digest.as_slice();
    let template = provider.prepare(&locale);
    // Recheck the database clock at finalization. Delays are 5, 10, 20 and 40 s.
    sqlx::query(
        "WITH t AS MATERIALIZED (SELECT clock_timestamp() AS ts),
         decision AS (
           SELECT ts,CASE WHEN expires_at<=ts THEN 'EXPIRED'
                          WHEN NOT $3 THEN 'FAILED'
                          WHEN $4::text IS NOT NULL THEN 'READY'
                          WHEN mail_attempts>=4 THEN 'FAILED'
                          ELSE 'QUEUED' END AS outcome
           FROM identity.email_verifications CROSS JOIN t WHERE account_id=$1
         )
         UPDATE identity.email_verifications v SET
           mail_state=outcome,
           mail_attempts=mail_attempts+CASE WHEN outcome='EXPIRED' THEN 0 ELSE 1 END,
           mail_due=CASE WHEN outcome='QUEUED' THEN
             least(expires_at,ts+interval '5 seconds'*(1 << mail_attempts)) END,
           mail_template=CASE WHEN outcome='READY' THEN $4 END,
           mail_ready_at=CASE WHEN outcome='READY' THEN ts END
         FROM decision WHERE v.account_id=$1 AND delivery_nonce=$2",
    )
    .bind(id)
    .bind(nonce)
    .bind(matches)
    .bind(template)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_templates() {
        for (locale, expected) in [("ar-KW", "تأكيد"), ("en", "Verify")] {
            let text = Provider::Local.prepare(locale).unwrap();
            assert!(text.contains(expected));
            assert_eq!(text.matches("{token}").count(), 1);
            assert!(Provider::Unavailable.prepare(locale).is_none());
        }
        assert!(Provider::Local.prepare("unknown").is_none());
    }
}
