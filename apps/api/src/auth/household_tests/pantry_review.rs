use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn pantry_lifecycle() {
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
    let (_, owner) = account(&app, &pool, "owner012mno@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other012mno@sample.invalid").await;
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
    let url = format!("{ROOT}/{h}/meal-plan-previews");
    let (meal, food, unit) = sqlx::query_as::<_, (String, String, String)>(
        "SELECT c.id::text,i.id::text,u.id::text FROM food.recipe_categories c
 CROSS JOIN food.ingredients i CROSS JOIN food.units u
 WHERE c.code='DINNER' AND i.code='LENTILS_DRY' AND u.code='G'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (diner, _) = call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/diners"),
        &owner,
        "diner-create-012mno",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let draft = json!({"household_id":h,"title":"Test lentils","language":"en","visibility":"PRIVATE",
 "meal_type_ids":[meal],"methods":[{"name":"Fixture","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"1500","unit_id":unit}],"steps":[{"order":1,"instruction":"Synthetic pricing fixture only"}]}]});
    call(
        &app,
        "POST",
        "/api/v1/recipes",
        &owner,
        "settlement-create-012mno",
        draft,
        201,
    )
    .await;
    let date = sqlx::query_scalar::<_, String>(
        "SELECT to_char((statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date+3,'YYYY-MM-DD')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let req = json!({"use_pantry":true,"days":2,"start_date":date,"meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":900,"strategy":"SINGLE_STORE"});
    let base = format!("{ROOT}/{h}/pantry");
    let plans = format!("{ROOT}/{h}/saved-plans");
    let lists = format!("{ROOT}/{h}/shopping-lists");
    let opening = json!({"ingredient_id":food,"quantity":"1500","unit_id":unit});
    let (lot, _) = call(
        &app,
        "POST",
        &base,
        &owner,
        "review-opening-012mno",
        opening,
        201,
    )
    .await;
    let id = lot["id"].as_str().unwrap();
    let path = format!("{base}/{id}/movements");
    let (covered, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(covered["basket"]["total_fils"], 0, "{covered}");
    assert_eq!(covered["pantry"]["reserved"], false);
    let pid = Uuid::new_v4().to_string();
    let save = |revision: i32, snapshot: &Value| json!({"plan_id":pid,"revision":revision,"request":req,"expected":snapshot});
    let source = |revision: i32| json!({"plan_id":pid,"revision":revision});
    call(&app, "POST", &plans, &owner, "", save(1, &covered), 200).await;
    let first = format!("{plans}/{pid}/1");
    call(&app, "GET", &first, &other, "", Value::Null, 404).await;
    let action = json!({"kind":"CONSUME","unit_id":unit,"quantity":"500"});
    let key = "review-consume-012mno";
    let (receipt, _) = call(&app, "POST", &path, &owner, key, action.clone(), 200).await;
    assert_eq!(receipt["available_quantity"], "1000");
    call(&app, "POST", &lists, &owner, "", source(1), 409).await;
    call(&app, "POST", &plans, &owner, "", save(2, &covered), 409).await;
    let (past, _) = call(&app, "GET", &first, &owner, "", Value::Null, 200).await;
    assert_eq!(past["snapshot"], covered);
    let (exact, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(exact["requirements"][0]["amount"], "500");
    assert_eq!(exact["basket"]["total_fils"], 525, "{exact}");
    call(&app, "POST", &plans, &owner, "", save(2, &exact), 200).await;
    let (list, _) = call(&app, "POST", &lists, &owner, "", source(2), 200).await;
    assert_eq!(list["pantry_mode"], "PANTRY_FIRST");
    assert!(!list.to_string().contains(id));
    assert!(list.get("pantry").is_none());
    let waste = json!({"kind":"WASTE","unit_id":unit,"quantity":"0.001"});
    let (now, _) = call(
        &app,
        "POST",
        &path,
        &owner,
        "review-waste-012mno",
        waste,
        200,
    )
    .await;
    assert_eq!(now["available_quantity"], "999.999");
    let (retry, _) = call(&app, "POST", &path, &owner, key, action, 200).await;
    assert_eq!(retry, receipt);
    let (over, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(over["requirements"][0]["amount"], "500.001");
    assert_eq!(over["basket"]["total_fils"], 880, "{over}");
    let (existing, _) = call(&app, "POST", &lists, &owner, "", source(2), 200).await;
    assert_eq!(existing["id"], list["id"]);
    assert_eq!(existing["total_fils"], 525);
    // Restore the original quantity. The new stock revision still invalidates the old preview.
    let restore =
        json!({"kind":"CORRECT","quantity":"1500","unit_id":unit,"expected_etag":now["etag"]});
    call(
        &app,
        "POST",
        &path,
        &owner,
        "review-restore-012mno",
        restore,
        200,
    )
    .await;
    let (fresh, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(fresh["basket"], covered["basket"]);
    assert_ne!(
        fresh["pantry"]["allocations"][0]["revision"],
        covered["pantry"]["allocations"][0]["revision"]
    );
    call(&app, "POST", &lists, &owner, "", source(1), 409).await;
    call(&app, "POST", &plans, &owner, "", save(3, &fresh), 200).await;
    let (empty, _) = call(&app, "POST", &lists, &owner, "", source(3), 200).await;
    assert_eq!(empty["status"], "NO_PURCHASE_REQUIRED");
    let (history, _) = call(&app, "GET", &path, &owner, "", Value::Null, 200).await;
    assert_eq!(history["items"].as_array().unwrap().len(), 4);
    assert_eq!(history["audit"]["balanced"], true);
    assert_eq!(history["audit"]["ledger_quantity"], "1500");
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM household.shopping_lists WHERE plan_id=$1",
    )
    .bind(Uuid::parse_str(&pid).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    let errors = sqlx::query_scalar::<_, i64>(include_str!("pantry_review.sql"))
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(errors, 0, "pantry ledger inconsistencies");
}
