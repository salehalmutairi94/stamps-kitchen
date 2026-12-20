use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn revision_journey() {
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
    let (_, owner) = account(&app, &pool, "owner010def@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other010def@sample.invalid").await;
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
        "diner-create-010def",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let mut draft = json!({"household_id":h,"title":"Test lentils","language":"en","visibility":"PRIVATE",
 "meal_type_ids":[meal],"methods":[{"name":"Fixture","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"500","unit_id":unit}],"steps":[{"order":1,"instruction":"Synthetic pricing fixture only"}]}]});
    call(
        &app,
        "POST",
        "/api/v1/recipes",
        &owner,
        "revision-recipe-001",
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
        "revision-recipe-002",
        draft,
        201,
    )
    .await;
    let mut req = json!({"days":2,"meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":525,"strategy":"CHEAPEST_BASKET"});
    req["prefer_variety"] = json!(true);
    req["budget_fils"] = json!(900);
    let (plan, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(plan["basket"]["total_fils"], 880, "{plan}");
    assert_eq!(plan["lowest_cost_option"]["basket"]["total_fils"], 525);
    assert_ne!(plan["meals"][0]["recipe_id"], plan["meals"][1]["recipe_id"]);
    let saved = format!("{ROOT}/{h}/saved-plans");
    let id = Uuid::new_v4().to_string();
    let mut data = json!({"plan_id":id,"revision":1,"request":req,"expected":plan});
    call(&app, "POST", &saved, &other, "", data.clone(), 404).await;
    for _ in 0..2 {
        call(&app, "POST", &saved, &owner, "", data.clone(), 200).await;
    }
    data["revision"] = json!(3);
    call(&app, "POST", &saved, &owner, "", data.clone(), 409).await;
    data["revision"] = json!(2);
    data["expected"]["basket"]["total_fils"] = json!(1);
    call(&app, "POST", &saved, &owner, "", data.clone(), 409).await;
    req["budget_fils"] = json!(525);
    let (cheap, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(cheap["basket"]["total_fils"], 525);
    data["request"] = req.clone();
    data["expected"] = cheap;
    call(&app, "POST", &saved, &owner, "", data.clone(), 200).await;
    let (list, _) = call(&app, "GET", &saved, &owner, "", Value::Null, 200).await;
    assert_eq!(list["items"][0]["revision"], 2);
    let first = format!("{saved}/{id}/1");
    let (old, _) = call(&app, "GET", &first, &owner, "", Value::Null, 200).await;
    assert_eq!(old["snapshot"], plan);
    call(&app, "GET", &first, &other, "", Value::Null, 404).await;
    let mutation =
        sqlx::query("UPDATE household.plan_revisions SET request='{}'::jsonb WHERE plan_id=$1")
            .bind(Uuid::parse_str(&id).unwrap())
            .execute(&pool)
            .await
            .unwrap_err();
    assert_eq!(
        mutation.as_database_error().unwrap().code().as_deref(),
        Some("23514")
    );
    req["max_per_recipe"] = json!(1);
    req["days"] = json!(3);
    let (blocked, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(blocked["status"], "REPETITION_LIMIT");
    req["days"] = json!(2);
    req["max_per_recipe"] = json!(2);
    req["extras"] = json!([{"product_id":tissue,"packages":1}]);
    req["optional_product_id"] = json!(tissue);
    let (over, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(over["status"], "OVER_BUDGET");
    assert_eq!(over["alternative"]["basket"]["total_fils"], 525);
    assert_eq!(over["alternative"]["requires_acceptance"], true);
    assert_eq!(over["alternative"]["meals"].as_array().unwrap().len(), 2);
    data["request"] = req;
    data["revision"] = json!(3);
    data["expected"] = over;
    call(&app, "POST", &saved, &owner, "", data, 409).await;
}
