use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn basket_journey() {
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
    let (_, owner) = account(&app, &pool, "owner009def@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other009def@sample.invalid").await;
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
    let pref = format!("{ROOT}/{h}/preferred-stores");
    let url = format!("{ROOT}/{h}/basket-quotes");
    let (a,tissue,food,unit)=sqlx::query_as::<_,(String,String,String,String)>(
 "SELECT o.store_id::text,o.product_id::text,i.id::text,u.id::text FROM grocery.offers o
 CROSS JOIN food.ingredients i CROSS JOIN food.units u WHERE o.store_sku='A4' AND i.code='LENTILS_DRY' AND u.code='G'")
 .fetch_one(&pool).await.unwrap();
    call(&app, "GET", &pref, &other, "", Value::Null, 404).await;
    let (empty, headers) = call(&app, "GET", &pref, &owner, "", Value::Null, 200).await;
    assert_eq!(empty, json!({"store_ids":[]}));
    let tag = headers["etag"].to_str().unwrap();
    let selection = json!({"store_ids":[a]});
    call(&app, "PUT", &pref, &owner, "", selection.clone(), 428).await;
    let (saved, _) = call(&app, "PUT", &pref, &owner, tag, selection.clone(), 200).await;
    assert_eq!(saved, selection);
    call(&app, "PUT", &pref, &owner, tag, selection, 412).await;
    let mut req = json!({"strategy":"CHEAPEST_BASKET","budget_fils":1424,
 "lines":[{"ingredient_id":food,"quantity":"500","unit_id":unit},{"product_id":tissue,"packages":1}]});
    call(&app, "POST", &url, &other, "", req.clone(), 404).await;
    let (mixed, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(mixed["status"], "OVER_BUDGET");
    assert_eq!(mixed["shortfall_fils"], 1);
    assert_eq!(mixed["total_fils"], 1425);
    assert_eq!(mixed["stores"].as_array().unwrap().len(), 2);
    req["budget_fils"] = json!(2000);
    for strategy in ["SINGLE_STORE", "SELECTED_STORES"] {
        req["strategy"] = json!(strategy);
        let (one, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
        assert_eq!(one["total_fils"], 1525);
        assert_eq!(one["remaining_fils"], 475);
        assert_eq!(one["stores"][0]["store_id"], a);
        assert_eq!(one["stores"][0]["delivery_fils"], 0);
    }
    sqlx::query("UPDATE grocery.delivery_terms SET minimum_fils=2000")
        .execute(&pool)
        .await
        .unwrap();
    let (blocked, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(blocked["status"], "NO_FEASIBLE_BASKET");
    sqlx::query("UPDATE grocery.market_sources SET permitted=false WHERE code='TEST'")
        .execute(&pool)
        .await
        .unwrap();
    let (hidden, _) = call(&app, "POST", &url, &owner, "", req, 200).await;
    assert_eq!(hidden["status"], "UNAVAILABLE");
}
