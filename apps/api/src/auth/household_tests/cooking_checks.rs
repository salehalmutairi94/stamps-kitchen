use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn cooking_journey() {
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
    let (_, owner) = account(&app, &pool, "owner014jkl@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other014jkl@sample.invalid").await;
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
    let url = format!("{ROOT}/{h}/cooking-preview");
    let (banana,lentils)=sqlx::query_as::<_,(String,String)>(
 "SELECT a.id::text,b.id::text FROM food.ingredients a CROSS JOIN food.ingredients b WHERE a.code='BANANA_RAW' AND b.code='LENTILS_DRY'")
 .fetch_one(&pool).await.unwrap();
    let list = json!({"action":"LIST","ingredient_id":banana});
    call(&app, "POST", &url, &other, "", list.clone(), 404).await;
    let (empty, _) = call(&app, "POST", &url, &owner, "", list.clone(), 200).await;
    assert_eq!(empty["trials"], json!([]));
    let trial=sqlx::query_scalar::<_,String>(
 r#"WITH src AS (
 INSERT INTO nutrition.data_sources(code,name,source_version,terms_reference,storage_allowed,reuse_allowed,verified_at)
 VALUES('TEST_PREVIEW','Disposable','1','fixture',true,true,now()) RETURNING id)
 INSERT INTO nutrition.cooking_trials(profile_id,method_code,revision,raw_g,cooked_g,retention,source_id,source_ref,reviewed_by)
 SELECT p.id,'BAKE',1,100,80,'{"ENERGY_KCAL":1,"FAT":0}',src.id,'fixture','ci-private'
 FROM nutrition.v_eligible_profiles p CROSS JOIN src WHERE p.ingredient_id=$1::text::uuid RETURNING id::text"#)
 .bind(&banana).fetch_one(&pool).await.unwrap();
    let (available, _) = call(&app, "POST", &url, &owner, "", list.clone(), 200).await;
    assert_eq!(available["trials"][0]["trial_id"], trial);
    assert!(!available.to_string().contains("ci-private"));
    let req = json!({"action":"ESTIMATE","ingredient_id":banana,"trial_id":trial,"grams":"160","input_state":"COOKED"});
    call(&app, "POST", &url, &other, "", req.clone(), 404).await;
    let (estimate, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(estimate["raw_g"], "200");
    assert_eq!(estimate["mass_delta_g"], "-40");
    assert!(estimate["water_delta_g"].is_null());
    let rows = estimate["nutrients"].as_array().unwrap();
    assert_eq!(rows.len(), 34);
    let energy = rows.iter().find(|v| v["code"] == "ENERGY_KCAL").unwrap();
    assert_eq!(energy["total"], "178");
    assert_eq!(energy["per_100g"], "111.25");
    assert!(rows.iter().any(|v| v["code"] == "FAT" && v["total"] == "0"));
    assert!(
        rows.iter()
            .any(|v| v["code"] == "PROTEIN" && v["coverage"] == "UNKNOWN" && v["total"].is_null())
    );
    for (field, value) in [
        ("ingredient_id", json!(lentils)),
        ("grams", json!("1e3")),
        ("input_state", json!("RAW")),
        ("trial_id", json!(Uuid::new_v4().to_string())),
    ] {
        let mut invalid = req.clone();
        invalid[field] = value;
        call(&app, "POST", &url, &owner, "", invalid, 422).await;
    }
    sqlx::query("UPDATE nutrition.data_sources SET reuse_allowed=false WHERE code='TEST_PREVIEW'")
        .execute(&pool)
        .await
        .unwrap();
    call(&app, "POST", &url, &owner, "", req, 422).await;
    let (after, _) = call(&app, "POST", &url, &owner, "", list, 200).await;
    assert_eq!(after["trials"], json!([]));
}
