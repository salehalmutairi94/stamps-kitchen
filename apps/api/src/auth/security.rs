//! Nested under the registered profile guard. Never accept an account ID from the client.
use super::guard::Registered;
use super::*;
use sk_auth::{Password, PasswordRecord};
use sqlx::{PgPool, Postgres, Transaction};

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/me/sessions", axum::routing::get(list))
        .route("/api/v1/me/sessions/revoke", post(revoke))
        .route("/api/v1/me/password", post(change))
        .route("/api/v1/me/deactivate", post(deactivate))
}

fn unavailable(_: sqlx::Error) -> Failure {
    Failure::Unavailable
}
fn done() -> Response {
    finish(
        StatusCode::NO_CONTENT.into_response(),
        Uuid::new_v4().to_string(),
    )
}

// Serialize against login, reset, refresh and other account mutations.
// Re-read the bearer after the lock wait, including its expiry.
async fn locked<'a>(
    pool: &'a PgPool,
    user: &Registered,
) -> Result<(Transaction<'a, Postgres>, Uuid), Failure> {
    let mut tx = pool.begin().await.map_err(unavailable)?;
    sqlx::query(
        "SELECT id FROM identity.accounts WHERE id=$1 AND kind='REGISTERED'
 AND disabled_at IS NULL AND verified_at<=statement_timestamp() FOR UPDATE",
    )
    .bind(user.account_id())
    .fetch_optional(&mut *tx)
    .await
    .map_err(unavailable)?
    .ok_or(Failure::Denied)?;
    let who = sk_identity::resolve(&mut tx, user.credential())
        .await
        .map_err(service::map_error)?
        .filter(|p| p.account_id == user.account_id())
        .ok_or(Failure::Denied)?;
    Ok((tx, who.session_id))
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
) -> Result<Response, Failure> {
    let (mut tx, current) = locked(&state.db, &user).await?;
    let rows = sqlx::query_as::<_, (Uuid, i64, i64)>(
        "SELECT id,extract(epoch FROM created_at)::bigint,
 extract(epoch FROM expires_at)::bigint FROM identity.sessions WHERE account_id=$1
 AND revoked_at IS NULL AND created_at<=statement_timestamp() AND expires_at>statement_timestamp()
 ORDER BY (id=$2) DESC, created_at DESC,id LIMIT 101",
    )
    .bind(user.account_id())
    .bind(current)
    .fetch_all(&mut *tx)
    .await
    .map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    let truncated = rows.len() > 100;
    let sessions: Vec<_> = rows
        .into_iter()
        .take(100)
        .map(|(id, start, end)| {
            json!({
 "session_id":id.to_string(),"current":id==current,"created_at_unix":start,"expires_at_unix":end})
        })
        .collect();
    Ok(finish(
        Json(json!({"sessions":sessions,"truncated":truncated})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    session_id: String,
}
async fn revoke(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    payload: Result<Json<Target>, JsonRejection>,
) -> Result<Response, Failure> {
    let target = Uuid::parse_str(&body(payload)?.session_id).map_err(|_| Failure::Invalid)?;
    let (mut tx, _) = locked(&state.db, &user).await?;
    // Return the same result for foreign, missing and previously revoked IDs.
    sqlx::query(
        "UPDATE identity.sessions SET revoked_at=clock_timestamp()
 WHERE account_id=$1 AND id=$2 AND revoked_at IS NULL",
    )
    .bind(user.account_id())
    .bind(target)
    .execute(&mut *tx)
    .await
    .map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    Ok(done())
}

// Verify outside the transaction. Recheck the same PHC after the account lock.
async fn confirm<'a>(
    pool: &'a PgPool,
    user: &Registered,
    limits: &Limits,
    current: String,
    next: Option<String>,
) -> Result<(Transaction<'a, Postgres>, Option<PasswordRecord>), Failure> {
    let (email, raw) = sqlx::query_as::<_, (String, String)>(
        "SELECT a.email_key,p.password_phc
 FROM identity.accounts a JOIN identity.passwords p ON p.account_id=a.id WHERE a.id=$1",
    )
    .bind(user.account_id())
    .fetch_optional(pool)
    .await
    .map_err(unavailable)?
    .ok_or(Failure::Denied)?;
    limits.account(&email)?;
    let old = PasswordRecord::from_storage(raw).map_err(|_| Failure::Unavailable)?;
    let copy = PasswordRecord::from_storage(old.for_storage().to_owned())
        .map_err(|_| Failure::Unavailable)?;
    let secret = Password::new(current).map_err(|_| Failure::Invalid)?;
    if !sk_auth::verify_password(secret, copy)
        .await
        .map_err(|_| Failure::Unavailable)?
    {
        return Err(Failure::Denied);
    }
    let replacement = match next {
        Some(pw) => {
            if pw.eq_ignore_ascii_case(&email) {
                return Err(Failure::Invalid);
            }
            let password = Password::new(pw).map_err(|_| Failure::Invalid)?;
            Some(
                sk_auth::hash_password(password)
                    .await
                    .map_err(|_| Failure::Unavailable)?,
            )
        }
        None => None,
    };
    let (mut tx, _) = locked(pool, user).await?;
    sqlx::query("SELECT account_id FROM identity.passwords WHERE account_id=$1 AND password_phc=$2 FOR UPDATE")
 .bind(user.account_id()).bind(old.for_storage()).fetch_optional(&mut *tx).await.map_err(unavailable)?.ok_or(Failure::Denied)?;
    Ok((tx, replacement))
}

async fn end_all(mut tx: Transaction<'_, Postgres>, id: Uuid) -> Result<Response, Failure> {
    sqlx::query("UPDATE identity.sessions SET revoked_at=clock_timestamp() WHERE account_id=$1 AND revoked_at IS NULL")
 .bind(id).execute(&mut *tx).await.map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    Ok(done())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    current_password: String,
    new_password: String,
}
async fn change(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    Extension(limits): Extension<Limits>,
    payload: Result<Json<Change>, JsonRejection>,
) -> Result<Response, Failure> {
    let input = body(payload)?;
    let pw = &input.new_password;
    if pw.as_str() == input.current_password.as_str()
        || pw.len() > 1024
        || pw.chars().count() < 15
        || pw.trim().is_empty()
        || pw.chars().all(|c| pw.starts_with(c))
    {
        return Err(Failure::Invalid);
    }
    let (mut tx, record) = confirm(
        &state.db,
        &user,
        &limits,
        input.current_password,
        Some(input.new_password),
    )
    .await?;
    let record = record.ok_or(Failure::Unavailable)?;
    let id = user.account_id();
    let result=sqlx::query("UPDATE identity.passwords SET password_phc=$2,changed_at=clock_timestamp() WHERE account_id=$1")
 .bind(id).bind(record.for_storage()).execute(&mut *tx).await.map_err(unavailable)?;
    if result.rows_affected() != 1 {
        return Err(Failure::Unavailable);
    }
    end_all(tx, id).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Disable {
    current_password: String,
    confirm_deactivation: bool,
}
async fn deactivate(
    State(state): State<AppState>,
    Extension(user): Extension<Registered>,
    Extension(limits): Extension<Limits>,
    payload: Result<Json<Disable>, JsonRejection>,
) -> Result<Response, Failure> {
    let input = body(payload)?;
    if !input.confirm_deactivation {
        return Err(Failure::Invalid);
    }
    let (mut tx, _) = confirm(&state.db, &user, &limits, input.current_password, None).await?;
    let id = user.account_id();
    // The membership trigger takes a shared lock on the new owner's account.
    let owner = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT FROM household.households WHERE owner_user_id=$1)",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await
    .map_err(unavailable)?;
    if owner {
        return Err(Failure::Household(
            StatusCode::CONFLICT,
            "TRANSFER_OWNERSHIP_FIRST",
        ));
    }
    sqlx::query("UPDATE identity.accounts SET disabled_at=clock_timestamp() WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
    end_all(tx, id).await
}
