//! Account first, then session, then token. All paths recheck after lock waits.
use super::{Error, Issued, resolve};
use sk_auth::{Purpose, Token};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

async fn lock(db: &mut PgConnection, account: Uuid, session: Uuid) -> Result<(), Error> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM identity.accounts WHERE id=$1 AND kind='REGISTERED'
        AND disabled_at IS NULL AND verified_at<=statement_timestamp() FOR UPDATE",
    )
    .bind(account)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(Error::Denied)?;
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM identity.sessions WHERE id=$1 AND account_id=$2
        AND kind='REGISTERED' AND revoked_at IS NULL FOR UPDATE",
    )
    .bind(session)
    .bind(account)
    .fetch_optional(db)
    .await?
    .ok_or(Error::Denied)?;
    Ok(())
}

/// Own the outer transaction so an HTTP denial cannot undo a replay revocation.
pub async fn rotate(
    pool: &PgPool,
    token: &Token,
    access_seconds: i32,
) -> Result<(Issued, i32), Error> {
    if token.purpose() != Purpose::Refresh {
        return Err(Error::Denied);
    }
    if access_seconds <= 0 {
        return Err(Error::InvalidLifetime);
    }
    let digest = token.digest();
    let mut tx = pool.begin().await?;
    // Initial lookup is routing only. Re-read consumption in a fresh statement.
    let (aid,sid)=sqlx::query_as::<_,(Uuid,Uuid)>(
        "SELECT s.account_id,s.id FROM identity.tokens t JOIN identity.sessions s ON s.id=t.session_id
         WHERE t.digest=$1 AND t.purpose='REFRESH' AND t.kind='REGISTERED'")
        .bind(&digest.for_storage()[..]).fetch_optional(&mut *tx).await?.ok_or(Error::Denied)?;
    lock(&mut tx, aid, sid).await?;
    let replay = sqlx::query_scalar::<_, bool>(
        "SELECT consumed_at IS NOT NULL FROM identity.tokens
         WHERE digest=$1 AND session_id=$2 AND purpose='REFRESH' FOR UPDATE",
    )
    .bind(&digest.for_storage()[..])
    .bind(sid)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::Denied)?;
    if replay {
        super::revoke(&mut tx, aid, sid).await?;
        tx.commit().await?;
        return Err(Error::Denied);
    }
    let used = sqlx::query(
        "UPDATE identity.tokens SET consumed_at=statement_timestamp()
         WHERE digest=$1 AND session_id=$2 AND consumed_at IS NULL
         AND issued_at<=statement_timestamp() AND expires_at>statement_timestamp()",
    )
    .bind(&digest.for_storage()[..])
    .bind(sid)
    .execute(&mut *tx)
    .await?;
    if used.rows_affected() != 1 {
        return Err(Error::Denied);
    }
    let access = Token::issue(Purpose::Access)?;
    let refresh = Token::issue(Purpose::Refresh)?;
    // Invalidate the previous access credential and retain refresh history.
    sqlx::query("DELETE FROM identity.tokens WHERE session_id=$1 AND purpose='ACCESS'")
        .bind(sid)
        .execute(&mut *tx)
        .await?;
    let issued = sqlx::query_as::<_, (String, i32)>(
        "WITH live AS (
            UPDATE identity.sessions SET last_used_at=statement_timestamp()
            WHERE id=$1 AND created_at<=statement_timestamp() AND revoked_at IS NULL
              AND expires_at>=statement_timestamp()+interval '1 second'
            RETURNING id,kind,expires_at,last_used_at
        )
        INSERT INTO identity.tokens(session_id,kind,purpose,digest,issued_at,expires_at)
        SELECT id,kind,'ACCESS',$2::bytea,last_used_at,
            least(expires_at,last_used_at+make_interval(secs=>$4::int)) FROM live
        UNION ALL SELECT id,kind,'REFRESH',$3::bytea,last_used_at,expires_at FROM live
        RETURNING purpose,floor(extract(epoch FROM expires_at-issued_at))::int",
    )
    .bind(sid)
    .bind(&access.digest().for_storage()[..])
    .bind(&refresh.digest().for_storage()[..])
    .bind(access_seconds)
    .fetch_all(&mut *tx)
    .await?;
    if issued.is_empty() {
        return Err(Error::Denied);
    }
    if issued.len() != 2 {
        return Err(Error::Database);
    }
    let ttl = issued
        .into_iter()
        .find(|(p, _)| p == "ACCESS")
        .ok_or(Error::Database)?
        .1;
    tx.commit().await?;
    Ok((
        Issued {
            session_id: sid,
            access,
            refresh,
        },
        ttl,
    ))
}

#[derive(Clone, Copy)]
pub enum Scope {
    Current,
    All,
}

/// Recheck the bearer under lock so a concurrently rotated access token cannot log out a user.
pub async fn logout(pool: &PgPool, access: &Token, scope: Scope) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
    let p = resolve(&mut tx, access).await?.ok_or(Error::Denied)?;
    lock(&mut tx, p.account_id, p.session_id).await?;
    if resolve(&mut tx, access).await?.as_ref() != Some(&p) {
        return Err(Error::Denied);
    }
    let rows = sqlx::query(
        "UPDATE identity.sessions SET revoked_at=statement_timestamp()
        WHERE account_id=$1 AND revoked_at IS NULL AND ($2 OR id=$3)",
    )
    .bind(p.account_id)
    .bind(matches!(scope, Scope::All))
    .bind(p.session_id)
    .execute(&mut *tx)
    .await?;
    if rows.rows_affected() == 0 {
        return Err(Error::Denied);
    }
    tx.commit().await?;
    Ok(())
}
