//! Rollback-only integration test; never run against a shared or production DB.

use sk_conversions::{ConversionError, ConversionRequest, convert};
use sqlx::{Connection, PgConnection};
use uuid::Uuid;

#[tokio::test]
#[ignore = "requires the migrated local Stamps Kitchen development database"]
async fn exact_pairs_and_source_eligibility() {
    // Require explicit opt-in and reject non-local database endpoints.
    assert_eq!(std::env::var("SK_RUN_LOCAL_DB_TESTS").as_deref(), Ok("1"));
    let _ = dotenvy::dotenv();
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let options: sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    assert!(matches!(
        options.get_host(),
        "localhost" | "127.0.0.1" | "::1"
    ));
    // Permit only explicitly approved local database ports.
    let expected_port: u16 = std::env::var("SK_LOCAL_DB_TEST_PORT")
        .unwrap_or_else(|_| "5433".to_owned())
        .parse()
        .expect("Invalid local test port");
    assert!(matches!(expected_port, 5433 | 5434));
    assert_eq!(options.get_port(), expected_port);
    assert_eq!(options.get_database(), Some("stamps_kitchen"));
    assert_eq!(options.get_username(), "sk_dev");
    let mut conn = PgConnection::connect_with(&options).await.unwrap();
    // The fixture is isolated from normal reads and rolled back at the end.
    let mut tx = conn.begin().await.unwrap();
    let ingredient: Uuid =
        sqlx::query_scalar("SELECT id FROM food.v_active_ingredients WHERE code = 'MILK_WHOLE'")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    let units: (Uuid, Uuid, Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT (SELECT id FROM food.units WHERE code='ML'), (SELECT id FROM food.units WHERE code='G'), (SELECT id FROM food.units WHERE code='KG'), (SELECT id FROM food.units WHERE code='L'), (SELECT id FROM food.units WHERE code='KCAL')",
    ).fetch_one(&mut *tx).await.unwrap();
    let (ml, g, kg, l, kcal) = units;
    let mut req = ConversionRequest {
        ingredient_id: ingredient,
        quantity: "2.5".to_owned(),
        from_unit_id: kg,
        to_unit_id: g,
    };
    assert_eq!(convert(&mut tx, &req).await.unwrap().quantity, "2500");
    req.from_unit_id = kcal;
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::IncompatibleUnit)
    ));
    req.from_unit_id = ml;
    req.quantity = "invalid".to_owned();
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::InvalidQuantity(_))
    ));
    req.quantity = "10".to_owned();
    req.ingredient_id = Uuid::nil();
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::ResourceNotFound)
    ));
    req.ingredient_id = ingredient;
    req.to_unit_id = Uuid::nil();
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::ResourceNotFound)
    ));
    req.to_unit_id = g;
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::RuleUnavailable)
    ));
    // Deliberately synthetic factor; this is NOT a milk density reference.
    let source: Uuid = sqlx::query_scalar(
        "INSERT INTO nutrition.data_sources (code,name,source_version,terms_reference,storage_allowed,reuse_allowed,verified_at) VALUES ('TEST_003C','Synthetic rollback fixture',uuidv7()::text,'TEST ONLY',true,true,now()) RETURNING id",
    ).fetch_one(&mut *tx).await.unwrap();
    let rule: Uuid = sqlx::query_scalar(
        "INSERT INTO food.ingredient_conversions (ingredient_id,from_unit_id,from_dimension,to_unit_id,to_dimension,factor,source_id,source_record_reference,estimated,selected) VALUES ($1,$2,'VOLUME',$3,'MASS',2.5,$4,'TEST ONLY',true,true) RETURNING id",
    ).bind(ingredient).bind(ml).bind(g).bind(source).fetch_one(&mut *tx).await.unwrap();
    let result = convert(&mut tx, &req).await.unwrap();
    assert_eq!(result.quantity, "25");
    assert!(result.estimated);
    assert_eq!(
        result.source_reference,
        format!("SK:conversion:{rule}:revision:1")
    );
    // Do not derive reverse or alternate-pair rules.
    req.from_unit_id = g;
    req.to_unit_id = ml;
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::RuleUnavailable)
    ));
    req.from_unit_id = l;
    req.to_unit_id = g;
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::RuleUnavailable)
    ));
    req.from_unit_id = ml;
    // Unverified or non-reusable sources cannot be used.
    sqlx::query("UPDATE nutrition.data_sources SET reuse_allowed=false WHERE id=$1")
        .bind(source)
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::RuleUnavailable)
    ));
    sqlx::query(
        "UPDATE nutrition.data_sources SET reuse_allowed=true, verified_at=NULL WHERE id=$1",
    )
    .bind(source)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::RuleUnavailable)
    ));
    sqlx::query(
        "UPDATE nutrition.data_sources SET verified_at=now(), retention_days=1 WHERE id=$1",
    )
    .bind(source)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE food.ingredient_conversions SET created_at=now()-interval '2 days' WHERE id=$1",
    )
    .bind(rule)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert!(matches!(
        convert(&mut tx, &req).await,
        Err(ConversionError::RuleUnavailable)
    ));
    tx.rollback().await.unwrap();
}
