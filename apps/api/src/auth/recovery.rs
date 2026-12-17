//! Local password recovery. Inherits debug auth guards and request limits.
use super::delivery::Provider;
use super::*;
use sk_auth::{mailbox::MailboxKey, reset::ResetToken};
use sqlx::PgPool;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Address {
    email: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reset {
    token: String,
    new_password: String,
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/password/forgot", post(forgot))
        .route("/api/v1/auth/password/reset", post(reset))
}

fn unavailable(_: sqlx::Error) -> Failure {
    Failure::Unavailable
}

async fn forgot(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    Extension(delivery): Extension<Arc<Option<EmailKey>>>,
    payload: Result<Json<Address>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.resend_ip(peer.ip())?;
    let email = service::email(&body(payload)?.email)?;
    limits.resend_address(&email)?;
    let key = delivery.as_ref().as_ref().ok_or(Failure::Unavailable)?;
    let mut tx = state.db.begin().await.map_err(unavailable)?;
    let id = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM identity.accounts
 WHERE email_key=$1 AND kind='REGISTERED' AND disabled_at IS NULL
 AND verified_at<=statement_timestamp() AND email_key LIKE '%.invalid' FOR UPDATE",
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await
    .map_err(unavailable)?;
    let nonce = Uuid::new_v4();
    let token = key.derive_reset(id.unwrap_or_default().as_bytes(), nonce.as_bytes());
    // Same SQL and response shape on a miss. No row for an ineligible address.
    sqlx::query("INSERT INTO identity.password_resets
 (account_id,email_key,token_digest,delivery_nonce,issued_at,expires_at,mail_due)
 SELECT $1::uuid,$2,$3,$4,statement_timestamp(),statement_timestamp()+interval '15 minutes',statement_timestamp()
 WHERE $1 IS NOT NULL ON CONFLICT(account_id) DO UPDATE SET
 email_key=excluded.email_key,token_digest=excluded.token_digest,delivery_nonce=excluded.delivery_nonce,
 issued_at=excluded.issued_at,expires_at=excluded.expires_at,mail_due=excluded.mail_due,
 mail_state='QUEUED',mail_attempts=0,mail_template=NULL,mail_ready_at=NULL")
 .bind(id).bind(email).bind(&token.digest().for_storage()[..]).bind(nonce)
 .execute(&mut *tx).await.map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    Ok(finish(
        (StatusCode::ACCEPTED, Json(json!({"accepted":true}))).into_response(),
        Uuid::new_v4().to_string(),
    ))
}
// Only an operator with the separate local mailbox key can read synthetic messages.
pub(super) async fn pickup(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    Extension(delivery): Extension<Arc<Option<EmailKey>>>,
    Extension(operator): Extension<Arc<MailboxKey>>,
    headers: axum::http::HeaderMap,
    payload: Result<Json<Address>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.pickup(peer.ip())?;
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let supplied = values
        .next()
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));
    if !peer.ip().to_canonical().is_loopback()
        || values.next().is_some()
        || !supplied.is_some_and(|raw| operator.accepts(raw))
    {
        return Err(Failure::MailboxDenied);
    }
    let email = service::email(&body(payload)?.email)?;
    if !email.ends_with(".invalid") {
        return Err(Failure::Invalid);
    }
    let key = delivery.as_ref().as_ref().ok_or(Failure::Unavailable)?;
    let mut db = state.db.begin().await.map_err(|_| Failure::Unavailable)?;

    let (id, nonce) = sqlx::query_as::<_, (Uuid, Uuid)>(
        "SELECT r.account_id,r.delivery_nonce
    FROM identity.password_resets r JOIN identity.accounts a ON a.id=r.account_id
    WHERE a.email_key=$1 AND a.email_key=r.email_key AND a.disabled_at IS NULL
    AND a.verified_at<=statement_timestamp() AND r.mail_state='READY' FOR UPDATE OF r",
    )
    .bind(email)
    .fetch_optional(&mut *db)
    .await
    .map_err(unavailable)?
    .ok_or(Failure::NoMessage)?;
    let token = key.derive_reset(id.as_bytes(), nonce.as_bytes());
    let result = sqlx::query(
        "UPDATE identity.password_resets SET delivery_nonce=NULL,mail_state='PICKED',
    mail_ready_at=NULL,mail_template=NULL WHERE account_id=$1 AND token_digest=$2
    AND issued_at<=clock_timestamp() AND expires_at>clock_timestamp()",
    )
    .bind(id)
    .bind(&token.digest().for_storage()[..])
    .execute(&mut *db)
    .await
    .map_err(unavailable)?;
    if result.rows_affected() != 1 {
        return Err(Failure::NoMessage);
    }
    db.commit().await.map_err(unavailable)?;
    Ok(finish(
        Json(json!({"token":token.expose_for_delivery()})).into_response(),
        Uuid::new_v4().to_string(),
    ))
}
impl Provider {
    fn prepare_reset(self, locale: &str) -> Option<&'static str> {
        match (self, locale) {
            (Self::Local, "ar-KW") => Some(
                "ستامبس كيتشن | إعادة تعيين كلمة المرور\nرمز التحقق هو {token}\nينتهي مفعوله بعد ١٥ دقيقة من طلبه.",
            ),
            (Self::Local, "en") => Some(
                "Stamps Kitchen | Reset your password\nVerification code: {token}\nExpires 15 minutes after the request.",
            ),
            _ => None,
        }
    }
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
         FROM identity.password_resets v JOIN identity.accounts a ON a.id=v.account_id
         WHERE a.kind='REGISTERED' AND a.disabled_at IS NULL AND a.verified_at<=statement_timestamp() AND v.email_key=a.email_key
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
    let token = key.derive_reset(id.as_bytes(), nonce.as_bytes());
    let matches = &token.digest().for_storage()[..] == digest.as_slice();
    let template = provider.prepare_reset(&locale);
    // Recheck the database clock at finalization. Delays are 5, 10, 20 and 40 s.
    sqlx::query(
        "WITH t AS MATERIALIZED (SELECT clock_timestamp() AS ts),
         decision AS (
           SELECT ts,CASE WHEN expires_at<=ts THEN 'EXPIRED'
                          WHEN NOT $3 THEN 'FAILED'
                          WHEN $4::text IS NOT NULL THEN 'READY'
                          WHEN mail_attempts>=4 THEN 'FAILED'
                          ELSE 'QUEUED' END AS outcome
           FROM identity.password_resets CROSS JOIN t WHERE account_id=$1
         )
         UPDATE identity.password_resets v SET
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

async fn reset(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Extension(limits): Extension<Limits>,
    payload: Result<Json<Reset>, JsonRejection>,
) -> Result<Response, Failure> {
    limits.verify(peer.ip())?;
    let input = body(payload)?;
    let token = ResetToken::parse(input.token).map_err(|_| Failure::Invalid)?;
    let digest = token.digest();
    let bytes = &digest.for_storage()[..];
    let (id, email) = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT account_id,email_key FROM identity.password_resets
 WHERE token_digest=$1 AND mail_state='PICKED' AND expires_at>clock_timestamp()",
    )
    .bind(bytes)
    .fetch_optional(&state.db)
    .await
    .map_err(unavailable)?
    .ok_or(Failure::Invalid)?;
    let pw = &input.new_password;
    if pw.len() > 1024
        || pw.chars().count() < 15
        || pw.trim().is_empty()
        || pw.eq_ignore_ascii_case(&email)
        || pw.chars().all(|c| pw.starts_with(c))
    {
        return Err(Failure::Invalid);
    }
    // Perform expensive work before locking, then check the credential again.
    let password = sk_auth::Password::new(input.new_password).map_err(|_| Failure::Invalid)?;
    let record = sk_auth::hash_password(password)
        .await
        .map_err(|_| Failure::Unavailable)?;
    let mut tx = state.db.begin().await.map_err(unavailable)?;
    sqlx::query(
        "SELECT id FROM identity.accounts WHERE id=$1 AND email_key=$2 AND kind='REGISTERED'
 AND verified_at<=statement_timestamp() AND disabled_at IS NULL FOR UPDATE",
    )
    .bind(id)
    .bind(email)
    .fetch_optional(&mut *tx)
    .await
    .map_err(unavailable)?
    .ok_or(Failure::Invalid)?;
    sqlx::query("SELECT account_id FROM identity.passwords WHERE account_id=$1 FOR UPDATE")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(unavailable)?
        .ok_or(Failure::Invalid)?;
    let used = sqlx::query(
        "DELETE FROM identity.password_resets WHERE account_id=$1 AND token_digest=$2
 AND mail_state='PICKED' AND issued_at<=clock_timestamp() AND expires_at>clock_timestamp()",
    )
    .bind(id)
    .bind(bytes)
    .execute(&mut *tx)
    .await
    .map_err(unavailable)?;
    if used.rows_affected() != 1 {
        return Err(Failure::Invalid);
    }
    let changed=sqlx::query("UPDATE identity.passwords SET password_phc=$2,changed_at=clock_timestamp() WHERE account_id=$1")
 .bind(id).bind(record.for_storage()).execute(&mut *tx).await.map_err(unavailable)?;
    if changed.rows_affected() != 1 {
        return Err(Failure::Unavailable);
    }
    sqlx::query("UPDATE identity.sessions SET revoked_at=clock_timestamp() WHERE account_id=$1 AND revoked_at IS NULL")
 .bind(id).execute(&mut *tx).await.map_err(unavailable)?;
    tx.commit().await.map_err(unavailable)?;
    Ok(finish(
        StatusCode::NO_CONTENT.into_response(),
        Uuid::new_v4().to_string(),
    ))
}
