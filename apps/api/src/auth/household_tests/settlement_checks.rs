use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn settlement_journey() {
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
    let (_, owner) = account(&app, &pool, "owner011ghi@sample.invalid").await;
    let (uid, other) = account(&app, &pool, "other011ghi@sample.invalid").await;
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
        "diner-create-011ghi",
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
        "settlement-create-011ghi",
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
    let req = json!({"days":2,"meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":1500,"strategy":"SINGLE_STORE"});
    let (expected, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(expected["basket"]["total_fils"], 1375, "{expected}");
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
    let events = format!("{path}/trip-events");
    let log = format!("{path}/purchase-history");
    let pay = format!("{path}/purchases");
    let (shared, _) = call(
        &app,
        "PUT",
        &share,
        &owner,
        headers["etag"].to_str().unwrap(),
        json!({"shared":true}),
        200,
    )
    .await;
    let order = json!({"version":shared["version"],"position":1,"packages":2,"paid_fils":900,"delivery_fils":100});
    let key = "settlement-first-buy";
    let (first, _) = call(&app, "POST", &pay, &other, key, order.clone(), 200).await;
    assert_eq!(first["spending"]["actual_fils"], 1000);
    let (page, _) = call(&app, "GET", &log, &owner, "", Value::Null, 200).await;
    let purchase = &page["items"][0]["id"];
    let amend = json!({"kind":"CORRECTION","version":first["version"],"purchase_id":purchase,
 "packages":1,"paid_fils":425,"delivery_fils":100});
    let edit_key = "settlement-correct-001";
    call(&app, "POST", &events, &other, edit_key, amend.clone(), 404).await;
    let (edited, _) = call(&app, "POST", &events, &owner, edit_key, amend.clone(), 200).await;
    assert_eq!(edited["spending"]["actual_fils"], 525);
    assert_eq!(edited["spending"]["outstanding"][0]["packages"], 2);
    let (again, _) = call(&app, "POST", &events, &owner, edit_key, amend.clone(), 200).await;
    assert_eq!(again, edited);
    let mut invalid = amend.clone();
    invalid["version"] = edited["version"].clone();
    invalid["packages"] = json!(4);
    call(
        &app,
        "POST",
        &events,
        &owner,
        edit_key,
        invalid.clone(),
        409,
    )
    .await;
    call(
        &app,
        "POST",
        &events,
        &owner,
        "settlement-over-limit",
        invalid,
        409,
    )
    .await;
    let finish_key = "settlement-complete-001";
    let mut close =
        json!({"kind":"COMPLETE","version":edited["version"],"accept_outstanding":false});
    call(
        &app,
        "POST",
        &events,
        &owner,
        finish_key,
        close.clone(),
        409,
    )
    .await;
    let mut more = json!({"version":edited["version"],"position":1,"packages":2,"paid_fils":850});
    let (filled, _) = call(
        &app,
        "POST",
        &pay,
        &owner,
        "settlement-second-buy",
        more.clone(),
        200,
    )
    .await;
    assert_eq!(filled["spending"]["actual_fils"], 1375);
    assert_eq!(filled["spending"]["outstanding"], json!([]));
    call(
        &app,
        "POST",
        &events,
        &owner,
        finish_key,
        close.clone(),
        409,
    )
    .await;
    close["version"] = filled["version"].clone();
    let (closed, tags) = call(
        &app,
        "POST",
        &events,
        &owner,
        finish_key,
        close.clone(),
        200,
    )
    .await;
    assert_eq!(closed["trip_state"], "COMPLETED");
    assert_eq!(closed["closing_summary"]["actual_fils"], 1375);
    call(&app, "POST", &events, &owner, finish_key, close, 200).await;
    call(
        &app,
        "PUT",
        &path,
        &owner,
        tags["etag"].to_str().unwrap(),
        json!({"checked":[1]}),
        409,
    )
    .await;
    more["version"] = closed["version"].clone();
    call(
        &app,
        "POST",
        &pay,
        &owner,
        "settlement-buy-closed",
        more,
        409,
    )
    .await;
    call(&app, "POST", &pay, &other, key, order, 200).await;
    let mut refund = json!({"kind":"REFUND","version":closed["version"],"purchase_id":purchase,
 "packages":1,"paid_fils":426,"delivery_fils":100});
    let refund_key = "settlement-refund-001";
    call(
        &app,
        "POST",
        &events,
        &owner,
        refund_key,
        refund.clone(),
        409,
    )
    .await;
    refund["paid_fils"] = json!(425);
    let (net, _) = call(
        &app,
        "POST",
        &events,
        &owner,
        refund_key,
        refund.clone(),
        200,
    )
    .await;
    let (replay, _) = call(&app, "POST", &events, &owner, refund_key, refund, 200).await;
    assert_eq!(net, replay);
    assert_eq!(net["trip_state"], "COMPLETED");
    assert_eq!(net["closing_summary"], closed["closing_summary"]);
    assert_eq!(net["spending"]["actual_fils"], 850);
    assert_eq!(net["spending"]["balance_fils"], 650);
    assert_eq!(net["spending"]["variance_fils"], -525);
    let (history, _) = call(&app, "GET", &events, &owner, "", Value::Null, 200).await;
    assert_eq!(history["items"].as_array().unwrap().len(), 3);
    let (ledger, _) = call(&app, "GET", &log, &owner, "", Value::Null, 200).await;
    let original = ledger["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| &x["id"] == purchase)
        .unwrap();
    assert_eq!(original["original_paid_fils"], 900);
    assert_eq!(original["paid_fils"], 0);
    let second = format!("{lists}/{}", second_list["id"].as_str().unwrap());
    call(
        &app,
        "GET",
        &format!("{second}/purchase-history"),
        &other,
        "",
        Value::Null,
        404,
    )
    .await;
    let (partial, _) = call(
        &app,
        "POST",
        &format!("{second}/purchases"),
        &owner,
        "settlement-partial-001",
        json!({"version":second_list["version"],"position":1,"packages":1,"paid_fils":425}),
        200,
    )
    .await;
    let mut cross = amend;
    cross["version"] = partial["version"].clone();
    let target = format!("{second}/trip-events");
    call(
        &app,
        "POST",
        &target,
        &owner,
        "settlement-cross-list",
        cross,
        404,
    )
    .await;
    let (result, _) = call(
        &app,
        "POST",
        &target,
        &owner,
        "settlement-partial-end",
        json!({"version":partial["version"],"kind":"COMPLETE","accept_outstanding":true}),
        200,
    )
    .await;
    assert_eq!(result["closing_summary"]["outstanding"][0]["packages"], 2);

    let monthly = format!("{ROOT}/{h}/monthly-spending");
    let periods = sqlx::query_as::<_, (i32, i32)>(
        "SELECT DISTINCT extract(year FROM d)::integer,extract(month FROM d)::integer FROM
 (SELECT p.recorded_at AT TIME ZONE 'Asia/Kuwait' d FROM household.shopping_purchases p
 JOIN household.shopping_lists l ON l.id=p.list_id WHERE l.household_id=$1
 UNION ALL SELECT e.recorded_at AT TIME ZONE 'Asia/Kuwait' FROM household.trip_events e
 JOIN household.shopping_lists l ON l.id=e.list_id WHERE l.household_id=$1) dates",
    )
    .bind(household)
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut mine = 0_i64;
    let mut visible = 0_i64;
    for (year, month) in periods {
        let period = json!({"year":year,"month":month,"budget_fils":1000});
        let (own, _) = call(&app, "POST", &monthly, &owner, "", period.clone(), 200).await;
        let (shared_report, _) = call(&app, "POST", &monthly, &other, "", period, 200).await;
        mine += own["net_fils"].as_str().unwrap().parse::<i64>().unwrap();
        visible += shared_report["net_fils"]
            .as_str()
            .unwrap()
            .parse::<i64>()
            .unwrap();
    }
    assert_eq!((mine, visible), (1275, 850));
    call(
        &app,
        "POST",
        &monthly,
        &owner,
        "",
        json!({"year":2026,"month":13,"budget_fils":1000}),
        422,
    )
    .await;
}
