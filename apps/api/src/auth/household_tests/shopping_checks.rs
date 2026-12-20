use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn shopping_journey() {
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
    let (_, owner) = account(&app, &pool, "owner011abc@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other011abc@sample.invalid").await;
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
        "diner-create-011abc",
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
        "shopping-create-001",
        draft,
        201,
    )
    .await;
    use crate::auth::diners::basket::planner::jobs::tick;
    let req = json!({"days":2,"start_date":"2027-02-01","meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":880,"strategy":"SINGLE_STORE","reducible_meals":[2]});
    let lists = format!("{ROOT}/{h}/shopping-lists");
    let saved = format!("{ROOT}/{h}/saved-plans");
    let mut full = req.clone();
    full["budget_fils"] = json!(3000);
    full["extras"] = json!([{"product_id":tissue,"packages":1}]);
    full["optional_product_id"] = json!(tissue);
    let (expected, _) = call(&app, "POST", &url, &owner, "", full.clone(), 200).await;
    assert_eq!(expected["status"], "WITHIN_BUDGET", "{expected}");
    let pid = Uuid::new_v4().to_string();
    for r in 1..=2 {
        call(
            &app,
            "POST",
            &saved,
            &owner,
            "",
            json!({"plan_id":pid,"revision":r,"request":full,"expected":expected}),
            200,
        )
        .await;
    }
    let source = json!({"plan_id":pid,"revision":1});
    call(&app, "POST", &lists, &other, "", source.clone(), 404).await;
    call(
        &app,
        "POST",
        &lists,
        &owner,
        "",
        json!({"plan_id":pid,"revision":1,"total_fils":1}),
        422,
    )
    .await;
    let (list, headers) = call(&app, "POST", &lists, &owner, "", source.clone(), 200).await;
    assert_eq!(list["total_fils"], 2360, "{list}");
    assert_eq!(list["remaining_fils"], 640);
    assert_eq!(list["requirements"][0]["amount"], "1500");
    assert_eq!(list["item_count"], 2);
    let branch = &list["stores"][0];
    assert_eq!(branch["delivery_fils"], 0);
    let categories = &branch["categories"];
    assert_eq!(categories[0]["items"][0]["packages"], 2);
    assert_eq!(categories[0]["items"][0]["essential"], true);
    assert_eq!(categories[1]["department"], "HOUSEHOLD");
    assert_eq!(categories[1]["items"][0]["essential"], false);
    assert_eq!(categories[1]["items"][0]["package_count"], 4);
    let path = format!("{lists}/{}", list["id"].as_str().unwrap());
    let tag = headers["etag"].to_str().unwrap();
    call(&app, "GET", &path, &other, "", Value::Null, 404).await;
    for checked in [json!([0]), json!([3]), json!([1, 1])] {
        call(
            &app,
            "PUT",
            &path,
            &owner,
            tag,
            json!({"checked":checked}),
            422,
        )
        .await;
    }
    let edit = json!({"checked":[2]});
    call(&app, "PUT", &path, &owner, "", edit.clone(), 428).await;
    let (updated, _) = call(&app, "PUT", &path, &owner, tag, edit.clone(), 200).await;
    assert_eq!(updated["checked"], json!([2]));
    call(&app, "PUT", &path, &owner, tag, edit, 412).await;
    let (again, _) = call(&app, "POST", &lists, &owner, "", source, 200).await;
    assert_eq!(again, updated);
    let queue = format!("{ROOT}/{h}/planning-jobs");
    let (job, _) = call(
        &app,
        "POST",
        &queue,
        &owner,
        "shopping-submit-001",
        req,
        202,
    )
    .await;
    assert!(tick(&pool).await.unwrap());
    let base = format!("{queue}/{}", job["id"].as_str().unwrap());
    let (doc, _) = call(
        &app,
        "GET",
        &format!("{base}/result"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    let accepted = json!({"job_id":job["id"]});
    call(&app, "POST", &lists, &owner, "", accepted.clone(), 404).await;
    call(
        &app,
        "POST",
        &format!("{base}/accept-alternative"),
        &owner,
        "shopping-accept-001",
        json!({"alternative_id":doc["alternative"]["id"],"accept_disclosed_reductions":true}),
        202,
    )
    .await;
    let (partial, _) = call(&app, "POST", &lists, &owner, "", accepted, 200).await;
    assert_eq!(partial["coverage"], "PARTIAL");
    assert_eq!(partial["uncovered_meal_occasions"][0]["date"], "2027-02-02");
    assert_eq!(partial["total_fils"], 880);
    assert_eq!(partial["stores"][0]["delivery_fils"], 100);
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
    let (page, _) = call(&app, "GET", &lists, &owner, "", Value::Null, 200).await;
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
}
