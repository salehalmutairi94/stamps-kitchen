//! Registered households. The access credential is the only source of caller identity.
pub mod creation;
pub mod invitations;
pub mod members;
pub mod transfer;

use sk_auth::Token;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Unauthorized,
    NotFound,
    Forbidden,
    StaleRevision,
    InvalidName,
    InvalidLimit,
    InvalidKey,
    KeyConflict,
    SelfTransfer,
    TransferSuperseded,
    InviteUnavailable,
    AlreadyMember,
    OwnerProtected,
    MemberUnavailable,
    Database,
}

impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Database
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Role {
    Owner,
    Editor,
    Shopper,
    Cook,
    Viewer,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Household {
    pub id: Uuid,
    pub name: String,
    pub currency: String,
    pub timezone: String,
    pub role: Role,
    pub revision: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub items: Vec<Household>,
    pub next: Option<Uuid>,
}

type Row = (Uuid, String, String, String, String, i64);
fn decode((id, name, currency, timezone, role, revision): Row) -> Result<Household, Error> {
    let role = match role.as_str() {
        "OWNER" => Role::Owner,
        "EDITOR" => Role::Editor,
        "SHOPPER" => Role::Shopper,
        "COOK" => Role::Cook,
        "VIEWER" => Role::Viewer,
        _ => return Err(Error::Database),
    };
    Ok(Household {
        id,
        name,
        currency,
        timezone,
        role,
        revision,
    })
}

fn checked_name(name: &str) -> Result<&str, Error> {
    if name.trim().is_empty() || name.chars().any(char::is_control) {
        return Err(Error::InvalidName);
    }
    Ok(name.trim())
}

fn checked_limit(limit: i32) -> Result<i64, Error> {
    if !(1..=100).contains(&limit) {
        return Err(Error::InvalidLimit);
    }
    Ok(i64::from(limit) + 1)
}

async fn caller(db: &mut PgConnection, token: &Token) -> Result<sk_identity::Principal, Error> {
    sk_identity::resolve(db, token)
        .await
        .map_err(|_| Error::Database)?
        .ok_or(Error::Unauthorized)
}

// Share locks conflict with disable, refresh and logout. Follow the identity lock order.
async fn authorize(db: &mut PgConnection, token: &Token) -> Result<Uuid, Error> {
    let p = caller(db, token).await?;
    sqlx::query("SELECT id FROM identity.accounts WHERE id=$1 FOR SHARE")
        .bind(p.account_id)
        .fetch_optional(&mut *db)
        .await?
        .ok_or(Error::Unauthorized)?;
    sqlx::query("SELECT id FROM identity.sessions WHERE id=$1 AND account_id=$2 FOR SHARE")
        .bind(p.session_id)
        .bind(p.account_id)
        .fetch_optional(&mut *db)
        .await?
        .ok_or(Error::Unauthorized)?;
    recheck(db, token, p.account_id).await?;
    Ok(p.account_id)
}

// A lock wait may have crossed a token expiration boundary.
async fn recheck(db: &mut PgConnection, token: &Token, id: Uuid) -> Result<(), Error> {
    if caller(db, token).await?.account_id != id {
        return Err(Error::Unauthorized);
    }
    Ok(())
}

// Flush rollback before returning an error, even when the caller retains the connection.
async fn finish<T>(
    tx: sqlx::Transaction<'_, sqlx::Postgres>,
    outcome: Result<T, Error>,
) -> Result<T, Error> {
    if outcome.is_ok() {
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    outcome
}

pub async fn create(db: &mut PgConnection, token: &Token, name: &str) -> Result<Household, Error> {
    let name = checked_name(name)?;
    let mut tx = db.begin().await?;
    let outcome = async {
        let actor = authorize(&mut tx, token).await?;
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO household.households(name,owner_user_id) VALUES ($1,$2) RETURNING id",
        )
        .bind(name)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO household.memberships(household_id,user_id,role) VALUES ($1,$2,'OWNER')",
        )
        .bind(id)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        let result = lookup(&mut tx, actor, id).await?;
        recheck(&mut tx, token, actor).await?;
        Ok(result)
    }
    .await;
    finish(tx, outcome).await
}

async fn lookup(db: &mut PgConnection, actor: Uuid, id: Uuid) -> Result<Household, Error> {
    let row = sqlx::query_as::<_, Row>(
        "SELECT h.id,h.name,h.currency,h.timezone,m.role,h.revision
         FROM household.households h JOIN household.v_active_memberships m ON m.household_id=h.id
         WHERE m.user_id=$1 AND h.id=$2",
    )
    .bind(actor)
    .bind(id)
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)?;
    decode(row)
}

pub async fn get(db: &mut PgConnection, token: &Token, id: Uuid) -> Result<Household, Error> {
    let mut tx = db.begin().await?;
    let outcome = async {
        let actor = authorize(&mut tx, token).await?;
        let result = lookup(&mut tx, actor, id).await?;
        Ok(result)
    }
    .await;
    finish(tx, outcome).await
}

pub async fn list(
    db: &mut PgConnection,
    token: &Token,
    after: Option<Uuid>,
    limit: i32,
) -> Result<Page, Error> {
    let count = checked_limit(limit)?;
    let mut tx = db.begin().await?;
    let outcome = async {
        let actor = authorize(&mut tx, token).await?;
        let mut rows = sqlx::query_as::<_, Row>(
            "SELECT h.id,h.name,h.currency,h.timezone,m.role,h.revision
         FROM household.households h JOIN household.v_active_memberships m ON m.household_id=h.id
         WHERE m.user_id=$1 AND ($2::uuid IS NULL OR h.id>$2)
         ORDER BY h.id LIMIT $3",
        )
        .bind(actor)
        .bind(after)
        .bind(count)
        .fetch_all(&mut *tx)
        .await?;
        // The extra row tells us whether to issue a continuation.
        let next = if rows.len() > limit as usize {
            rows.pop();
            rows.last().map(|row| row.0)
        } else {
            None
        };
        let items = rows.into_iter().map(decode).collect::<Result<_, _>>()?;
        Ok(Page { items, next })
    }
    .await;
    finish(tx, outcome).await
}

pub async fn rename(
    db: &mut PgConnection,
    token: &Token,
    id: Uuid,
    expected: i64,
    name: &str,
) -> Result<Household, Error> {
    let name = checked_name(name)?;
    let mut tx = db.begin().await?;
    let outcome = async {
    let actor = authorize(&mut tx, token).await?;
    // Only lock a household visible to this caller. Read membership again after any wait.
    let (owner, revision) = sqlx::query_as::<_, (Uuid, i64)>(
        "SELECT h.owner_user_id,h.revision FROM household.households h
         JOIN household.v_active_memberships m ON m.household_id=h.id
         WHERE h.id=$1 AND m.user_id=$2 FOR UPDATE OF h",
    )
    .bind(id)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    let role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM household.memberships WHERE household_id=$1 AND user_id=$2 FOR SHARE",
    )
    .bind(id)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    recheck(&mut tx, token, actor).await?;
    if owner != actor || role != "OWNER" {
        return Err(Error::Forbidden);
    }
    if revision != expected {
        return Err(Error::StaleRevision);
    }
    sqlx::query("UPDATE household.households SET name=$1 WHERE id=$2 AND owner_user_id=$3 AND revision=$4 RETURNING id")
        .bind(name).bind(id).bind(actor).bind(expected).fetch_one(&mut *tx).await?;
    let result = lookup(&mut tx, actor, id).await?;
    Ok(result)
    }.await;
    finish(tx, outcome).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bilingual_names() {
        assert_eq!(checked_name("  بيتنا  "), Ok("بيتنا"));
        assert_eq!(checked_name(" Home  One "), Ok("Home  One"));
        for name in ["", "  ", "\u{2003}", "a\nb", "x\0", "\tHome"] {
            assert_eq!(checked_name(name), Err(Error::InvalidName));
        }
    }
    #[test]
    fn page_bounds() {
        for n in [i32::MIN, 0, 101, i32::MAX] {
            assert_eq!(checked_limit(n), Err(Error::InvalidLimit));
        }
        assert_eq!(checked_limit(1), Ok(2));
        assert_eq!(checked_limit(100), Ok(101));
    }
    #[test]
    fn unknown_roles_fail_closed() {
        for role in ["GUEST", "ADMIN", "owner"] {
            assert_eq!(
                decode((
                    Uuid::nil(),
                    String::new(),
                    String::new(),
                    String::new(),
                    role.into(),
                    1
                )),
                Err(Error::Database)
            );
        }
    }
}
