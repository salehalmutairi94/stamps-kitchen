//! SK-DEV-004B. Cryptographic primitives only. No HTTP, SQL, or session policy.
#![forbid(unsafe_code)]

use argon2::{
    Algorithm, Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version,
    password_hash::{Error as PhcError, SaltString},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD},
};
use sha2::{Digest, Sha256};
use std::fmt;
use tokio::{sync::Semaphore, task};
use zeroize::Zeroizing;

/// Keep internal errors free of request data. Map errors at the service boundary.
#[derive(Debug, PartialEq, Eq)]
pub enum AuthError {
    PasswordLength,
    InvalidRecord,
    InvalidToken,
    Entropy,
    Busy,
    Worker,
    Hashing,
}

// The same process-wide bound covers password creation and verification.
static SLOTS: Semaphore = Semaphore::const_new(2);
const PREFIX: &str = "$argon2id$v=19$m=19456,t=2,p=1$";

macro_rules! redact {
    ($name:ident) => {
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(concat!(stringify!($name), "([REDACTED])"))
            }
        }
    };
}

pub struct Password(Zeroizing<String>);
redact!(Password);

impl Password {
    /// A byte limit for resource control. Registration policy belongs to the service.
    pub fn new(input: String) -> Result<Self, AuthError> {
        let secret = Zeroizing::new(input);
        if secret.is_empty() || secret.len() > 1024 {
            return Err(AuthError::PasswordLength);
        }
        Ok(Self(secret))
    }
}

pub struct PasswordRecord(Zeroizing<String>);
redact!(PasswordRecord);

impl PasswordRecord {
    /// Allow only our exact cost profile. PHC parameters otherwise control verifier memory.
    pub fn from_storage(input: String) -> Result<Self, AuthError> {
        let text = Zeroizing::new(input);
        if text.len() != PREFIX.len() + 22 + 1 + 43 {
            return Err(AuthError::InvalidRecord);
        }
        let (salt, hash) = text
            .strip_prefix(PREFIX)
            .and_then(|s| s.split_once('$'))
            .ok_or(AuthError::InvalidRecord)?;
        if salt.len() != 22
            || hash.len() != 43
            || STANDARD_NO_PAD.decode(salt).is_err()
            || STANDARD_NO_PAD.decode(hash).is_err()
        {
            return Err(AuthError::InvalidRecord);
        }
        PasswordHash::new(&text).map_err(|_| AuthError::InvalidRecord)?;
        Ok(Self(text))
    }
    pub fn for_storage(&self) -> &str {
        &self.0
    }
}

fn engine() -> Result<Argon2<'static>, AuthError> {
    let params = Params::new(19456, 2, 1, Some(32)).map_err(|_| AuthError::Hashing)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

async fn bounded<T: Send + 'static>(
    slots: &'static Semaphore,
    work: impl FnOnce() -> Result<T, AuthError> + Send + 'static,
) -> Result<T, AuthError> {
    let permit = slots.try_acquire().map_err(|_| AuthError::Busy)?;
    // Keep the permit in the worker even if its async caller is cancelled.
    task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await
    .map_err(|_| AuthError::Worker)?
}

/// Requires a Tokio runtime. Return Busy immediately when both workers are occupied.
pub async fn hash_password(password: Password) -> Result<PasswordRecord, AuthError> {
    bounded(&SLOTS, move || {
        let mut bytes = [0_u8; 16];
        getrandom::fill(&mut bytes).map_err(|_| AuthError::Entropy)?;
        let salt = SaltString::encode_b64(&bytes).map_err(|_| AuthError::Hashing)?;
        let encoded = engine()?
            .hash_password(password.0.as_bytes(), &salt)
            .map_err(|_| AuthError::Hashing)?
            .to_string();
        PasswordRecord::from_storage(encoded)
    })
    .await
}

/// Only an ordinary mismatch returns Ok(false). Never accept an internal error.
pub async fn verify_password(
    password: Password,
    record: PasswordRecord,
) -> Result<bool, AuthError> {
    bounded(&SLOTS, move || {
        let parsed =
            PasswordHash::new(record.for_storage()).map_err(|_| AuthError::InvalidRecord)?;
        match engine()?.verify_password(password.0.as_bytes(), &parsed) {
            Ok(()) => Ok(true),
            Err(PhcError::Password) => Ok(false),
            Err(_) => Err(AuthError::Hashing),
        }
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Access,
    Refresh,
}

impl Purpose {
    pub fn database_value(self) -> &'static str {
        match self {
            Self::Access => "ACCESS",
            Self::Refresh => "REFRESH",
        }
    }
    fn prefix(self) -> &'static str {
        match self {
            Self::Access => "ska1_",
            Self::Refresh => "skr1_",
        }
    }
}

pub struct TokenDigest([u8; 32]);
redact!(TokenDigest);
impl TokenDigest {
    pub fn for_storage(&self) -> &[u8; 32] {
        &self.0
    }
}

pub struct Token {
    purpose: Purpose,
    wire: Zeroizing<String>,
}
redact!(Token);

impl Token {
    pub fn issue(purpose: Purpose) -> Result<Self, AuthError> {
        let mut bytes = Zeroizing::new([0_u8; 32]);
        getrandom::fill(&mut *bytes).map_err(|_| AuthError::Entropy)?;
        let mut wire = Zeroizing::new(String::with_capacity(48));
        wire.push_str(purpose.prefix());
        URL_SAFE_NO_PAD.encode_string(&bytes[..], &mut wire);
        Ok(Self { purpose, wire })
    }

    /// Syntax only. The repository must check purpose, expiry and revocation.
    pub fn parse(expected: Purpose, input: String) -> Result<Self, AuthError> {
        let wire = Zeroizing::new(input);
        if wire.len() != 48 {
            return Err(AuthError::InvalidToken);
        }
        let payload = wire
            .strip_prefix(expected.prefix())
            .ok_or(AuthError::InvalidToken)?;
        let mut decoded = Zeroizing::new([0_u8; 32]);
        if URL_SAFE_NO_PAD.decode_slice(payload, &mut decoded[..]) != Ok(32) {
            return Err(AuthError::InvalidToken);
        }
        Ok(Self {
            purpose: expected,
            wire,
        })
    }
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }
    pub fn expose_for_delivery(&self) -> &str {
        &self.wire
    }
    /// Include the purpose/version prefix in the SHA-256 input.
    pub fn digest(&self) -> TokenDigest {
        TokenDigest(Sha256::digest(self.wire.as_bytes()).into())
    }
}

pub mod email;
pub mod invitations;
pub mod mailbox;
pub mod recipe_link;
pub mod reset;

#[cfg(test)]
mod tests;
