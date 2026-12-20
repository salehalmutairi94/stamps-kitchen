use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn trip_journey() {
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
    let (_, owner) = account(&app, &pool, "owner011def@sample.invalid").await;
    let (uid, other) = account(&app, &pool, "other011def@sample.invalid").await;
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
        "diner-create-011def",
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
        "trip-create-011def",
        draft,
        201,
    )
    .await;
    let household = Uuid::parse_str(h).unwrap();
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES($1,$2,'EDITOR')",
    )
    .bind(household)
    .bind(uid)
    .execute(&pool)
    .await
    .unwrap();
    let lists = format!("{ROOT}/{h}/shopping-lists");
    let saved = format!("{ROOT}/{h}/saved-plans");
    let pid = Uuid::new_v4().to_string();
    let req = json!({"days":1,"meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":1100,"strategy":"SINGLE_STORE"});
    let (expected, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(expected["basket"]["total_fils"], 880, "{expected}");
    call(
        &app,
        "POST",
        &saved,
        &owner,
        "",
        json!({"plan_id":pid,"revision":1,"request":req,"expected":expected}),
        200,
    )
    .await;
    let (list, headers) = call(
        &app,
        "POST",
        &lists,
        &owner,
        "",
        json!({"plan_id":pid,"revision":1}),
        200,
    )
    .await;
    call(
        &app,
        "POST",
        &saved,
        &owner,
        "",
        json!({"plan_id":pid,"revision":2,"request":req,"expected":expected}),
        200,
    )
    .await;
    let (second_list, _) = call(
        &app,
        "POST",
        &lists,
        &owner,
        "",
        json!({"plan_id":pid,"revision":2}),
        200,
    )
    .await;
    let path = format!("{lists}/{}", list["id"].as_str().unwrap());
    let share = format!("{path}/sharing");
    let swap = format!("{path}/substitutions");
    let receipts = format!("{path}/purchases");
    let tag = headers["etag"].to_str().unwrap();
    call(&app, "GET", &path, &other, "", Value::Null, 404).await;
    call(
        &app,
        "PUT",
        &share,
        &other,
        tag,
        json!({"shared":true}),
        404,
    )
    .await;
    let (shared, headers) = call(
        &app,
        "PUT",
        &share,
        &owner,
        tag,
        json!({"shared":true}),
        200,
    )
    .await;
    assert_eq!(shared["shared"], true);
    let (copy, _) = call(&app, "GET", &path, &other, "", Value::Null, 200).await;
    assert!(copy["plan_id"].is_null());
    let edit = json!({"checked":[1]});
    call(&app, "PUT", &path, &other, tag, edit.clone(), 412).await;
    let (checked, _) = call(
        &app,
        "PUT",
        &path,
        &other,
        headers["etag"].to_str().unwrap(),
        edit,
        200,
    )
    .await;
    let offer = sqlx::query_scalar::<_, String>(
        "SELECT id::text FROM grocery.offers WHERE store_sku='A500'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut change = json!({"version":checked["version"],"offer_id":offer,"position":1});
    call(&app, "POST", &swap, &other, "", change.clone(), 404).await;
    let (quote, _) = call(&app, "POST", &swap, &owner, "", change.clone(), 200).await;
    assert_eq!(quote["total_fils"], 950, "{quote}");
    change["expected"] = quote.clone();
    call(&app, "POST", &swap, &owner, "", change.clone(), 422).await;
    change["label_reviewed"] = json!(true);
    change["expected"]["total_fils"] = json!(1);
    call(&app, "POST", &swap, &owner, "", change.clone(), 409).await;
    change["expected"] = quote;
    let (updated, _) = call(&app, "POST", &swap, &owner, "", change.clone(), 200).await;
    assert_eq!(updated["original_fils"], 880);
    assert_eq!(updated["checked"], json!([]));
    let mut pay = json!({"version":updated["version"],"position":1,"packages":1,"paid_fils":450,"delivery_fils":100});
    let first = "trip-first-payment-001";
    let (one, _) = call(&app, "POST", &receipts, &other, first, pay.clone(), 200).await;
    assert_eq!(one["spending"]["actual_fils"], 550);
    let (again, _) = call(&app, "POST", &receipts, &other, first, pay.clone(), 200).await;
    assert_eq!(again, one);
    change["version"] = one["version"].clone();
    call(&app, "POST", &swap, &owner, "", change, 409).await;
    pay["version"] = one["version"].clone();
    call(&app, "POST", &receipts, &other, first, pay.clone(), 409).await;
    let second = "trip-second-payment-002";
    call(&app, "POST", &receipts, &owner, second, pay.clone(), 409).await;
    pay["delivery_fils"] = Value::Null;
    pay["paid_fils"] = json!(600);
    let (done, headers) = call(&app, "POST", &receipts, &owner, second, pay.clone(), 200).await;
    assert_eq!(done["spending"]["actual_fils"], 1150);
    assert_eq!(done["spending"]["balance_fils"], -50);
    assert_eq!(done["spending"]["variance_fils"], 200);
    assert_eq!(done["spending"]["items"][0]["packages"], 2);
    pay["version"] = done["version"].clone();
    call(
        &app,
        "POST",
        &receipts,
        &owner,
        "trip-third-payment-003",
        pay,
        409,
    )
    .await;
    call(
        &app,
        "PUT",
        &share,
        &owner,
        headers["etag"].to_str().unwrap(),
        json!({"shared":false}),
        200,
    )
    .await;
    call(&app, "GET", &path, &other, "", Value::Null, 404).await;
    let blocked = format!(
        "{lists}/{}/substitutions",
        second_list["id"].as_str().unwrap()
    );
    let request = json!({"version":second_list["version"],"offer_id":offer,"position":1});
    let (before, _) = call(&app, "POST", &blocked, &owner, "", request.clone(), 200).await;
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
    let mut stale = request;
    stale["expected"] = before;
    stale["label_reviewed"] = json!(true);
    call(&app, "POST", &blocked, &owner, "", stale, 409).await;
}
