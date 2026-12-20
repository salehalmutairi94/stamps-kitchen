use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn inventory_journey() {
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
    let (_, owner) = account(&app, &pool, "owner012jkl@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other012jkl@sample.invalid").await;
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
    let (meal, food, unit, tissue) = sqlx::query_as::<_, (String, String, String, String)>(
        "SELECT c.id::text,i.id::text,u.id::text,o.product_id::text FROM food.recipe_categories c
 CROSS JOIN food.ingredients i CROSS JOIN food.units u CROSS JOIN grocery.offers o
 WHERE c.code='DINNER' AND i.code='LENTILS_DRY' AND u.code='G' AND o.store_sku='A4'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (diner, _) = call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/diners"),
        &owner,
        "diner-create-012jkl",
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
        "settlement-create-012jkl",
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
    let mut req = json!({"days":2,"start_date":date,"meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":900,"strategy":"SINGLE_STORE"});
    let (plain, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(plain["basket"]["total_fils"], 1375, "{plain}");
    assert!(plain.get("pantry").is_none());
    let base = format!("{ROOT}/{h}/pantry");
    let entry = |q: &str| json!({"ingredient_id":food,"quantity":q,"unit_id":unit});
    call(
        &app,
        "POST",
        &base,
        &owner,
        "inventory-undated-012jkl",
        entry("250"),
        201,
    )
    .await;
    let mut dated = entry("1000");
    dated["expires_on"] = json!(date);
    call(
        &app,
        "POST",
        &base,
        &owner,
        "inventory-dated-012jkl",
        dated,
        201,
    )
    .await;
    let mut expired = entry("2000");
    expired["expires_on"] = json!("2000-01-01");
    call(
        &app,
        "POST",
        &base,
        &owner,
        "inventory-expired-012jkl",
        expired,
        201,
    )
    .await;
    let (disabled, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(disabled, plain);
    req["use_pantry"] = json!(true);
    call(&app, "POST", &url, &other, "", req.clone(), 404).await;
    let (preview, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(preview["basket"]["total_fils"], 525, "{preview}");
    assert_eq!(preview["basket"]["remaining_fils"], 375);
    assert_eq!(preview["pantry"]["gross_requirements"][0]["amount"], "1500");
    assert_eq!(preview["requirements"][0]["amount"], "500");
    let allocations = &preview["pantry"]["allocations"];
    assert_eq!(allocations.as_array().unwrap().len(), 2);
    assert_eq!(allocations[0]["amount"], "750");
    assert_eq!(allocations[0]["expires_on"], date);
    assert_eq!(allocations[1]["amount"], "250");
    assert!(allocations[1]["expires_on"].is_null());
    assert_eq!(allocations[1]["meal_position"], 2);
    let (repeat, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(repeat, preview);
    let mut partial = req.clone();
    partial["budget_fils"] = json!(0);
    partial["reducible_meals"] = json!([2]);
    let (proposal, _) = call(&app, "POST", &url, &owner, "", partial, 200).await;
    assert_eq!(
        proposal["alternative"]["basket"]["total_fils"], 0,
        "{proposal}"
    );
    assert_eq!(
        proposal["alternative"]["pantry"]["allocations"][0]["amount"],
        "750"
    );
    let plans = format!("{ROOT}/{h}/saved-plans");
    let lists = format!("{ROOT}/{h}/shopping-lists");
    let pid = Uuid::new_v4().to_string();
    for rev in 1..=2 {
        call(
            &app,
            "POST",
            &plans,
            &owner,
            "",
            json!({"plan_id":pid,"revision":rev,"request":req,"expected":preview}),
            200,
        )
        .await;
    }
    let (list, _) = call(
        &app,
        "POST",
        &lists,
        &owner,
        "",
        json!({"plan_id":pid,"revision":1}),
        200,
    )
    .await;
    assert_eq!(list["total_fils"], 525);
    call(
        &app,
        "POST",
        &base,
        &owner,
        "inventory-final-012jkl",
        entry("500"),
        201,
    )
    .await;
    call(
        &app,
        "POST",
        &lists,
        &owner,
        "",
        json!({"plan_id":pid,"revision":2}),
        409,
    )
    .await;
    req["budget_fils"] = json!(0);
    req["mix_packs"] = json!(true);
    let (zero, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(zero["status"], "WITHIN_BUDGET", "{zero}");
    assert_eq!(zero["basket"]["total_fils"], 0);
    assert_eq!(zero["basket"]["stores"], json!([]));
    assert_eq!(zero["requirements"], json!([]));
    call(
        &app,
        "POST",
        &plans,
        &owner,
        "",
        json!({"plan_id":pid,"revision":3,"request":req,"expected":zero}),
        200,
    )
    .await;
    let (empty, _) = call(
        &app,
        "POST",
        &lists,
        &owner,
        "",
        json!({"plan_id":pid,"revision":3}),
        200,
    )
    .await;
    assert_eq!(empty["status"], "NO_PURCHASE_REQUIRED");
    req["extras"] = json!([{"product_id":tissue,"packages":1}]);
    let (extra, _) = call(&app, "POST", &url, &owner, "", req, 200).await;
    assert_eq!(extra["basket"]["total_fils"], 900, "{extra}");
    assert_eq!(extra["requirements"].as_array().unwrap().len(), 1);
}
