//! Registration and the pending local delivery commit together.
use super::*;
use sk_auth::email::{EmailKey, EmailToken};

pub async fn register_pending(
    db: &mut PgConnection,
    input: Registration<'_>,
    record: PasswordRecord,
    key: &EmailKey,
) -> Result<Uuid, Error> {
    let mut tx = db.begin().await?;
    let email = input.email;
    // register uses a nested SQLx savepoint on this connection.
    let account = register(&mut tx, input, record).await?;
    issue(&mut tx, account, email, key).await?;
    tx.commit().await?;
    Ok(account)
}

async fn issue(
    tx: &mut PgConnection,
    account: Uuid,
    email: &str,
    key: &EmailKey,
) -> Result<(), Error> {
    let nonce = sqlx::query_scalar::<_, Uuid>("SELECT gen_random_uuid()")
        .fetch_one(&mut *tx)
        .await?;
    let digest = key.derive(account.as_bytes(), nonce.as_bytes()).digest();
    let issued = sqlx::query_scalar::<_, bool>(
        "SELECT identity.issue_email_verification($1,lower(btrim($2)),$3)",
    )
    .bind(account)
    .bind(email)
    .bind(&digest.for_storage()[..])
    .fetch_one(&mut *tx)
    .await?;
    if !issued {
        return Err(Error::Database);
    }
    sqlx::query(
        "UPDATE identity.email_verifications SET delivery_nonce=$1
        WHERE account_id=$2 AND token_digest=$3 RETURNING account_id",
    )
    .bind(nonce)
    .bind(account)
    .bind(&digest.for_storage()[..])
    .fetch_one(&mut *tx)
    .await?;
    Ok(())
}

/// Verification updates the account without creating any session.
pub async fn consume(db: &mut PgConnection, token: &EmailToken) -> Result<bool, Error> {
    Ok(
        sqlx::query_scalar("SELECT identity.consume_email_verification($1)")
            .bind(&token.digest().for_storage()[..])
            .fetch_one(db)
            .await?,
    )
}

/// Do not expose eligibility or rotate a challenge on duplicate registration.
pub async fn resend(db: &mut PgConnection, email: &str, key: &EmailKey) -> Result<(), Error> {
    let mut tx = db.begin().await?;
    let id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM identity.accounts
        WHERE email_key=lower(btrim($1)) AND kind='REGISTERED'
        AND disabled_at IS NULL AND verified_at IS NULL FOR UPDATE",
    )
    .bind(email)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(account) = id {
        issue(&mut tx, account, email, key).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Mark the synthetic message delivered once. A restart with another key
/// cannot consume a pending marker or return a token with a mismatched digest.
pub async fn take_local(
    db: &mut PgConnection,
    email: &str,
    key: &EmailKey,
) -> Result<Option<EmailToken>, Error> {
    if !email.ends_with(".invalid") {
        return Ok(None);
    }
    let mut tx = db.begin().await?;
    let account=sqlx::query_scalar::<_,Uuid>("SELECT id FROM identity.accounts
        WHERE email_key=$1 AND kind='REGISTERED' AND disabled_at IS NULL AND verified_at IS NULL FOR UPDATE")
        .bind(email).fetch_optional(&mut *tx).await?;
    let Some(id) = account else { return Ok(None) };
    let nonce = sqlx::query_scalar::<_, Uuid>(
        "SELECT delivery_nonce FROM identity.email_verifications
        WHERE account_id=$1 AND delivery_nonce IS NOT NULL AND mail_state='READY' FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(nonce) = nonce else { return Ok(None) };
    let token = key.derive(id.as_bytes(), nonce.as_bytes());
    let changed = sqlx::query(
        "UPDATE identity.email_verifications SET delivery_nonce=NULL
        WHERE account_id=$1 AND delivery_nonce=$2 AND token_digest=$3
        AND issued_at<=clock_timestamp() AND expires_at>clock_timestamp()",
    )
    .bind(id)
    .bind(nonce)
    .bind(&token.digest().for_storage()[..])
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((changed.rows_affected() == 1).then_some(token))
}
