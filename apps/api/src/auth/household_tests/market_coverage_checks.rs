use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn market_coverage_journey() {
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
    let (_, owner) = account(&app, &pool, "owner013abc@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other013abc@sample.invalid").await;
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
    let url = format!("{ROOT}/{h}/market-coverage");
    let (a,b,food,small,large,tissue)=sqlx::query_as::<_,(Uuid,Uuid,Uuid,Uuid,Uuid,Uuid)>(
 "SELECT a.store_id,b.store_id,i.id,a.product_id,b.product_id,t.product_id
 FROM grocery.offers a CROSS JOIN grocery.offers b CROSS JOIN grocery.offers t CROSS JOIN food.ingredients i
 WHERE a.store_sku='A500' AND b.store_sku='B1000' AND t.store_sku='A4' AND i.code='LENTILS_DRY'")
 .fetch_one(&pool).await.unwrap();
    let req = json!({"store_ids":[b.to_string(),a.to_string()],"ingredient_ids":[food.to_string()],
 "product_ids":[small.to_string(),large.to_string(),tissue.to_string()]});
    call(&app, "POST", &url, &other, "", req.clone(), 404).await;
    let (report, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(report["quote_required"], true);
    assert_eq!(report["requested_lines"], 4);
    let first = &report["stores"][0];
    assert_eq!(first["store_id"], b.to_string());
    assert_eq!(first["covered_lines"], 3, "{report}");
    assert_eq!(first["lines"][0]["status"], "COVERED");
    assert_eq!(first["lines"][1]["status"], "OUT_OF_STOCK");
    assert_eq!(first["lines"][2]["status"], "COVERED");
    assert_eq!(first["lines"][3]["status"], "COVERED");
    let second = &report["stores"][1];
    assert_eq!(second["store_id"], a.to_string());
    assert_eq!(second["covered_lines"], 3);
    assert_eq!(second["lines"][2]["status"], "NO_ELIGIBLE_DATA");
    assert_eq!(second["lines"][0]["recent_in_stock_offers"], 1);
    let only = json!({"store_ids":[a.to_string()],"ingredient_ids":[food.to_string()]});
    let (single, _) = call(&app, "POST", &url, &owner, "", only, 200).await;
    assert_eq!(single["stores"][0]["covered_lines"], 1);
    for (field, invalid) in [
        ("store_ids", json!([])),
        ("store_ids", json!([a.to_string(), a.to_string()])),
        ("store_ids", json!([Uuid::new_v4().to_string()])),
        ("ingredient_ids", json!([Uuid::new_v4().to_string()])),
        ("product_ids", json!([small.to_string(), small.to_string()])),
        ("product_ids", json!([Uuid::nil().to_string()])),
        (
            "product_ids",
            json!(
                (0..33)
                    .map(|_| Uuid::new_v4().to_string())
                    .collect::<Vec<_>>()
            ),
        ),
    ] {
        let mut bad = req.clone();
        bad[field] = invalid;
        call(&app, "POST", &url, &owner, "", bad, 422).await;
    }
    call(
        &app,
        "POST",
        &url,
        &owner,
        "",
        json!({"store_ids":[a.to_string()]}),
        422,
    )
    .await;
    // Withdraw the synthetic source inside an uncommitted transaction.
    let mut tx = pool.begin().await.unwrap();
    let change = sqlx::query("UPDATE grocery.market_sources SET permitted=false WHERE code='TEST'")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert_eq!(change.rows_affected(), 1);
    let raw = sqlx::query_scalar::<_, String>(include_str!("../diners/basket/market_coverage.sql"))
        .bind(vec![a])
        .bind(vec![food])
        .bind(vec![small])
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let withdrawn: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(withdrawn["stores"][0]["covered_lines"], 0);
    assert_eq!(withdrawn["stores"][0]["has_current_terms"], false);
    assert_eq!(
        withdrawn["stores"][0]["lines"][1]["status"],
        "NO_ELIGIBLE_DATA"
    );
}
