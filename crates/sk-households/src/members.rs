//! Management of registered memberships. Ownership has a separate transfer workflow.
use super::*;

pub struct Member {
    pub user_id: Uuid,
    pub display_name: String,
    pub role: Role,
    pub etag: String,
}

pub struct MemberPage {
    pub items: Vec<Member>,
    pub next: Option<Uuid>,
}

type Row = (Uuid, String, String, String, bool);

// Include the membership lifetime, revision and all rendered fields in the validator.
// Epoch seconds preserve microseconds independently of the connection time zone.
const SELECT: &str = "SELECT m.user_id,a.display_name,m.role,
    encode(sha256(convert_to(jsonb_build_array('member-v1',m.household_id,m.user_id,
        extract(epoch FROM m.joined_at),m.revision,m.role,a.display_name)::text,'UTF8')),'hex'),
    (a.disabled_at IS NULL AND coalesce(a.verified_at<=statement_timestamp(),false))
    FROM household.memberships m JOIN identity.accounts a ON a.id=m.user_id
    WHERE m.household_id=$1";

fn member((user_id, display_name, role, digest, _): Row) -> Result<Member, Error> {
    let role = match role.as_str() {
        "OWNER" => Role::Owner,
        "EDITOR" => Role::Editor,
        "COOK" => Role::Cook,
        "VIEWER" => Role::Viewer,
        "SHOPPER" => Role::Shopper,
        _ => return Err(Error::Database),
    };
    Ok(Member {
        user_id,
        display_name,
        role,
        etag: format!("\"m1.{digest}\""),
    })
}

// Acquire the household before its membership rows. Re-read authority after any wait.
pub(super) async fn access(
    db: &mut PgConnection,
    token: &Token,
    id: Uuid,
    write: bool,
) -> Result<Uuid, Error> {
    let actor = authorize(db, token).await?;
    let lock = if write {
        "FOR UPDATE OF h"
    } else {
        "FOR SHARE OF h"
    };
    let owner = sqlx::query_scalar::<_, Uuid>(&format!(
        "SELECT h.owner_user_id FROM household.households h
         JOIN household.v_active_memberships m ON m.household_id=h.id
         WHERE h.id=$1 AND m.user_id=$2 {lock}"
    ))
    .bind(id)
    .bind(actor)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(Error::NotFound)?;
    let role = sqlx::query_scalar::<_, String>(
        "SELECT role FROM household.memberships
        WHERE household_id=$1 AND user_id=$2 FOR SHARE",
    )
    .bind(id)
    .bind(actor)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(Error::NotFound)?;
    recheck(db, token, actor).await?;
    if (role == "OWNER" && actor == owner) || (!write && role == "EDITOR") {
        Ok(actor)
    } else {
        Err(Error::Forbidden)
    }
}

pub async fn list(
    db: &mut PgConnection,
    token: &Token,
    id: Uuid,
    after: Option<Uuid>,
    limit: i32,
) -> Result<MemberPage, Error> {
    let count = checked_limit(limit)?;
    let mut tx = db.begin().await?;
    let outcome = async {
        access(&mut tx, token, id, false).await?;
        let mut rows = sqlx::query_as::<_, Row>(&format!(
            "{SELECT}
            AND ($2::uuid IS NULL OR m.user_id>$2) ORDER BY m.user_id LIMIT $3"
        ))
        .bind(id)
        .bind(after)
        .bind(count)
        .fetch_all(&mut *tx)
        .await?;
        let next = if rows.len() > limit as usize {
            rows.pop();
            rows.last().map(|row| row.0)
        } else {
            None
        };
        let items = rows.into_iter().map(member).collect::<Result<_, _>>()?;
        Ok(MemberPage { items, next })
    }
    .await;
    finish(tx, outcome).await
}

async fn locked(db: &mut PgConnection, id: Uuid, user: Uuid) -> Result<Row, Error> {
    sqlx::query_as::<_, Row>(&format!(
        "{SELECT} AND m.user_id=$2 FOR UPDATE OF m FOR SHARE OF a"
    ))
    .bind(id)
    .bind(user)
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}

pub enum Change {
    Assign(Role),
    Remove,
}

pub async fn change(
    db: &mut PgConnection,
    token: &Token,
    id: Uuid,
    user: Uuid,
    expected: &str,
    operation: Change,
) -> Result<Option<Member>, Error> {
    let mut tx = db.begin().await?;
    let outcome = async {
        let actor = access(&mut tx, token, id, true).await?;
        if actor == user {
            return Err(Error::OwnerProtected);
        }
        let row = locked(&mut tx, id, user).await?;
        recheck(&mut tx, token, actor).await?;
        let eligible = row.4;
        let current = member(row)?;
        if current.role == Role::Owner {
            return Err(Error::OwnerProtected);
        }
        if current.etag != expected {
            return Err(Error::StaleRevision);
        }
        match operation {
            Change::Remove => {
                sqlx::query(
                    "DELETE FROM household.memberships
                    WHERE household_id=$1 AND user_id=$2 AND role<>'OWNER' RETURNING user_id",
                )
                .bind(id)
                .bind(user)
                .fetch_one(&mut *tx)
                .await?;
                Ok(None)
            }
            Change::Assign(role) => {
                let code = match role {
                    Role::Owner => return Err(Error::OwnerProtected),
                    Role::Editor => "EDITOR",
                    Role::Shopper => "SHOPPER",
                    Role::Cook => "COOK",
                    Role::Viewer => "VIEWER",
                };
                if !eligible {
                    return Err(Error::MemberUnavailable);
                }
                if current.role == role {
                    return Ok(Some(current));
                }
                sqlx::query(
                    "UPDATE household.memberships SET role=$3
                    WHERE household_id=$1 AND user_id=$2 AND role<>'OWNER' RETURNING user_id",
                )
                .bind(id)
                .bind(user)
                .bind(code)
                .fetch_one(&mut *tx)
                .await?;
                Ok(Some(member(locked(&mut tx, id, user).await?)?))
            }
        }
    }
    .await;
    finish(tx, outcome).await
}
