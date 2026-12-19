use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn preview_journey() {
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
    let (_, owner) = account(&app, &pool, "owner009ghi@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other009ghi@sample.invalid").await;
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
    let url = format!("{ROOT}/{h}/basket-previews");
    let (tissue,food,unit)=sqlx::query_as::<_,(String,String,String)>(
 "SELECT o.product_id::text,i.id::text,u.id::text FROM grocery.offers o
 CROSS JOIN food.ingredients i CROSS JOIN food.units u WHERE o.store_sku='A4' AND i.code='LENTILS_DRY' AND u.code='G'")
 .fetch_one(&pool).await.unwrap();
    let mut req = json!({"strategy":"CHEAPEST_BASKET","budget_fils":3000,
 "lines":[{"product_id":tissue,"packages":2},{"ingredient_id":food,"quantity":"500","unit_id":unit}],
 "optional_product_ids":[tissue]});
    call(&app, "POST", &url, &other, "", req.clone(), 404).await;
    let (full, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(full["status"], "COMPLETE");
    assert_eq!(full["full"]["total_fils"], 2125);
    assert!(full.get("alternative").is_none());
    req["budget_fils"] = json!(1425);
    let (partial, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(partial["status"], "PREVIEW_ONLY");
    assert_eq!(partial["full"]["shortfall_fils"], 700);
    let alt = &partial["alternative"];
    assert_eq!(alt["requires_acceptance"], true);
    assert_eq!(alt["quote"]["total_fils"], 1425);
    assert_eq!(
        alt["optional_reductions"],
        json!([{"line":1,"product_id":tissue,"requested_packages":2,"proposed_packages":1}])
    );
    req["budget_fils"] = json!(525);
    let (small, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(small["alternative"]["quote"]["items"][0]["line"], 2);
    assert_eq!(small["alternative"]["quote"]["total_fils"], 525);
    assert_eq!(
        small["alternative"]["optional_reductions"][0]["proposed_packages"],
        0
    );
    req["budget_fils"] = json!(524);
    let (blocked, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(blocked["status"], "NO_AFFORDABLE_ALTERNATIVE");
    req["budget_fils"] = json!(1425);
    req["optional_product_ids"] = json!([]);
    let (fixed, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(fixed["status"], "NO_AFFORDABLE_ALTERNATIVE");
    req["optional_product_ids"] = json!([food]);
    call(&app, "POST", &url, &owner, "", req.clone(), 422).await;
    req["optional_product_ids"] = json!([tissue, tissue]);
    call(&app, "POST", &url, &owner, "", req.clone(), 422).await;
    req["optional_product_ids"] = json!([tissue]);
    req["strategy"] = json!("SELECTED_STORES");
    let (empty, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(empty["status"], "ESSENTIAL_UNAVAILABLE");
    req["strategy"] = json!("SINGLE_STORE");
    req["lines"][0]["packages"] = json!(256);
    let (limit, _) = call(&app, "POST", &url, &owner, "", req, 200).await;
    assert_eq!(limit["status"], "SEARCH_LIMIT");
}
