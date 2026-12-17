//! Ownership changes for registered members. Use PostgreSQL READ COMMITTED.
use super::*;

fn valid_key(key: &str) -> bool {
    (16..=128).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic() && b != b',')
}

/// A committed retry is a read for the former owner. Never run a transfer twice.
pub async fn transfer(
    db: &mut PgConnection,
    token: &Token,
    house: Uuid,
    target: Uuid,
    key: &str,
) -> Result<Household, Error> {
    if !valid_key(key) {
        return Err(Error::InvalidKey);
    }
    let mut tx = db.begin().await?;
    let outcome = async {
        let actor = authorize(&mut tx, token).await?;
        // Serialize this caller's keys across households. Hash collisions only cause waiting.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('sk-transfer:'||$1::uuid::text,0))",
        )
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        recheck(&mut tx, token, actor).await?;
        sqlx::query(
            "DELETE FROM household.transfer_keys WHERE account_id=$1
            AND created_at<=statement_timestamp()-interval '24 hours'",
        )
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        let prior = sqlx::query_scalar::<_, bool>(
            "SELECT household_id=$3 AND new_owner_user_id=$4 FROM household.transfer_keys
             WHERE account_id=$1 AND key_hash=sha256($2)",
        )
        .bind(actor)
        .bind(key.as_bytes())
        .bind(house)
        .bind(target)
        .fetch_optional(&mut *tx)
        .await?;
        if prior == Some(false) {
            return Err(Error::KeyConflict);
        }

        // Check scope before locking any target. The authoritative check follows the lock wait.
        let visible = lookup(&mut tx, actor, house).await?;
        if prior.is_none() {
            if visible.role != Role::Owner {
                return Err(Error::Forbidden);
            }
            if target == actor {
                return Err(Error::SelfTransfer);
            }
            // Hold recipient eligibility stable through commit. Scope the lookup to this household.
            let eligible = sqlx::query_scalar::<_, bool>(
                "SELECT a.kind='REGISTERED' AND a.disabled_at IS NULL
                 AND coalesce(a.verified_at<=statement_timestamp(),false)
                 FROM identity.accounts a JOIN household.memberships m ON m.user_id=a.id
                 WHERE m.household_id=$1 AND a.id=$2 FOR SHARE OF a",
            )
            .bind(house)
            .bind(target)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::NotFound)?;
            if !eligible {
                return Err(Error::MemberUnavailable);
            }
        }
        let owner = sqlx::query_scalar::<_, Uuid>(
            "SELECT owner_user_id FROM household.households WHERE id=$1 FOR UPDATE",
        )
        .bind(house)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
        // Use deterministic user order for the two membership locks.
        let rows = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT user_id,role FROM household.memberships
             WHERE household_id=$1 AND user_id IN ($2,$3) ORDER BY user_id FOR UPDATE",
        )
        .bind(house)
        .bind(actor)
        .bind(target)
        .fetch_all(&mut *tx)
        .await?;
        recheck(&mut tx, token, actor).await?;
        let (_, role) = rows.iter().find(|r| r.0 == actor).ok_or(Error::NotFound)?;
        if prior.is_some() {
            // joined_at distinguishes removal/rejoin. The owner's revision also detects
            // a transfer away and back, even when the owner ID happens to match again.
            let current = sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT FROM household.transfer_keys k
                 JOIN household.memberships old_m ON old_m.household_id=k.household_id
                    AND old_m.user_id=k.account_id AND old_m.joined_at=k.member_since
                 JOIN household.memberships new_m ON new_m.household_id=k.household_id
                    AND new_m.user_id=k.new_owner_user_id AND new_m.role='OWNER'
                    AND new_m.revision=k.owner_revision
                 WHERE k.account_id=$1 AND k.key_hash=sha256($2))",
            )
            .bind(actor)
            .bind(key.as_bytes())
            .fetch_one(&mut *tx)
            .await?;
            if owner != target || !current {
                return Err(Error::TransferSuperseded);
            }
            return lookup(&mut tx, actor, house).await;
        }
        if owner != actor || role != "OWNER" {
            return Err(Error::Forbidden);
        }
        if rows.len() != 2 {
            return Err(Error::NotFound);
        }
        // G1 enforces a unique OWNER immediately and the matching owner FK at commit.
        sqlx::query(
            "UPDATE household.memberships SET role='VIEWER'
            WHERE household_id=$1 AND user_id=$2 AND role='OWNER' RETURNING user_id",
        )
        .bind(house)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await?;
        let version = sqlx::query_scalar::<_, i64>(
            "UPDATE household.memberships SET role='OWNER'
            WHERE household_id=$1 AND user_id=$2 AND role<>'OWNER' RETURNING revision",
        )
        .bind(house)
        .bind(target)
        .fetch_one(&mut *tx)
        .await?;
        // The existing household trigger increments revision and revokes open invites.
        sqlx::query(
            "UPDATE household.households SET owner_user_id=$2
            WHERE id=$1 AND owner_user_id=$3 RETURNING id",
        )
        .bind(house)
        .bind(target)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO household.transfer_keys
            (account_id,key_hash,household_id,new_owner_user_id,member_since,owner_revision)
            SELECT $1,sha256($2),$3,$4,joined_at,$5 FROM household.memberships
            WHERE household_id=$3 AND user_id=$1 RETURNING account_id",
        )
        .bind(actor)
        .bind(key.as_bytes())
        .bind(house)
        .bind(target)
        .bind(version)
        .fetch_one(&mut *tx)
        .await?;
        lookup(&mut tx, actor, house).await
    }
    .await;
    finish(tx, outcome).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfer_key_boundaries() {
        for size in [16, 128] {
            assert!(valid_key(&"a".repeat(size)))
        }
        for size in [0, 15, 129] {
            assert!(!valid_key(&"a".repeat(size)))
        }
        for raw in [
            "0123456789abcdef,xyz",
            "0123456789abcdef xyz",
            "0123456789abcdef\n",
        ] {
            assert!(!valid_key(raw))
        }
    }
}
