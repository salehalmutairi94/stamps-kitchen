use super::*;
async fn fetch(app: &Router, path: &str) -> Value {
    call(app, "GET", path, "", "", Value::Null, 200).await.0
}
#[tokio::test]
#[ignore = "requires disposable market clone and synthetic offers"]
async fn market_journey() {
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
    let db = PgPoolOptions::new()
        .max_connections(3)
        .connect_with(opts)
        .await
        .unwrap();
    let app: Router = crate::auth::market::routes().with_state(AppState { db: db.clone() });
    let first = fetch(&app, "/api/v1/retailers?limit=1").await;
    let cursor = first["next_cursor"].as_str().unwrap();
    let second = fetch(&app, &format!("/api/v1/retailers?cursor={cursor}")).await;
    assert_ne!(first["items"][0]["id"], second["items"][0]["id"]);
    call(
        &app,
        "GET",
        &format!("/api/v1/stores?cursor={cursor}"),
        "",
        "",
        Value::Null,
        400,
    )
    .await;
    let store = fetch(&app, "/api/v1/stores?area=Hawally").await;
    let branch = store["items"][0]["id"].as_str().unwrap();
    let retailer = store["items"][0]["retailer_id"].as_str().unwrap();
    let branches = fetch(&app, &format!("/api/v1/stores?retailer_id={retailer}")).await;
    assert_eq!(branches["items"], store["items"]);
    let req = Request::get(format!("/api/v1/stores/{branch}"))
        .header("accept-language", "ar-KW")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);
    assert!(res.headers().contains_key("etag"));
    let ar: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(ar["area"], "حولي");
    let products = fetch(&app, "/api/v1/products?q=2000000000015").await;
    let p = products["items"][0]["id"].as_str().unwrap();
    let product = fetch(&app, &format!("/api/v1/products/{p}")).await;
    assert_eq!(product["package_quantity"], "500");
    let household = fetch(&app, "/api/v1/products?q=Tissues").await;
    assert_eq!(household["items"][0]["package_quantity"], "4");
    let ingredient: String =
        sqlx::query_scalar("SELECT id::text FROM food.ingredients WHERE code='LENTILS_DRY'")
            .fetch_one(&db)
            .await
            .unwrap();
    let category: String =
        sqlx::query_scalar("SELECT id::text FROM grocery.product_categories WHERE code='FOOD'")
            .fetch_one(&db)
            .await
            .unwrap();
    let food = fetch(
        &app,
        &format!("/api/v1/products?category_id={category}&ingredient_id={ingredient}"),
    )
    .await;
    assert_eq!(food["items"].as_array().unwrap().len(), 2);
    let offers = fetch(
        &app,
        &format!("/api/v1/offers?store_id={branch}&ingredient_id={ingredient}"),
    )
    .await;
    assert_eq!(offers["items"].as_array().unwrap().len(), 1);
    let offer = offers["items"][0]["id"].as_str().unwrap();
    let url = format!("/api/v1/offers/{offer}");
    let now = fetch(&app, &url).await;
    assert_eq!(now["price_fils"], 425);
    assert_eq!(now["currency"], "KWD");
    assert_eq!(now["stock_status"], "IN_STOCK");
    assert_eq!(now["freshness"], "RECENT");
    let start = fetch(&app, &format!("{url}/history?limit=1")).await;
    let next = start["next_cursor"].as_str().unwrap();
    assert_eq!(
        start["items"][0]["price_snapshot_id"],
        now["price_snapshot_id"]
    );
    let end = fetch(&app, &format!("{url}/history?cursor={next}")).await;
    assert_eq!(end["items"][0]["price_fils"], 500);
    assert!(end["next_cursor"].is_null());
    for path in [
        "/api/v1/offers?limit=101",
        "/api/v1/products?store_id=no",
        "/api/v1/stores?limit=0",
        "/api/v1/retailers?area=test",
    ] {
        call(&app, "GET", path, "", "", Value::Null, 400).await;
    }
    call(
        &app,
        "GET",
        &format!("/api/v1/offers/{}", Uuid::new_v4()),
        "",
        "",
        Value::Null,
        404,
    )
    .await;
    db.close().await;
}
