use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn calendar_journey() {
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
    let (_, owner) = account(&app, &pool, "owner010ghi@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other010ghi@sample.invalid").await;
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
    let (meal, food, unit, _) = sqlx::query_as::<_, (String, String, String, String)>(
        "SELECT c.id::text,i.id::text,u.id::text,o.product_id::text FROM food.recipe_categories c
 CROSS JOIN food.ingredients i CROSS JOIN food.units u CROSS JOIN grocery.offers o
 WHERE c.code='SNACK' AND i.code='LENTILS_DRY' AND u.code='G' AND o.store_sku='A4'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (diner, _) = call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/diners"),
        &owner,
        "diner-create-010ghi",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let draft = json!({"household_id":h,"title":"Test lentils","language":"en","visibility":"PRIVATE",
 "meal_type_ids":[meal],"methods":[{"name":"Fixture","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"200","unit_id":unit}],"steps":[{"order":1,"instruction":"Synthetic pricing fixture only"}]}]});
    call(
        &app,
        "POST",
        "/api/v1/recipes",
        &owner,
        "calendar-recipe-001",
        draft,
        201,
    )
    .await;
    let (second, _) = call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/diners"),
        &owner,
        "second-diner-010ghi",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let settings = format!("{ROOT}/{h}/planning-defaults");
    call(&app, "GET", &settings, &other, "", Value::Null, 404).await;
    let (initial, headers) = call(&app, "GET", &settings, &owner, "", Value::Null, 200).await;
    assert_eq!(initial["days"], 7);
    let tag = headers["etag"].to_str().unwrap();
    let defaults = json!({"days":30,"meals":["SNACK"],"shopping_strategy":"CHEAPEST_BASKET","budget_fils":20000,"equipment_mode":"AUTOMATIC"});
    call(&app, "PUT", &settings, &owner, "", defaults.clone(), 428).await;
    let (saved, _) = call(&app, "PUT", &settings, &owner, tag, defaults.clone(), 200).await;
    assert_eq!(saved, defaults);
    call(&app, "PUT", &settings, &owner, tag, defaults, 412).await;
    let mut req = json!({"days":30,"start_date":"2028-02-28","meal_types":["SNACK"],"language":"en",
 "diner_ids":[diner["id"]],"allergy_declaration":"NONE_DECLARED","budget_fils":20000,
 "strategy":"CHEAPEST_BASKET","repeat_every_days":1,"snack_occasions_per_day":1});
    let (month, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(month["status"], "WITHIN_BUDGET", "{month}");
    assert_eq!(month["requested_occasions"], 30);
    assert_eq!(month["meals"][1]["date"], "2028-02-29");
    assert_eq!(month["meals"][29]["date"], "2028-03-28");
    assert_eq!(month["requirements"][0]["amount"], "3000");
    assert_eq!(month["basket"]["total_fils"], 2340);
    req["days"] = json!(1);
    req["snack_occasions_per_day"] = json!(3);
    let (three, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(three["meals"][2]["slot_index"], 3);
    assert_eq!(three["requirements"][0]["amount"], "300");
    req["diner_ids"] = json!([diner["id"], second["id"]]);
    req["occasions"] = json!([
 {"date":"2028-02-28","meal_type":"SNACK","slot_index":2,"diner_ids":[second["id"],diner["id"]]},
 {"date":"2028-02-28","meal_type":"SNACK","slot_index":1,"diner_ids":[diner["id"]]}]);
    let (custom, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(custom["meals"][0]["servings"], "1");
    assert_eq!(custom["meals"][1]["servings"], "2");
    assert_eq!(custom["requirements"][0]["amount"], "300");
    let save =
        json!({"plan_id":Uuid::new_v4().to_string(),"revision":1,"request":req,"expected":custom});
    call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/saved-plans"),
        &owner,
        "",
        save,
        200,
    )
    .await;
    for (field, value) in [
        ("days", json!(31)),
        ("start_date", json!("2027-02-29")),
        ("snack_occasions_per_day", json!(4)),
        ("repeat_every_days", json!(0)),
    ] {
        let mut bad = req.clone();
        bad[field] = value;
        call(&app, "POST", &url, &owner, "", bad, 422).await;
    }
    req["occasions"][0]["slot_index"] = json!(1);
    call(&app, "POST", &url, &owner, "", req.clone(), 422).await;
    req["occasions"][0]["slot_index"] = json!(2);
    req["occasions"][0]["diner_ids"] = json!([Uuid::new_v4().to_string()]);
    call(&app, "POST", &url, &owner, "", req, 422).await;
}
