//! The database trigger performs the membership insert and invitation transition together.
use super::*;
use sk_auth::invitations::{DeliveryKey, InvitationToken};

pub struct Invitation {
    pub id: Uuid,
    pub expires_at: String,
}

fn assign(role: Role) -> Result<&'static str, Error> {
    Ok(match role {
        Role::Editor => "EDITOR",
        Role::Viewer => "VIEWER",
        Role::Cook => "COOK",
        Role::Shopper => "SHOPPER",
        Role::Owner => return Err(Error::OwnerProtected),
    })
}

// Serialize retries per actor before taking a household lock. Key collisions across
// accounts can delay a request but never change the account-scoped comparisons.
async fn start(db: &mut PgConnection, access: &Token, key: &str) -> Result<Uuid, Error> {
    if !(16..=128).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_graphic() && b != b',') {
        return Err(Error::InvalidKey);
    }
    let actor = authorize(db, access).await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('sk-invite:'||$1::uuid::text,0))")
        .bind(actor)
        .execute(&mut *db)
        .await?;
    recheck(db, access, actor).await?;
    sqlx::query(
        "DELETE FROM household.invitation_keys WHERE account_id=$1
        AND created_at<=statement_timestamp()-interval '24 hours'",
    )
    .bind(actor)
    .execute(db)
    .await?;
    Ok(actor)
}

pub async fn issue(
    db: &mut PgConnection,
    access: &Token,
    house: Uuid,
    key: &str,
    email: &str,
    role: Role,
    delivery: &DeliveryKey,
) -> Result<Invitation, Error> {
    let code = assign(role)?;
    let mut tx = db.begin().await?;
    let outcome=async {
        let actor=start(&mut tx,access,key).await?;
        members::access(&mut tx,access,house,true).await?;
        let prior=sqlx::query_as::<_,(Uuid,bool)>(
            "SELECT i.id,i.household_id=$3 AND i.email_key=$4 AND i.role=$5
             FROM household.invitation_keys k JOIN household.invitations i ON i.id=k.invitation_id
             WHERE k.account_id=$1 AND k.operation='ISSUE' AND k.key_hash=sha256($2)")
            .bind(actor).bind(key.as_bytes()).bind(house).bind(email).bind(code)
            .fetch_optional(&mut *tx).await?;
        let id=match prior{
            Some((_,false))=>return Err(Error::KeyConflict),
            Some((id,true))=>id,
            None=>{
                let existing=sqlx::query_scalar::<_,bool>("SELECT EXISTS(
                    SELECT FROM household.memberships m JOIN identity.accounts a ON m.user_id=a.id
                    WHERE m.household_id=$1 AND a.email_key=$2)")
                    .bind(house).bind(email).fetch_one(&mut *tx).await?;
                if existing{return Err(Error::AlreadyMember)}
                // A deliberate reissue uses a fresh key and invalidates the old token atomically.
                sqlx::query("UPDATE household.invitations SET revoked_at=statement_timestamp()
                    WHERE household_id=$1 AND email_key=$2 AND accepted_at IS NULL AND revoked_at IS NULL")
                    .bind(house).bind(email).execute(&mut *tx).await?;
                let id=sqlx::query_scalar::<_,Uuid>("SELECT uuidv7()").fetch_one(&mut *tx).await?;
                let digest=delivery.derive(id.as_bytes()).digest();
                sqlx::query("INSERT INTO household.invitations(id,household_id,invited_by,email_key,role,token_digest,expires_at)
                    VALUES ($1,$2,$3,$4,$5,$6,statement_timestamp()+interval '24 hours')")
                    .bind(id).bind(house).bind(actor).bind(email).bind(code).bind(&digest.for_storage()[..])
                    .execute(&mut *tx).await?;
                sqlx::query("INSERT INTO household.invitation_keys(account_id,operation,key_hash,invitation_id)
                    VALUES ($1,'ISSUE',sha256($2),$3)")
                    .bind(actor).bind(key.as_bytes()).bind(id).execute(&mut *tx).await?;
                id
            }
        };
        let expires_at=sqlx::query_scalar::<_,String>(
            r#"SELECT to_char(expires_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')
               FROM household.invitations WHERE id=$1 AND invited_by=$2"#)
            .bind(id).bind(actor).fetch_one(&mut *tx).await?;
        Ok(Invitation{id,expires_at})
    }.await;
    finish(tx, outcome).await
}

// Used only by the loopback development delivery adapter.
pub async fn pickup(
    db: &mut PgConnection,
    access: &Token,
    id: Uuid,
    delivery: &DeliveryKey,
) -> Result<InvitationToken, Error> {
    let actor = caller(db, access).await?;
    let token = delivery.derive(id.as_bytes());
    let digest = token.digest();
    sqlx::query(
        "SELECT 1 FROM household.invitations i
        JOIN identity.accounts a ON a.email_key=i.email_key
        JOIN identity.v_valid_access v ON v.account_id=a.id
        JOIN household.households h ON h.id=i.household_id AND h.owner_user_id=i.invited_by
        JOIN household.v_active_memberships m ON m.household_id=h.id AND m.user_id=i.invited_by
        WHERE i.id=$1 AND i.token_digest=$2 AND a.id=$3 AND v.digest=$4
        AND i.accepted_at IS NULL AND i.revoked_at IS NULL AND i.expires_at>statement_timestamp()",
    )
    .bind(id)
    .bind(&digest.for_storage()[..])
    .bind(actor.account_id)
    .bind(&access.digest().for_storage()[..])
    .fetch_optional(db)
    .await?
    .ok_or(Error::InviteUnavailable)?;
    Ok(token)
}

pub async fn accept(
    db: &mut PgConnection,
    access: &Token,
    key: &str,
    token: &InvitationToken,
) -> Result<Household, Error> {
    let digest = token.digest();
    let mut tx = db.begin().await?;
    let outcome=async{
        let actor=start(&mut tx,access,key).await?;
        let prior=sqlx::query_as::<_,(Uuid,bool)>("SELECT i.id,i.token_digest=$3
            FROM household.invitation_keys k JOIN household.invitations i ON k.invitation_id=i.id
            WHERE k.account_id=$1 AND k.operation='ACCEPT' AND k.key_hash=sha256($2)")
            .bind(actor).bind(key.as_bytes()).bind(&digest.for_storage()[..]).fetch_optional(&mut *tx).await?;
        if matches!(prior,Some((_,false))){return Err(Error::KeyConflict)}
        // Resolve the destination without trusting a household or recipient ID from the body.
        let (id,house)=sqlx::query_as::<_,(Uuid,Uuid)>("SELECT i.id,i.household_id
            FROM household.invitations i JOIN identity.accounts a ON a.email_key=i.email_key
            WHERE i.token_digest=$1 AND a.id=$2")
            .bind(&digest.for_storage()[..]).bind(actor).fetch_optional(&mut *tx).await?.ok_or(Error::InviteUnavailable)?;
        sqlx::query("SELECT 1 FROM household.households WHERE id=$1 FOR UPDATE")
            .bind(house).fetch_optional(&mut *tx).await?.ok_or(Error::InviteUnavailable)?;
        sqlx::query("SELECT 1 FROM household.invitations WHERE id=$1 AND household_id=$2 FOR UPDATE")
            .bind(id).bind(house).fetch_optional(&mut *tx).await?.ok_or(Error::InviteUnavailable)?;
        recheck(&mut tx,access,actor).await?;
        if prior.is_some(){
            // Never recreate a removed membership on retry, even after a later rejoin.
            sqlx::query("SELECT 1 FROM household.invitation_keys k
                JOIN household.memberships m ON m.user_id=k.account_id AND m.joined_at=k.member_since
                WHERE k.invitation_id=$1 AND k.account_id=$2 AND k.operation='ACCEPT' AND m.household_id=$3")
                .bind(id).bind(actor).bind(house).fetch_optional(&mut *tx).await?.ok_or(Error::InviteUnavailable)?;
        }else{
            sqlx::query("UPDATE household.invitations i SET accepted_by=$1
                WHERE i.id=$2 AND i.accepted_at IS NULL AND i.revoked_at IS NULL
                AND i.expires_at>statement_timestamp() AND i.token_digest=$3
                AND EXISTS (SELECT FROM household.v_active_memberships m WHERE m.household_id=i.household_id
                    AND m.user_id=i.invited_by AND m.role='OWNER')
                AND NOT EXISTS (SELECT FROM household.memberships m WHERE m.household_id=i.household_id AND m.user_id=$1)
                RETURNING id")
                .bind(actor).bind(id).bind(&digest.for_storage()[..]).fetch_optional(&mut *tx).await?
                .ok_or(Error::InviteUnavailable)?;
            sqlx::query("INSERT INTO household.invitation_keys(account_id,operation,key_hash,invitation_id,member_since)
                SELECT $1,'ACCEPT',sha256($2),$3,joined_at FROM household.memberships
                WHERE user_id=$1 AND household_id=$4 RETURNING account_id")
                .bind(actor).bind(key.as_bytes()).bind(id).bind(house).fetch_one(&mut *tx).await?;
        }
        lookup(&mut tx,actor,house).await
    }.await;
    finish(tx, outcome).await
}
