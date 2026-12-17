//! Runs in an isolated PostgreSQL database created by the CI test role.
use sk_auth::{Password, hash_password};
use sk_households::*;
use sk_identity::{Issued, Locale, Registration, candidate, open_session, register, sessions};
use sqlx::{
    Connection, PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use uuid::Uuid;

fn password() -> Password {
    Password::new("household fixture only".into()).unwrap()
}

async fn login(db: &mut PgConnection, email: &str) -> (Uuid, Issued) {
    let user = Registration {
        email,
        display_name: "صالح",
        accepted_terms_version: "test",
        locale: Locale::Arabic,
    };
    let id = register(db, user, hash_password(password()).await.unwrap())
        .await
        .unwrap();
    sqlx::query("UPDATE identity.accounts SET verified_at=now() WHERE id=$1")
        .bind(id)
        .execute(&mut *db)
        .await
        .unwrap();
    let proof = candidate(db, email)
        .await
        .unwrap()
        .unwrap()
        .verify(password())
        .await
        .unwrap();
    (id, open_session(db, proof, 900, 3600).await.unwrap())
}

async fn exercise(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    for sql in [
        "CREATE SCHEMA identity; CREATE SCHEMA household;",
        include_str!("../../../migrations/20261216060000_account_sessions.up.sql"),
        include_str!("../../../migrations/20261216101000_household_foundation.up.sql"),
    ] {
        sqlx::raw_sql(sql).execute(&mut *db).await.unwrap();
    }
    let (owner, a) = login(&mut db, "a@example.invalid").await;
    let (member, b) = login(&mut db, "b@example.invalid").await;
    let token = &a.access;
    assert_eq!(
        create(&mut db, &a.refresh, "Test").await,
        Err(Error::Unauthorized)
    );
    assert_eq!(create(&mut db, token, " ").await, Err(Error::InvalidName));
    // Force a second-write failure inside a savepoint, then inspect the enclosing transaction.
    {
        let mut tx = db.begin().await.unwrap();
        sqlx::query(
            "ALTER TABLE household.memberships ADD CONSTRAINT test_failure CHECK(false) NOT VALID",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        assert_eq!(
            create(&mut tx, token, "Rollback").await,
            Err(Error::Database)
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM household.households")
                .fetch_one(&mut *tx)
                .await
                .unwrap(),
            0
        );
        tx.rollback().await.unwrap();
    }
    let first = create(&mut db, token, " بيتنا ").await.unwrap();
    let second = create(&mut db, token, "Home").await.unwrap();
    let id = first.id;
    assert_eq!(first.name, "بيتنا");
    assert_eq!(first.role, Role::Owner);
    assert_eq!(first.currency, "KWD");
    assert_eq!(first.timezone, "Asia/Kuwait");
    assert_eq!(first.revision, 1);
    assert_eq!(get(&mut db, token, id).await.unwrap(), first);
    let page = list(&mut db, token, None, 1).await.unwrap();
    let later = list(&mut db, token, page.next, 1).await.unwrap();
    assert_eq!(page.next, Some(id.min(second.id)));
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id, id.min(second.id));
    assert_eq!(later.items.len(), 1);
    assert_eq!(later.items[0].id, id.max(second.id));
    assert_eq!(later.next, None);
    assert!(
        list(&mut db, &b.access, None, 100)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    for target in [id, Uuid::nil()] {
        assert_eq!(get(&mut db, &b.access, target).await, Err(Error::NotFound));
        assert_eq!(
            rename(&mut db, &b.access, target, 1, "Other").await,
            Err(Error::NotFound)
        );
    }
    // Each non-owner can read only the shared household. A stale revision cannot reveal owner data.
    for (code, role) in [
        ("EDITOR", Role::Editor),
        ("COOK", Role::Cook),
        ("SHOPPER", Role::Shopper),
        ("VIEWER", Role::Viewer),
    ] {
        sqlx::query(
            "INSERT INTO household.memberships(household_id,user_id,role) VALUES ($1,$2,$3)
                     ON CONFLICT (household_id,user_id) DO UPDATE SET role=excluded.role",
        )
        .bind(id)
        .bind(member)
        .bind(code)
        .execute(&mut *db)
        .await
        .unwrap();
        assert_eq!(get(&mut db, &b.access, id).await.unwrap().role, role);
        assert_eq!(
            list(&mut db, &b.access, None, 20)
                .await
                .unwrap()
                .items
                .len(),
            1
        );
        assert_eq!(
            get(&mut db, &b.access, second.id).await,
            Err(Error::NotFound)
        );
        assert_eq!(
            rename(&mut db, &b.access, id, 1, "Other").await,
            Err(Error::Forbidden)
        );
        assert_eq!(
            rename(&mut db, &b.access, id, 99, "Other").await,
            Err(Error::Forbidden)
        );
    }
    sqlx::query("DELETE FROM household.memberships WHERE household_id=$1 AND user_id=$2")
        .bind(id)
        .bind(member)
        .execute(&mut *db)
        .await
        .unwrap();
    assert_eq!(get(&mut db, &b.access, id).await, Err(Error::NotFound));
    // Two independent connections use the same version. Verify both outcomes and final storage.
    let mut other = pool.acquire().await.unwrap();
    let (left, right) = tokio::join!(
        rename(&mut db, token, id, 1, "A"),
        rename(&mut other, token, id, 1, "B")
    );
    other.close().await.unwrap();
    let winner = match (left, right) {
        (Ok(h), Err(Error::StaleRevision)) | (Err(Error::StaleRevision), Ok(h)) => h,
        outcomes => panic!("unexpected rename outcomes {outcomes:?}"),
    };
    assert_eq!(winner.revision, 2);
    assert_eq!(get(&mut db, token, id).await.unwrap(), winner);
    for change in ["verified_at=NULL", "verified_at=now(),disabled_at=now()"] {
        sqlx::query(&format!(
            "UPDATE identity.accounts SET {change} WHERE id=$1"
        ))
        .bind(owner)
        .execute(&mut *db)
        .await
        .unwrap();
        assert_eq!(get(&mut db, token, id).await, Err(Error::Unauthorized));
        assert_eq!(
            rename(&mut db, token, id, 2, "Denied").await,
            Err(Error::Unauthorized)
        );
    }
    sqlx::query("UPDATE identity.accounts SET disabled_at=NULL WHERE id=$1")
        .bind(owner)
        .execute(&mut *db)
        .await
        .unwrap();
    assert_eq!(get(&mut db, token, id).await.unwrap(), winner);
    sessions::logout(&pool, token, sessions::Scope::Current)
        .await
        .unwrap();
    assert_eq!(
        list(&mut db, token, None, 20).await,
        Err(Error::Unauthorized)
    );
    assert_eq!(
        create(&mut db, token, "Denied").await,
        Err(Error::Unauthorized)
    );
    db.close().await.unwrap();
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn household_repository() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let opts: PgConnectOptions = std::env::var("SK_HOUSEHOLD_TEST_URL")
        .unwrap()
        .parse()
        .unwrap();
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(opts.clone())
        .await
        .unwrap();
    let name = format!("sk004g2_{}", Uuid::new_v4().simple());
    sqlx::query(&format!("CREATE DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_with(opts.database(&name).options([("lock_timeout", "5s")]))
        .await
        .unwrap();
    // Keep cleanup outside the test task so an assertion failure still releases the database.
    let local = tokio::task::LocalSet::new();
    let result = local
        .run_until(local.spawn_local(exercise(pool.clone())))
        .await;
    drop(local);
    pool.close().await;
    sqlx::query(&format!("DROP DATABASE {name}"))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
    result.unwrap();
}
