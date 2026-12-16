//! Mutation and concurrency checks. Run only against a disposable pilot clone.
use sk_conversions::ConversionError;
use sk_nutrition::{Coverage, NutritionError};
use sk_nutrition_service::{
    IngredientLine, NutritionRequest, NutritionResponse, ServiceError, calculate,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;
use uuid::Uuid;

async fn run(pool: &PgPool, statement: &str) {
    // Every mutation must affect precisely one expected fixture row.
    assert_eq!(
        sqlx::query(statement)
            .execute(pool)
            .await
            .unwrap()
            .rows_affected(),
        1,
        "{statement}"
    );
}

async fn id(pool: &PgPool, query: &str, code: &str) -> Uuid {
    sqlx::query_scalar(query)
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn request(ingredient: Uuid, unit: Uuid, quantity: &str, nutrient: &str) -> NutritionRequest {
    NutritionRequest {
        ingredients: vec![IngredientLine {
            ingredient_id: ingredient,
            quantity: quantity.into(),
            unit_id: unit,
        }],
        servings: "1".into(),
        nutrient_codes: vec![nutrient.into()],
    }
}

fn expect(response: &NutritionResponse, amount: Option<&str>, coverage: Coverage) {
    assert_eq!(response.nutrients.len(), 1);
    assert_eq!(response.nutrients[0].total.as_deref(), amount);
    assert_eq!(response.nutrients[0].per_serving.as_deref(), amount);
    assert_eq!(response.nutrients[0].coverage, coverage);
}

async fn unknown(pool: &PgPool, request: &NutritionRequest) {
    let response = calculate(pool, request).await.unwrap();
    expect(&response, None, Coverage::Unknown);
    assert!(response.ingredients[0].profile.is_none());
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires a disposable stamps_kitchen_003e4 database with the exact pilot cloned"]
async fn reliability_and_concurrent_revision() {
    // Never fall back to DATABASE_URL; verify server identity before any mutation.
    assert_eq!(
        std::env::var("SK_RUN_RELIABILITY_TESTS").as_deref(),
        Ok("1")
    );
    let url =
        std::env::var("SK_NUTRITION_TEST_DATABASE_URL").expect("configure disposable database URL");
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .unwrap();
    let identity: (String, String) =
        sqlx::query_as("SELECT current_database()::text, current_user::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(identity, ("stamps_kitchen_003e4".into(), "sk_dev".into()));
    let counts: (i64, i64, i64, i64, i64) = sqlx::query_as("SELECT (SELECT count(*) FROM nutrition.data_sources), (SELECT count(*) FROM nutrition.nutrition_profiles), (SELECT count(*) FROM nutrition.v_eligible_profiles), (SELECT count(*) FROM nutrition.nutrient_values), (SELECT count(*) FROM food.ingredient_conversions)").fetch_one(&pool).await.unwrap();
    assert_eq!(counts, (1, 5, 5, 170, 0));
    let banana = id(
        &pool,
        "SELECT id FROM food.ingredients WHERE code=$1",
        "BANANA_RAW",
    )
    .await;
    let carrot = id(
        &pool,
        "SELECT id FROM food.ingredients WHERE code=$1",
        "CARROT_RAW",
    )
    .await;
    let cumin = id(
        &pool,
        "SELECT id FROM food.ingredients WHERE code=$1",
        "CUMIN",
    )
    .await;
    let g = id(&pool, "SELECT id FROM food.units WHERE code=$1", "G").await;
    let kg = id(&pool, "SELECT id FROM food.units WHERE code=$1", "KG").await;
    let profile: Uuid = sqlx::query_scalar("SELECT id FROM nutrition.v_eligible_profiles WHERE ingredient_id=$1 AND source_record_reference='FDC:173944' AND revision=1").bind(banana).fetch_one(&pool).await.unwrap();
    let nutrient = id(
        &pool,
        "SELECT id FROM nutrition.nutrients WHERE code=$1",
        "PROTEIN",
    )
    .await;
    let req = request(banana, g, "100", "PROTEIN");
    expect(
        &calculate(&pool, &req).await.unwrap(),
        Some("1.09"),
        Coverage::Complete,
    );
    let verified: String = sqlx::query_scalar("SELECT verified_at::text FROM nutrition.data_sources WHERE code='USDA_FDC_SR_LEGACY' AND source_version='2018-04' AND storage_allowed AND reuse_allowed AND retention_days IS NULL").fetch_one(&pool).await.unwrap();
    let created: String =
        sqlx::query_scalar("SELECT created_at::text FROM nutrition.nutrition_profiles WHERE id=$1")
            .bind(profile)
            .fetch_one(&pool)
            .await
            .unwrap();

    // Permission and verification must affect the public repository, not just SQL views.
    run(
        &pool,
        "UPDATE nutrition.data_sources SET reuse_allowed=false WHERE code='USDA_FDC_SR_LEGACY'",
    )
    .await;
    unknown(&pool, &req).await;
    run(
        &pool,
        "UPDATE nutrition.data_sources SET reuse_allowed=true WHERE code='USDA_FDC_SR_LEGACY'",
    )
    .await;
    run(
        &pool,
        "UPDATE nutrition.data_sources SET verified_at=NULL WHERE code='USDA_FDC_SR_LEGACY'",
    )
    .await;
    unknown(&pool, &req).await;
    assert_eq!(sqlx::query("UPDATE nutrition.data_sources SET verified_at=$1::text::timestamptz WHERE code='USDA_FDC_SR_LEGACY'").bind(verified).execute(&pool).await.unwrap().rows_affected(), 1);
    println!("PASS: reuse revocation and verification removal");

    // Expire only the banana profile; the carrot contribution remains known.
    run(
        &pool,
        "UPDATE nutrition.data_sources SET retention_days=1 WHERE code='USDA_FDC_SR_LEGACY'",
    )
    .await;
    assert_eq!(
        sqlx::query(
            "UPDATE nutrition.nutrition_profiles SET created_at=now()-interval '2 days' WHERE id=$1"
        )
        .bind(profile)
        .execute(&pool)
        .await
        .unwrap()
        .rows_affected(),
        1
    );
    unknown(&pool, &req).await;
    // Explicitly refresh the carrot fixture inside the disposable DB for deterministic expiry testing.
    let carrot_profile: Uuid =
        sqlx::query_scalar("SELECT id FROM nutrition.nutrition_profiles WHERE ingredient_id=$1")
            .bind(carrot)
            .fetch_one(&pool)
            .await
            .unwrap();
    let carrot_created: String =
        sqlx::query_scalar("SELECT created_at::text FROM nutrition.nutrition_profiles WHERE id=$1")
            .bind(carrot_profile)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        sqlx::query("UPDATE nutrition.nutrition_profiles SET created_at=now() WHERE id=$1")
            .bind(carrot_profile)
            .execute(&pool)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    let mut mixed = request(banana, g, "100", "PROTEIN");
    mixed.ingredients.push(IngredientLine {
        ingredient_id: carrot,
        quantity: "100".into(),
        unit_id: g,
    });
    expect(
        &calculate(&pool, &mixed).await.unwrap(),
        Some("0.93"),
        Coverage::Partial,
    );
    run(
        &pool,
        "UPDATE nutrition.data_sources SET retention_days=NULL WHERE code='USDA_FDC_SR_LEGACY'",
    )
    .await;
    for (pid, timestamp) in [(profile, created), (carrot_profile, carrot_created)] {
        assert_eq!(sqlx::query("UPDATE nutrition.nutrition_profiles SET created_at=$1::text::timestamptz WHERE id=$2").bind(timestamp).bind(pid).execute(&pool).await.unwrap().rows_affected(), 1);
    }
    println!("PASS: source retention and mixed coverage");

    // Inactive resource tests, with each fixture restored before the next case.
    run(
        &pool,
        "UPDATE food.ingredients SET active=false WHERE code='BANANA_RAW'",
    )
    .await;
    assert!(matches!(
        calculate(&pool, &req).await,
        Err(ServiceError::Conversion(ConversionError::ResourceNotFound))
    ));
    run(
        &pool,
        "UPDATE food.ingredients SET active=true WHERE code='BANANA_RAW'",
    )
    .await;
    run(
        &pool,
        "UPDATE nutrition.nutrients SET active=false WHERE code='PROTEIN'",
    )
    .await;
    assert!(
        matches!(calculate(&pool, &req).await, Err(ServiceError::UnknownNutrient(code)) if code == "PROTEIN")
    );
    run(
        &pool,
        "UPDATE nutrition.nutrients SET active=true WHERE code='PROTEIN'",
    )
    .await;
    run(&pool, "UPDATE food.units SET active=false WHERE code='KG'").await;
    assert!(matches!(
        calculate(&pool, &request(banana, kg, "0.1", "PROTEIN")).await,
        Err(ServiceError::Conversion(ConversionError::ResourceNotFound))
    ));
    run(&pool, "UPDATE food.units SET active=true WHERE code='KG'").await;
    run(
        &pool,
        "UPDATE food.units SET active=false WHERE code='KCAL'",
    )
    .await;
    assert!(
        matches!(calculate(&pool, &request(banana, g, "100", "ENERGY_KCAL")).await, Err(ServiceError::UnknownNutrient(code)) if code == "ENERGY_KCAL")
    );
    run(&pool, "UPDATE food.units SET active=true WHERE code='KCAL'").await;
    println!("PASS: inactive ingredient, nutrient, input unit and canonical unit");

    // A selected but unsupported basis must fail instead of being treated as 100 grams.
    assert_eq!(
        sqlx::query("UPDATE nutrition.nutrition_profiles SET basis_quantity=50 WHERE id=$1")
            .bind(profile)
            .execute(&pool)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    assert!(matches!(
        calculate(&pool, &req).await,
        Err(ServiceError::UnsupportedProfileBasis)
    ));
    assert_eq!(
        sqlx::query("UPDATE nutrition.nutrition_profiles SET basis_quantity=100 WHERE id=$1")
            .bind(profile)
            .execute(&pool)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    println!("PASS: unsupported profile basis");

    // Exercise actual stored partial coverage and an absent nutrient row.
    assert_eq!(sqlx::query("UPDATE nutrition.nutrient_values SET coverage='PARTIAL' WHERE profile_id=$1 AND nutrient_id=$2").bind(profile).bind(nutrient).execute(&pool).await.unwrap().rows_affected(), 1);
    expect(
        &calculate(&pool, &req).await.unwrap(),
        Some("1.09"),
        Coverage::Partial,
    );
    assert_eq!(
        sqlx::query("DELETE FROM nutrition.nutrient_values WHERE profile_id=$1 AND nutrient_id=$2")
            .bind(profile)
            .bind(nutrient)
            .execute(&pool)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    let absent = calculate(&pool, &req).await.unwrap();
    expect(&absent, None, Coverage::Unknown);
    assert!(absent.ingredients[0].profile.is_some());
    assert_eq!(sqlx::query("INSERT INTO nutrition.nutrient_values(profile_id,nutrient_id,unit_id,amount,coverage) VALUES ($1,$2,$3,1.09,'COMPLETE')").bind(profile).bind(nutrient).bind(g).execute(&pool).await.unwrap().rows_affected(), 1);
    println!("PASS: stored partial and absent nutrient row");
    assert!(matches!(
        calculate(
            &pool,
            &request(cumin, g, "999999999999.999999", "ENERGY_KCAL")
        )
        .await,
        Err(ServiceError::Arithmetic(NutritionError::Overflow))
    ));
    println!("PASS: arithmetic overflow");

    // Hold a table lock until the real service has acquired its earlier snapshot.
    // Observe the blocked nutrient SELECT, rather than assuming timing from a sleep.
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("SET LOCAL statement_timeout = '15s'")
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("LOCK TABLE nutrition.nutrient_values IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *writer)
        .await
        .unwrap();
    let reader_pool = pool.clone();
    let reader = tokio::spawn(async move {
        let mut input = request(banana, g, "100", "PROTEIN");
        input.ingredients.push(input.ingredients[0].clone());
        calculate(&reader_pool, &input).await
    });
    let blocked = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname=current_database() AND pid<>pg_backend_pid() AND wait_event_type='Lock' AND query LIKE '%FROM nutrition.nutrient_values v%')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }).await;
    assert!(
        blocked.is_ok(),
        "reader did not reach locked nutrient query"
    );
    assert_eq!(
        sqlx::query("UPDATE nutrition.nutrition_profiles SET selected=false WHERE id=$1")
            .bind(profile)
            .execute(&mut *writer)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    let revision2: Uuid = sqlx::query_scalar("INSERT INTO nutrition.nutrition_profiles(ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension,revision,selected) SELECT ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension,2,true FROM nutrition.nutrition_profiles WHERE id=$1 RETURNING id").bind(profile).fetch_one(&mut *writer).await.unwrap();
    assert_eq!(sqlx::query("INSERT INTO nutrition.nutrient_values(profile_id,nutrient_id,unit_id,amount,coverage) SELECT $1,nutrient_id,unit_id,CASE WHEN nutrient_id=$2 THEN 9.09 ELSE amount END,coverage FROM nutrition.nutrient_values WHERE profile_id=$3").bind(revision2).bind(nutrient).bind(profile).execute(&mut *writer).await.unwrap().rows_affected(), 34);
    writer.commit().await.unwrap();
    let old = tokio::time::timeout(Duration::from_secs(10), reader)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    expect(&old, Some("2.18"), Coverage::Complete);
    assert_eq!(old.ingredients.len(), 2);
    assert!(old.ingredients.iter().all(|line| {
        line.profile
            .as_ref()
            .is_some_and(|p| p.profile_id == profile && p.revision == 1)
    }));
    let new = calculate(&pool, &req).await.unwrap();
    expect(&new, Some("9.09"), Coverage::Complete);
    assert_eq!(
        new.ingredients[0].profile.as_ref().unwrap().profile_id,
        revision2
    );
    assert_eq!(new.ingredients[0].profile.as_ref().unwrap().revision, 2);
    // Remove the synthetic revision and restore the original selected profile.
    let mut cleanup = pool.begin().await.unwrap();
    assert_eq!(
        sqlx::query("DELETE FROM nutrition.nutrient_values WHERE profile_id=$1")
            .bind(revision2)
            .execute(&mut *cleanup)
            .await
            .unwrap()
            .rows_affected(),
        34
    );
    assert_eq!(
        sqlx::query("DELETE FROM nutrition.nutrition_profiles WHERE id=$1")
            .bind(revision2)
            .execute(&mut *cleanup)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    assert_eq!(
        sqlx::query("UPDATE nutrition.nutrition_profiles SET selected=true WHERE id=$1")
            .bind(profile)
            .execute(&mut *cleanup)
            .await
            .unwrap()
            .rows_affected(),
        1
    );
    cleanup.commit().await.unwrap();
    expect(
        &calculate(&pool, &req).await.unwrap(),
        Some("1.09"),
        Coverage::Complete,
    );
    let final_counts: (i64, i64, i64, i64, i64) = sqlx::query_as("SELECT (SELECT count(*) FROM nutrition.data_sources), (SELECT count(*) FROM nutrition.nutrition_profiles), (SELECT count(*) FROM nutrition.v_eligible_profiles), (SELECT count(*) FROM nutrition.nutrient_values), (SELECT count(*) FROM food.ingredient_conversions)").fetch_one(&pool).await.unwrap();
    assert_eq!(final_counts, counts);
    println!("PASS: concurrent revision snapshot and fixture restoration");
    pool.close().await;
}
