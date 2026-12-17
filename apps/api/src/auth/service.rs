use super::{Failure, Limits, Login, Register};
use sk_auth::{Password, hash_password};
use sk_identity::{self as repo, Locale, Registration};
use sqlx::PgPool;

// Development defaults only. The client cannot choose token lifetimes.
pub(super) const ACCESS: i32 = 900;
const SESSION: i32 = 604800;
const TERMS: &str = "dev-v1";

pub(super) fn email(value: &str) -> Result<String, Failure> {
    let value = value.trim();
    let (local, host) = value.split_once('@').ok_or(Failure::Invalid)?;
    let label_ok = |s: &str| {
        !s.is_empty()
            && s.len() <= 63
            && !s.starts_with('-')
            && !s.ends_with('-')
            && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if value.len() > 254
        || local.is_empty()
        || local.len() > 64
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
        || !local
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_{}|~-".contains(&b))
        || !host.contains('.')
        || !host.split('.').all(label_ok)
    {
        return Err(Failure::Invalid);
    }
    Ok(value.to_ascii_lowercase())
}

fn validate(input: &Register) -> Result<Locale, Failure> {
    let name = input.display_name.trim();
    let pw = &input.password;
    if input.terms_version != TERMS
        || name.is_empty()
        || name.chars().count() > 100
        || input.display_name.chars().any(char::is_control)
        || pw.len() > 1024
        || pw.chars().count() < 15
        || pw.trim().is_empty()
        || pw.eq_ignore_ascii_case(input.email.trim())
        || pw.chars().all(|c| pw.starts_with(c))
    {
        return Err(Failure::Invalid);
    }
    match input.locale.as_str() {
        "ar-KW" => Ok(Locale::Arabic),
        "en" => Ok(Locale::English),
        _ => Err(Failure::Invalid),
    }
}

pub(super) async fn register(
    pool: &PgPool,
    input: Register,
    key: &sk_auth::email::EmailKey,
) -> Result<(), Failure> {
    let locale = validate(&input)?;
    let email = email(&input.email)?;
    let secret = Password::new(input.password).map_err(|_| Failure::Invalid)?;
    // Hash both new and duplicate submissions before obtaining a connection.
    let record = hash_password(secret)
        .await
        .map_err(|_| Failure::Unavailable)?;
    let mut db = pool.acquire().await.map_err(|_| Failure::Unavailable)?;
    let fields = Registration {
        email: &email,
        display_name: input.display_name.trim(),
        accepted_terms_version: TERMS,
        locale,
    };
    match repo::email::register_pending(&mut db, fields, record, key).await {
        Ok(_) | Err(repo::Error::DuplicateEmail) => Ok(()),
        Err(_) => Err(Failure::Unavailable),
    }
}

pub(super) fn map_error(error: repo::Error) -> Failure {
    match error {
        repo::Error::Denied => Failure::Denied,
        _ => Failure::Unavailable,
    }
}

pub(super) async fn login(
    pool: &PgPool,
    limits: &Limits,
    input: Login,
) -> Result<repo::Issued, Failure> {
    let email = email(&input.email)?;
    limits.account(&email)?;
    let password = Password::new(input.password).map_err(|_| Failure::Invalid)?;
    let candidate = {
        let mut db = pool.acquire().await.map_err(|_| Failure::Unavailable)?;
        repo::candidate(&mut db, &email).await.map_err(map_error)?
    };
    // No pool connection is held during Argon2 work. Never issue a session on a miss.
    let Some(candidate) = candidate else {
        hash_password(password)
            .await
            .map_err(|_| Failure::Unavailable)?;
        return Err(Failure::Denied);
    };
    let verified = candidate.verify(password).await.map_err(map_error)?;
    let mut db = pool.acquire().await.map_err(|_| Failure::Unavailable)?;
    repo::open_session(&mut db, verified, ACCESS, SESSION)
        .await
        .map_err(map_error)
}
