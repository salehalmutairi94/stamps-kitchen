use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn planning_review_journey() {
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
    let (_, owner) = account(&app, &pool, "owner010pqr@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other010pqr@sample.invalid").await;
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
        "diner-create-010pqr",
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
        "planning-review-001",
        draft,
        201,
    )
    .await;
    use crate::auth::diners::basket::planner::jobs::tick;
    let req = json!({"days":2,"start_date":"2027-02-01","meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":880,"strategy":"SINGLE_STORE","reducible_meals":[2]});
    let mut unknown = req.clone();
    unknown["allergy_declaration"] = json!("UNKNOWN");
    let (review, _) = call(&app, "POST", &url, &owner, "", unknown, 200).await;
    assert_eq!(review["status"], "DECLARATION_REVIEW");
    assert!(review.get("alternative").is_none());
    let (preview, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(preview["basket"]["total_fils"], 1375, "{preview}");
    assert_eq!(preview["alternative"]["basket"]["total_fils"], 880);
    let queue = format!("{ROOT}/{h}/planning-jobs");
    let (job, _) = call(
        &app,
        "POST",
        &queue,
        &owner,
        "planning-review-submit-001",
        req.clone(),
        202,
    )
    .await;
    assert!(tick(&pool).await.unwrap());
    let path = format!("{queue}/{}", job["id"].as_str().unwrap());
    let result = format!("{path}/result");
    call(&app, "GET", &result, &other, "", Value::Null, 404).await;
    let (doc, _) = call(&app, "GET", &result, &owner, "", Value::Null, 200).await;
    let alt = &doc["alternative"];
    assert_eq!(alt["kind"], "PARTIAL", "{doc}");
    assert_eq!(alt["requirements"][0]["amount"], "750");
    assert_eq!(alt["basket"]["total_fils"], 880);
    assert_eq!(alt["uncovered_meal_occasions"][0]["date"], "2027-02-02");
    // A household restriction changes after the worker publishes its proposal.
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
    let consent = json!({"alternative_id":alt["id"],"accept_disclosed_reductions":true});
    call(
        &app,
        "POST",
        &format!("{path}/accept-alternative"),
        &owner,
        "planning-review-accept-001",
        consent,
        409,
    )
    .await;
    let accepted = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM household.accepted_alternatives WHERE household_id=$1",
    )
    .bind(Uuid::parse_str(h).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(accepted, 0);
    let (after, _) = call(&app, "GET", &result, &owner, "", Value::Null, 200).await;
    assert_eq!(after, doc);
    let (blocked, _) = call(&app, "POST", &url, &owner, "", req, 200).await;
    assert_eq!(blocked["status"], "NO_ELIGIBLE_METHOD");
    assert!(blocked.get("alternative").is_none());
}
