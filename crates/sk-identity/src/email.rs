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
    tx.commit().await?;
    Ok(account)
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
