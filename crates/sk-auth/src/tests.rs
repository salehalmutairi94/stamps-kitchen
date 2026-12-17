use super::*;

fn password() -> Password {
    Password::new("  زعتر 🌿  ".to_owned()).unwrap()
}

#[tokio::test]
async fn round_trip_and_exact_bytes() {
    let record = hash_password(password()).await.unwrap();
    assert!(record.for_storage().starts_with(PREFIX));
    assert_eq!(format!("{record:?}"), "PasswordRecord([REDACTED])");
    let copy = PasswordRecord::from_storage(record.for_storage().to_owned()).unwrap();
    assert!(verify_password(password(), record).await.unwrap());
    assert!(
        !verify_password(Password::new("زعتر 🌿".into()).unwrap(), copy)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn salts_are_fresh() {
    let a = hash_password(password()).await.unwrap();
    let b = hash_password(password()).await.unwrap();
    assert_ne!(
        a.for_storage().split('$').nth(4),
        b.for_storage().split('$').nth(4)
    );
}

#[test]
fn byte_boundaries() {
    assert_eq!(
        Password::new(String::new()).unwrap_err(),
        AuthError::PasswordLength
    );
    assert!(Password::new("غ".repeat(512)).is_ok());
    assert!(Password::new("a".repeat(1025)).is_err());
}

#[test]
fn refuses_unsafe_or_malformed_phc() {
    let valid = format!("{PREFIX}{}${}", "A".repeat(22), "A".repeat(43));
    assert!(PasswordRecord::from_storage(valid.clone()).is_ok());
    for bad in [
        valid.replace("19456", "99999"),
        valid.replace("t=2", "t=9"),
        valid.replace("p=1", "p=8"),
        valid.replace("argon2id", "argon2xx"),
        valid.replace("v=19", "v=16"),
        valid.replace('A', "!"),
        "plaintext".into(),
        valid + "x",
    ] {
        assert_eq!(
            PasswordRecord::from_storage(bad).unwrap_err(),
            AuthError::InvalidRecord
        );
    }
}

#[tokio::test]
async fn busy_is_immediate_and_recoverable() {
    static LIMIT: Semaphore = Semaphore::const_new(1);
    let held = LIMIT.acquire().await.unwrap();
    assert_eq!(bounded(&LIMIT, || Ok(1)).await, Err(AuthError::Busy));
    drop(held);
    assert_eq!(bounded(&LIMIT, || Ok(2)).await, Ok(2));
    assert_eq!(LIMIT.available_permits(), 1);
}

#[test]
fn both_token_purposes_round_trip() {
    for p in [Purpose::Access, Purpose::Refresh] {
        let a = Token::issue(p).unwrap();
        let b = Token::issue(p).unwrap();
        assert_eq!(a.expose_for_delivery().len(), 48);
        assert_ne!(a.digest().for_storage(), b.digest().for_storage());
        let parsed = Token::parse(p, a.expose_for_delivery().to_owned()).unwrap();
        assert_eq!(parsed.purpose(), p);
        assert_eq!(parsed.digest().for_storage(), a.digest().for_storage());
    }
}

#[test]
fn exact_digest_and_purpose_separation() {
    let wire = format!("ska1_{}", "A".repeat(43));
    assert!(Token::parse(Purpose::Refresh, wire.clone()).is_err());
    let refresh = Token::parse(Purpose::Refresh, wire.replace("ska1_", "skr1_")).unwrap();
    let access = Token::parse(Purpose::Access, wire).unwrap();
    assert_ne!(
        access.digest().for_storage(),
        refresh.digest().for_storage()
    );
    // Independently computed with Python hashlib.
    assert_eq!(
        access.digest().for_storage(),
        &[
            151, 103, 122, 94, 243, 23, 3, 245, 197, 142, 68, 235, 91, 90, 224, 169, 24, 78, 43,
            240, 99, 234, 189, 201, 245, 214, 72, 25, 208, 116, 240, 233
        ]
    );
    assert_eq!(access.purpose().database_value(), "ACCESS");
    assert_eq!(refresh.purpose().database_value(), "REFRESH");
}

#[test]
fn rejects_padding_invalid_bits_and_wrong_length() {
    for suffix in ["=", "!", "B", "", "AA"] {
        assert!(Token::parse(Purpose::Access, format!("ska1_{}{suffix}", "A".repeat(42))).is_err());
    }
}

#[test]
fn debug_is_redacted() {
    let token = Token::issue(Purpose::Access).unwrap();
    assert_eq!(format!("{:?}", password()), "Password([REDACTED])");
    assert_eq!(format!("{token:?}"), "Token([REDACTED])");
    assert_eq!(format!("{:?}", token.digest()), "TokenDigest([REDACTED])");
}

// Independent libargon2 vector via argon2-cffi. No global worker slot needed.
#[test]
fn verifier_accepts_reference_record() {
    let record=PasswordRecord::from_storage("$argon2id$v=19$m=19456,t=2,p=1$MDEyMzQ1Njc4OWFiY2RlZg$teUJ6eaN5kHvlnowpt3aSzKyB71SWWtslc9CeZrcYS0".to_owned()).unwrap();
    let parsed = PasswordHash::new(record.for_storage()).unwrap();
    engine()
        .unwrap()
        .verify_password(b"fixture", &parsed)
        .unwrap();
}
