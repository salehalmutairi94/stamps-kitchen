//! One transaction covers the retry record, household and owner membership.
use super::*;

/// The account comes exclusively from the access credential.
pub async fn create_once(
    db: &mut PgConnection,
    token: &Token,
    key: &str,
    name: &str,
) -> Result<Household, Error> {
    if !(16..=128).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_graphic() && b != b',') {
        return Err(Error::InvalidKey);
    }
    let name = checked_name(name)?;
    let mut tx = db.begin().await?;
    let outcome = async {
        let actor = authorize(&mut tx, token).await?;
        // A collision can only serialize unrelated requests. Equality uses the full scoped key.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('sk-create:' || $1::uuid::text,0))",
        )
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        recheck(&mut tx, token, actor).await?;
        // READ COMMITTED gives the waiter a fresh snapshot after the lock.
        sqlx::query(
            "DELETE FROM household.creation_keys WHERE account_id=$1
            AND created_at <= statement_timestamp()-interval '24 hours'",
        )
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        let prior = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT household_id,original_name
            FROM household.creation_keys WHERE account_id=$1 AND key_hash=sha256($2)",
        )
        .bind(actor)
        .bind(key.as_bytes())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((id, original)) = prior {
            if name != original {
                return Err(Error::KeyConflict);
            }
            // Never replay a representation to a removed or demoted creator.
            let mut item = lookup(&mut tx, actor, id).await?;
            if item.role != Role::Owner {
                return Err(Error::Forbidden);
            }
            item.name = original;
            item.revision = 1;
            return Ok(item);
        }
        // The G2 operation uses a savepoint on this connection.
        let item = create(&mut tx, token, name).await?;
        sqlx::query(
            "INSERT INTO household.creation_keys(account_id,key_hash,household_id,original_name)
            VALUES ($1,sha256($2),$3,$4)",
        )
        .bind(actor)
        .bind(key.as_bytes())
        .bind(item.id)
        .bind(name)
        .execute(&mut *tx)
        .await?;
        Ok(item)
    }
    .await;
    finish(tx, outcome).await
}
