//! Persistence for registered accounts. SQLx transactions nest as savepoints.
//! Keep authorization, rate limits and HTTP response mapping in the service.
#![forbid(unsafe_code)]

pub mod email;
pub mod sessions;

use sk_auth::{AuthError, Password, PasswordRecord, Purpose, Token};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

/// Never return database diagnostics, hashes or addresses through this error.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    DuplicateEmail,
    Denied,
    InvalidLifetime,
    InvalidRecord,
    Database,
    Crypto(AuthError),
}

impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Database
    }
}
impl From<AuthError> for Error {
    fn from(e: AuthError) -> Self {
        Self::Crypto(e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locale {
    Arabic,
    English,
}
impl Locale {
    fn code(self) -> &'static str {
        match self {
            Self::Arabic => "ar-KW",
            Self::English => "en",
        }
    }
}

/// Caller validates display fields and explicit terms acceptance before calling.
pub struct Registration<'a> {
    pub email: &'a str,
    pub display_name: &'a str,
    pub accepted_terms_version: &'a str,
    pub locale: Locale,
}

/// The new account is unverified. No session is issued here.
pub async fn register(
    db: &mut PgConnection,
    input: Registration<'_>,
    record: PasswordRecord,
) -> Result<Uuid, Error> {
    let mut tx = db.begin().await?;
    let id = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO identity.accounts(kind,email,display_name,terms_version,accepted_at,locale)
         VALUES ('REGISTERED',btrim($1),$2,$3,now(),$4)
         ON CONFLICT (email_key) DO NOTHING RETURNING id",
    )
    .bind(input.email)
    .bind(input.display_name)
    .bind(input.accepted_terms_version)
    .bind(input.locale.code())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::DuplicateEmail)?;
    sqlx::query("INSERT INTO identity.passwords(account_id,password_phc) VALUES ($1,$2)")
        .bind(id)
        .bind(record.for_storage())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

// Opaque types prevent callers from supplying an arbitrary account ID to open a session.
pub struct Candidate {
    id: Uuid,
    record: PasswordRecord,
}
pub struct Verified(Candidate);

/// Drop the pool checkout before running the password verifier.
/// The service must also perform comparable dummy work on a missing account.
pub async fn candidate(db: &mut PgConnection, email: &str) -> Result<Option<Candidate>, Error> {
    let row = sqlx::query_as::<_, (Uuid, String)>(
        "SELECT a.id,p.password_phc FROM identity.accounts a
         JOIN identity.passwords p ON p.account_id=a.id
         WHERE a.email_key=lower(btrim($1)) AND a.kind='REGISTERED'",
    )
    .bind(email)
    .fetch_optional(db)
    .await?;
    row.map(|(id, raw)| {
        Ok(Candidate {
            id,
            record: PasswordRecord::from_storage(raw).map_err(|_| Error::InvalidRecord)?,
        })
    })
    .transpose()
}

impl Candidate {
    pub async fn verify(self, password: Password) -> Result<Verified, Error> {
        let copy = PasswordRecord::from_storage(self.record.for_storage().to_owned())
            .map_err(|_| Error::InvalidRecord)?;
        if !sk_auth::verify_password(password, copy).await? {
            return Err(Error::Denied);
        }
        Ok(Verified(self))
    }
}

pub struct Issued {
    pub session_id: Uuid,
    pub access: Token,
    pub refresh: Token,
}

/// Lifetimes are trusted server configuration in seconds. No policy defaults here.
pub async fn open_session(
    db: &mut PgConnection,
    verified: Verified,
    access_seconds: i32,
    session_seconds: i32,
) -> Result<Issued, Error> {
    if access_seconds <= 0 || session_seconds < access_seconds {
        return Err(Error::InvalidLifetime);
    }
    let Verified(Candidate { id, record }) = verified;
    let mut tx = db.begin().await?;
    // Lock in account then password order. Recheck state after the asynchronous hash.
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM identity.accounts WHERE id=$1 AND kind='REGISTERED'
         AND disabled_at IS NULL AND verified_at<=statement_timestamp() FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::Denied)?;
    sqlx::query_scalar::<_,Uuid>(
        "SELECT account_id FROM identity.passwords WHERE account_id=$1 AND password_phc=$2 FOR UPDATE")
        .bind(id).bind(record.for_storage()).fetch_optional(&mut *tx).await?.ok_or(Error::Denied)?;
    let access = Token::issue(Purpose::Access)?;
    let refresh = Token::issue(Purpose::Refresh)?;
    let session_id=sqlx::query_scalar::<_,Uuid>(
        "INSERT INTO identity.sessions(account_id,kind,created_at,expires_at)
         VALUES ($1,'REGISTERED',statement_timestamp(),statement_timestamp()+make_interval(secs=>$2::int))
         RETURNING id").bind(id).bind(session_seconds).fetch_one(&mut *tx).await?;
    // Derive both expirations from the same stored session timestamps.
    let inserted = sqlx::query(
        "INSERT INTO identity.tokens(session_id,kind,purpose,digest,issued_at,expires_at)
         SELECT id,kind,'ACCESS',$2::bytea,created_at,created_at+make_interval(secs=>$4::int)
         FROM identity.sessions WHERE id=$1
         UNION ALL SELECT id,kind,'REFRESH',$3::bytea,created_at,expires_at
         FROM identity.sessions WHERE id=$1",
    )
    .bind(session_id)
    .bind(&access.digest().for_storage()[..])
    .bind(&refresh.digest().for_storage()[..])
    .bind(access_seconds)
    .execute(&mut *tx)
    .await?;
    if inserted.rows_affected() != 2 {
        return Err(Error::Database);
    }
    tx.commit().await?;
    Ok(Issued {
        session_id,
        access,
        refresh,
    })
}

#[derive(Debug, PartialEq, Eq)]
pub struct Principal {
    pub account_id: Uuid,
    pub session_id: Uuid,
    pub locale: Locale,
}

/// Only registered accounts are in scope. Never accept a raw digest from the caller.
pub async fn resolve(db: &mut PgConnection, token: &Token) -> Result<Option<Principal>, Error> {
    if token.purpose() != Purpose::Access {
        return Ok(None);
    }
    let row=sqlx::query_as::<_,(Uuid,Uuid,String)>(
        "SELECT account_id,session_id,locale FROM identity.v_valid_access WHERE digest=$1 AND kind='REGISTERED'")
        .bind(&token.digest().for_storage()[..]).fetch_optional(db).await?;
    row.map(|(account_id, session_id, code)| {
        let locale = match code.as_str() {
            "ar-KW" => Locale::Arabic,
            "en" => Locale::English,
            _ => return Err(Error::InvalidRecord),
        };
        Ok(Principal {
            account_id,
            session_id,
            locale,
        })
    })
    .transpose()
}

/// Scope revocation to both the authenticated account and the targeted session.
pub async fn revoke(
    db: &mut PgConnection,
    account_id: Uuid,
    session_id: Uuid,
) -> Result<bool, Error> {
    let result = sqlx::query(
        "UPDATE identity.sessions SET revoked_at=statement_timestamp()
        WHERE id=$1 AND account_id=$2 AND kind='REGISTERED' AND revoked_at IS NULL",
    )
    .bind(session_id)
    .bind(account_id)
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// A self-profile contains no session identifier, password record or token.
pub struct Profile {
    pub id: Uuid,
    pub display_name: String,
    pub email: String,
    pub locale: String,
    pub version: String,
}

/// Revalidate the specific credential at the read boundary, including concurrent rotation.
pub async fn own_profile(
    db: &mut PgConnection,
    principal: &Principal,
    token: &Token,
) -> Result<Option<Profile>, Error> {
    if token.purpose() != Purpose::Access {
        return Ok(None);
    }
    let row=sqlx::query_as::<_,(Uuid,String,String,String,String)>(
        "SELECT a.id,a.display_name,a.email,a.locale,
         encode(sha256(convert_to(jsonb_build_array(a.id,a.display_name,a.email,a.locale,true)::text,'UTF8')),'hex')
         FROM identity.v_valid_access v JOIN identity.accounts a ON a.id=v.account_id
         WHERE v.digest=$1 AND v.kind='REGISTERED' AND v.account_id=$2 AND v.session_id=$3",
    ).bind(&token.digest().for_storage()[..]).bind(principal.account_id).bind(principal.session_id)
    .fetch_optional(db).await?;
    Ok(
        row.map(|(id, display_name, email, locale, version)| Profile {
            id,
            display_name,
            email,
            locale,
            version,
        }),
    )
}
