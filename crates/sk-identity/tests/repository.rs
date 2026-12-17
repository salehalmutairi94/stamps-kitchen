//! Invoked only by the disposable CI database script. All fixtures roll back.
use sk_auth::{Password, PasswordRecord, hash_password};
use sk_identity::*;
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

fn input() -> Registration<'static> {
    Registration {
        email: "Case004c@example.invalid",
        display_name: "صالح",
        accepted_terms_version: "test",
        locale: Locale::Arabic,
    }
}
fn password() -> Password {
    Password::new("test fixture only".into()).unwrap()
}
fn record(raw: &str) -> PasswordRecord {
    PasswordRecord::from_storage(raw.to_owned()).unwrap()
}
async fn proof(db: &mut PgConnection) -> Verified {
    candidate(db, "  CASE004C@example.invalid ")
        .await
        .unwrap()
        .unwrap()
        .verify(password())
        .await
        .unwrap()
}
async fn count(db: &mut PgConnection) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM identity.accounts")
        .fetch_one(db)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires the disposable integration database"]
async fn registered_account_and_sessions() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let url = std::env::var("SK_IDENTITY_TEST_URL").expect("integration URL required");
    let mut db = PgConnection::connect(&url).await.unwrap();
    assert_eq!(count(&mut db).await, 0, "expected fresh database");
    let mut tx = db.begin().await.unwrap();
    let phc = hash_password(password()).await.unwrap();
    assert!(candidate(&mut tx, input().email).await.unwrap().is_none());
    // Force the second write to fail in a savepoint. Neither row may survive.
    {
        let mut probe = tx.begin().await.unwrap();
        sqlx::query(
            "ALTER TABLE identity.passwords ADD CONSTRAINT sk_probe CHECK (false) NOT VALID",
        )
        .execute(&mut *probe)
        .await
        .unwrap();
        assert_eq!(
            register(&mut probe, input(), record(phc.for_storage())).await,
            Err(Error::Database)
        );
        assert_eq!(count(&mut probe).await, 0);
        probe.rollback().await.unwrap();
    }
    let id = register(&mut tx, input(), record(phc.for_storage()))
        .await
        .unwrap();
    let duplicate = Registration {
        email: "case004c@example.invalid",
        ..input()
    };
    assert_eq!(
        register(&mut tx, duplicate, record(phc.for_storage())).await,
        Err(Error::DuplicateEmail)
    );
    assert_eq!(count(&mut tx).await, 1);
    let wrong = candidate(&mut tx, input().email)
        .await
        .unwrap()
        .unwrap()
        .verify(Password::new("wrong".into()).unwrap())
        .await;
    assert!(matches!(wrong, Err(Error::Denied)));
    let pending = proof(&mut tx).await;
    assert!(matches!(
        open_session(&mut tx, pending, 60, 120).await,
        Err(Error::Denied)
    ));
    sqlx::query("UPDATE identity.accounts SET verified_at=now() WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    let stale = proof(&mut tx).await;
    let replacement = hash_password(password()).await.unwrap();
    sqlx::query("UPDATE identity.passwords SET password_phc=$1 WHERE account_id=$2")
        .bind(replacement.for_storage())
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(matches!(
        open_session(&mut tx, stale, 60, 120).await,
        Err(Error::Denied)
    ));
    let invalid = proof(&mut tx).await;
    assert!(matches!(
        open_session(&mut tx, invalid, 121, 120).await,
        Err(Error::InvalidLifetime)
    ));
    let disabled = proof(&mut tx).await;
    sqlx::query("UPDATE identity.accounts SET disabled_at=now() WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(matches!(
        open_session(&mut tx, disabled, 60, 120).await,
        Err(Error::Denied)
    ));
    sqlx::query("UPDATE identity.accounts SET disabled_at=NULL WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    // Verify that a token insert failure also rolls back the new session.
    {
        let mut probe = tx.begin().await.unwrap();
        sqlx::query("ALTER TABLE identity.tokens ADD CONSTRAINT sk_probe CHECK (false) NOT VALID")
            .execute(&mut *probe)
            .await
            .unwrap();
        let verified = proof(&mut probe).await;
        assert!(matches!(
            open_session(&mut probe, verified, 60, 120).await,
            Err(Error::Database)
        ));
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM identity.sessions")
                .fetch_one(&mut *probe)
                .await
                .unwrap(),
            0
        );
        probe.rollback().await.unwrap();
    }
    let first = proof(&mut tx).await;
    let one = open_session(&mut tx, first, 60, 120).await.unwrap();
    let second = proof(&mut tx).await;
    let two = open_session(&mut tx, second, 60, 120).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM identity.sessions")
            .fetch_one(&mut *tx)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        resolve(&mut tx, &one.access).await.unwrap(),
        Some(Principal {
            account_id: id,
            session_id: one.session_id,
            locale: Locale::Arabic
        })
    );
    assert!(resolve(&mut tx, &one.refresh).await.unwrap().is_none());
    for (token, seconds) in [(&one.access, 60_i32), (&one.refresh, 120)] {
        let found:bool=sqlx::query_scalar("SELECT EXISTS(SELECT FROM identity.tokens WHERE session_id=$1 AND purpose=$2 AND digest=$3 AND expires_at-issued_at=make_interval(secs=>$4::int))")
            .bind(one.session_id).bind(token.purpose().database_value()).bind(&token.digest().for_storage()[..]).bind(seconds).fetch_one(&mut *tx).await.unwrap();
        assert!(found);
    }
    assert!(!revoke(&mut tx, Uuid::nil(), one.session_id).await.unwrap());
    assert!(revoke(&mut tx, id, one.session_id).await.unwrap());
    assert!(!revoke(&mut tx, id, one.session_id).await.unwrap());
    assert!(resolve(&mut tx, &one.access).await.unwrap().is_none());
    assert!(resolve(&mut tx, &two.access).await.unwrap().is_some());
    tx.rollback().await.unwrap();
    assert_eq!(count(&mut db).await, 0);
}
