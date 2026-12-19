use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn planner_journey() {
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
    let (_, owner) = account(&app, &pool, "owner010abc@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other010abc@sample.invalid").await;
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
        "diner-create-010abc",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let mut draft = json!({"household_id":h,"title":"Test lentils","language":"en","visibility":"PRIVATE",
 "meal_type_ids":[meal],"methods":[{"name":"Fixture","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"500","unit_id":unit}],"steps":[{"order":1,"instruction":"Synthetic pricing fixture only"}]}]});
    let (cheap, _) = call(
        &app,
        "POST",
        "/api/v1/recipes",
        &owner,
        "planner-recipe-001",
        draft.clone(),
        201,
    )
    .await;
    draft["title"] = json!("Large fixture");
    draft["methods"][0]["ingredients"][0]["quantity"] = json!("1200");
    call(
        &app,
        "POST",
        "/api/v1/recipes",
        &owner,
        "planner-recipe-002",
        draft,
        201,
    )
    .await;
    let mut req = json!({"days":2,"meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":525,"strategy":"CHEAPEST_BASKET"});
    call(&app, "POST", &url, &other, "", req.clone(), 404).await;
    let (plan, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(plan["status"], "WITHIN_BUDGET", "{plan}");
    assert_eq!(plan["menus_checked"], 4);
    assert_eq!(plan["meals"][0]["recipe_id"], cheap["id"]);
    assert_eq!(plan["meals"][1]["day"], 2);
    assert_eq!(plan["requirements"][0]["amount"], "500");
    assert_eq!(plan["basket"]["items"][0]["packages"], 1);
    assert_eq!(plan["basket"]["total_fils"], 525);
    req["extras"] = json!([{"product_id":tissue,"packages":1}]);
    req["budget_fils"] = json!(1424);
    let (over, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(over["status"], "OVER_BUDGET");
    assert_eq!(over["basket"]["shortfall_fils"], 1);
    assert_eq!(over["meals"].as_array().unwrap().len(), 2);
    req["strategy"] = json!("SELECTED_STORES");
    let (no_prices, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(no_prices["status"], "NO_PRICED_PLAN");
    req["strategy"] = json!("SINGLE_STORE");
    req["days"] = json!(7);
    let (bounded, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(bounded["status"], "SEARCH_LIMIT");
    req["days"] = json!(0);
    call(&app, "POST", &url, &owner, "", req.clone(), 422).await;
    req["days"] = json!(1);
    req["allergy_declaration"] = json!("UNKNOWN");
    let (review, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(review["status"], "DECLARATION_REVIEW");
    req["allergy_declaration"] = json!("NONE_DECLARED");
    let rules = format!("{ROOT}/{h}/restrictions");
    let (_, headers) = call(&app, "GET", &rules, &owner, "", Value::Null, 200).await;
    call(
        &app,
        "PUT",
        &rules,
        &owner,
        headers["etag"].to_str().unwrap(),
        json!({"preferences":[],"restrictions":[{"kind":"INGREDIENT","target_id":food}]}),
        200,
    )
    .await;
    let (blocked, _) = call(&app, "POST", &url, &owner, "", req, 200).await;
    assert_eq!(blocked["status"], "NO_ELIGIBLE_METHOD");
    assert_eq!(blocked["diet_filtered"], 2);
}
