use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn nutrition_coverage_journey() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let opts: PgConnectOptions = std::env::var("SK_MARKET_TEST_URL")
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(opts.get_database(), Some("stamps_kitchen_009abc"));
    assert!(matches!(opts.get_host(), "localhost" | "127.0.0.1" | "::1"));
    assert!(
        opts.get_port() == 5434
            || (opts.get_port() == 5433
                && std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true"))
    );
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(opts)
        .await
        .unwrap();
    let app = with_delivery(&pool, Arc::new(Some(EmailKey::random().unwrap())))
        .with_state(AppState { db: pool.clone() });
    let (_, owner) = account(&app, &pool, "owner014abc@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other014abc@sample.invalid").await;
    let (home, _) = call(
        &app,
        "POST",
        ROOT,
        &owner,
        KEY,
        json!({"name":"بيتنا"}),
        201,
    )
    .await;
    let h = home["id"].as_str().unwrap();
    let url = format!("{ROOT}/{h}/nutrition-coverage");
    let (banana,missing)=sqlx::query_as::<_,(String,String)>(
 "SELECT i.id::text,a.id::text FROM food.ingredients i CROSS JOIN food.v_active_ingredients a
 WHERE i.code='BANANA_RAW' AND NOT EXISTS(SELECT FROM nutrition.v_eligible_profiles p WHERE p.ingredient_id=a.id)
 ORDER BY a.id LIMIT 1").fetch_one(&pool).await.unwrap();
    let req = json!({"ingredient_ids":[banana,missing],"nutrient_codes":["ENERGY_KCAL","VITAMIN_K","TRANS_FAT"]});
    call(&app, "POST", &url, &other, "", req.clone(), 404).await;
    let (result, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(result["requested_pairs"], 6);
    assert_eq!(result["complete_pairs"], 2, "{result}");
    let first = &result["items"][0];
    assert_eq!(first["profile"]["record"], "FDC:173944");
    assert_eq!(first["profile"]["basis_grams"], 100);
    assert_eq!(first["preparation_state"], "RAW");
    assert_eq!(first["nutrients"][0]["amount"], "89");
    assert_eq!(first["nutrients"][1]["reason"], "UNKNOWN");
    assert!(first["nutrients"][1]["amount"].is_null());
    assert_eq!(first["nutrients"][2]["amount"], "0");
    let absent = &result["items"][1];
    assert_eq!(absent["status"], "NO_ELIGIBLE_PROFILE");
    assert!(absent["profile"].is_null());
    assert!(absent["nutrients"][0]["amount"].is_null());
    for (field, bad) in [
        ("ingredient_ids", json!([])),
        ("ingredient_ids", json!([banana, banana])),
        ("ingredient_ids", json!([Uuid::new_v4().to_string()])),
        ("nutrient_codes", json!(["UNKNOWN_014"])),
        ("nutrient_codes", json!(["PROTEIN", "PROTEIN"])),
        ("nutrient_codes", json!([])),
    ] {
        let mut invalid = req.clone();
        invalid[field] = bad;
        call(&app, "POST", &url, &owner, "", invalid, 422).await;
    }
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE nutrition.data_sources SET reuse_allowed=false WHERE code='USDA_FDC_SR_LEGACY'",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    let raw = sqlx::query_scalar::<_, String>(include_str!("../diners/nutrition_coverage.sql"))
        .bind(vec![Uuid::parse_str(&banana).unwrap()])
        .bind(vec![String::from("PROTEIN")])
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let hidden: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(hidden["complete_pairs"], 0);
    assert!(hidden["items"][0]["profile"].is_null());
    assert!(hidden["items"][0]["nutrients"][0]["amount"].is_null());
}
