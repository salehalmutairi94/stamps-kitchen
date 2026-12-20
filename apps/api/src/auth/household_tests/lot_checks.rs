use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn lot_journey() {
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
    let (_, owner) = account(&app, &pool, "owner012def@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other012def@sample.invalid").await;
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
        "diner-create-012def",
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
        "settlement-create-012def",
        draft,
        201,
    )
    .await;
    let root = format!("{ROOT}/{h}");
    let request = json!({"days":2,"start_date":"2027-02-01","meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":3000,"strategy":"SINGLE_STORE","extras":[{"product_id":tissue,"packages":1}]});
    let (expected, _) = call(&app, "POST", &url, &owner, "", request.clone(), 200).await;
    assert_eq!(expected["basket"]["total_fils"], 2360, "{expected}");
    let pid = Uuid::new_v4().to_string();
    call(
        &app,
        "POST",
        &format!("{root}/saved-plans"),
        &owner,
        "",
        json!({"plan_id":pid,"revision":1,"request":request,"expected":expected}),
        200,
    )
    .await;
    let (list, _) = call(
        &app,
        "POST",
        &format!("{root}/shopping-lists"),
        &owner,
        "",
        json!({"plan_id":pid,"revision":1}),
        200,
    )
    .await;
    let path = format!("{root}/shopping-lists/{}", list["id"].as_str().unwrap());
    let pay = format!("{path}/purchases");
    let events = format!("{path}/trip-events");
    let (first, _) = call(
        &app,
        "POST",
        &pay,
        &owner,
        "lot-check-lentil-001",
        json!({"version":list["version"],"position":1,"packages":2,"paid_fils":1560}),
        200,
    )
    .await;
    let (full, _) = call(
        &app,
        "POST",
        &pay,
        &owner,
        "lot-check-tissue-001",
        json!({"version":first["version"],"position":2,"packages":1,"paid_fils":800}),
        200,
    )
    .await;
    let (page, _) = call(
        &app,
        "GET",
        &format!("{path}/purchase-history"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    let purchases = page["items"].as_array().unwrap();
    let food_purchase = &purchases.iter().find(|r| r["item_position"] == 1).unwrap()["id"];
    let tissue_purchase = &purchases.iter().find(|r| r["item_position"] == 2).unwrap()["id"];
    let imports = format!("{root}/pantry-imports");
    let lots = format!("{root}/pantry-lots");
    let locations = format!("{root}/pantry-locations");
    let (food_bin, _) = call(
        &app,
        "POST",
        &locations,
        &owner,
        "lot-food-cabinet-001",
        json!({"kind":"CUPBOARD","name":"Dry goods"}),
        201,
    )
    .await;
    let (shelf, _) = call(
        &app,
        "POST",
        &locations,
        &owner,
        "lot-paper-cabinet-001",
        json!({"kind":"SUPPLIES","name":"Paper"}),
        201,
    )
    .await;
    let key = "lot-check-import-001";
    let data = json!({"list_id":list["id"],"purchase_id":food_purchase,"confirm_household_stock":true,"location_id":food_bin["id"]});
    call(&app, "POST", &imports, &owner, key, data.clone(), 409).await;
    let (closed, _) = call(
        &app,
        "POST",
        &events,
        &owner,
        "lot-check-complete-001",
        json!({"version":full["version"],"kind":"COMPLETE","accept_outstanding":false}),
        200,
    )
    .await;
    call(&app, "POST", &imports, &other, key, data.clone(), 404).await;
    let ((opened, headers), (same, _)) = tokio::join!(
        call(&app, "POST", &imports, &owner, key, data.clone(), 201),
        call(&app, "POST", &imports, &owner, key, data.clone(), 201)
    );
    assert_eq!(opened, same);
    assert_eq!(opened["available_quantity"], "2000");
    assert_eq!(opened["unit"], "G");
    assert_eq!(opened["expiry_status"], "UNDATED");
    call(
        &app,
        "POST",
        &imports,
        &owner,
        "lot-second-import-001",
        data.clone(),
        409,
    )
    .await;
    let mut paper = json!({"list_id":list["id"],"purchase_id":tissue_purchase,"confirm_household_stock":true,"location_id":food_bin["id"]});
    call(
        &app,
        "POST",
        &imports,
        &owner,
        "lot-paper-import-001",
        paper.clone(),
        409,
    )
    .await;
    paper["location_id"] = shelf["id"].clone();
    let (supply, _) = call(
        &app,
        "POST",
        &imports,
        &owner,
        "lot-paper-import-001",
        paper,
        201,
    )
    .await;
    assert_eq!(supply["available_quantity"], "4");
    assert_eq!(supply["unit"], "EA");
    assert!(supply.get("ingredient_id").is_none());
    let lot = headers["location"].to_str().unwrap();
    let original = headers["etag"].to_str().unwrap();
    let day = sqlx::query_scalar::<_, String>(
        "SELECT to_char((statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date+3,'YYYY-MM-DD')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut assignment = json!({"location_id":shelf["id"],"expires_on":day});
    call(&app, "PUT", lot, &owner, original, assignment.clone(), 422).await;
    assignment["location_id"] = Value::Null;
    let (updated, after) = call(&app, "PUT", lot, &owner, original, assignment.clone(), 200).await;
    assert_eq!(updated["expiry_status"], "SOON");
    call(&app, "PUT", lot, &owner, original, assignment.clone(), 412).await;
    let (soon, _) = call(
        &app,
        "GET",
        &format!("{lots}?status=SOON"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    assert_eq!(soon["items"], json!([updated]));
    let mut refund = json!({"version":closed["version"],"kind":"REFUND","purchase_id":food_purchase,"packages":0,"paid_fils":10,"delivery_fils":0});
    let (discount, _) = call(
        &app,
        "POST",
        &events,
        &owner,
        "lot-price-refund-001",
        refund.clone(),
        200,
    )
    .await;
    let (unchanged, _) = call(&app, "GET", lot, &owner, "", Value::Null, 200).await;
    assert_eq!(unchanged, updated);
    refund["version"] = discount["version"].clone();
    refund["packages"] = json!(1);
    refund["paid_fils"] = json!(780);
    for _ in 0..2 {
        call(
            &app,
            "POST",
            &events,
            &owner,
            "lot-pack-refund-001",
            refund.clone(),
            200,
        )
        .await;
    }
    call(
        &app,
        "PUT",
        lot,
        &owner,
        after["etag"].to_str().unwrap(),
        assignment,
        412,
    )
    .await;
    let (now, _) = call(&app, "GET", lot, &owner, "", Value::Null, 200).await;
    assert_eq!(now["available_quantity"], "1000");
    assert_eq!(now["unmatched_return_quantity"], "0");
    let (receipt, _) = call(&app, "POST", &imports, &owner, key, data, 201).await;
    assert_eq!(receipt, opened);
    let (all, _) = call(&app, "GET", &lots, &owner, "", Value::Null, 200).await;
    assert_eq!(all["items"].as_array().unwrap().len(), 2);
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM household.pantry_returns WHERE purchase_id=$1",
    )
    .bind(Uuid::parse_str(food_purchase.as_str().unwrap()).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 1);
    let history = format!("{root}/pantry/{}/movements", opened["id"].as_str().unwrap());
    let (before, _) = call(&app, "GET", &history, &owner, "", Value::Null, 200).await;
    assert_eq!(before["audit"]["returned"], "1000");
    call(
        &app,
        "POST",
        &history,
        &owner,
        "movement-before-return",
        json!({"kind":"CONSUME","quantity":"750","unit_id":unit}),
        200,
    )
    .await;
    let (latest, _) = call(&app, "GET", &path, &owner, "", Value::Null, 200).await;
    let last = json!({"version":latest["version"],"kind":"REFUND","purchase_id":food_purchase,"packages":1,"paid_fils":770,"delivery_fils":0});
    for _ in 0..2 {
        call(
            &app,
            "POST",
            &events,
            &owner,
            "movement-final-refund",
            last.clone(),
            200,
        )
        .await;
    }
    let (audit, _) = call(&app, "GET", &history, &owner, "", Value::Null, 200).await;
    assert_eq!(audit["audit"]["balanced"], true);
    assert_eq!(audit["audit"]["ledger_quantity"], "0");
    assert_eq!(audit["audit"]["returned"], "1250");
    assert_eq!(audit["items"][0]["unmatched"], "750");
    assert_eq!(audit["items"].as_array().unwrap().len(), 4);
}
