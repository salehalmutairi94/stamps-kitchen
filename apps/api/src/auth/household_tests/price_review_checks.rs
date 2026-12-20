use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn price_review_journey() {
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
    let (_, owner) = account(&app, &pool, "owner013jkl@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other013jkl@sample.invalid").await;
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
    let path = format!("{ROOT}/{h}/price-reports");
    let snap = sqlx::query_scalar::<_, String>(
        "SELECT c.id::text FROM grocery.market_current c
 JOIN grocery.offers o ON c.offer_id=o.id WHERE o.store_sku='A4'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let request = json!({"snapshot_id":snap,"reported_fils":975});
    call(&app, "POST", &path, &other, "", request.clone(), 404).await;
    call(&app, "GET", &path, &other, "", Value::Null, 404).await;
    for amount in [-1, 1100] {
        call(
            &app,
            "POST",
            &path,
            &owner,
            "",
            json!({"snapshot_id":snap,"reported_fils":amount}),
            422,
        )
        .await;
    }
    let ((posted, _), (retry, _)) = tokio::join!(
        call(&app, "POST", &path, &owner, "", request.clone(), 200),
        call(&app, "POST", &path, &owner, "", request, 200)
    );
    assert_eq!(posted, retry);
    call(
        &app,
        "POST",
        &path,
        &owner,
        "",
        json!({"snapshot_id":snap,"reported_fils":999}),
        409,
    )
    .await;
    let (history, _) = call(&app, "GET", &path, &owner, "", Value::Null, 200).await;
    assert_eq!(history["items"].as_array().unwrap().len(), 1);
    assert_eq!(history["items"][0]["report_id"], posted["report_id"]);
    assert_eq!(history["items"][0]["status"], "PENDING");
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('sk.test_report',$1,true)")
        .bind(posted["report_id"].as_str().unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(include_str!("price_review_checks.sql"))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    let ticket = Uuid::parse_str(posted["report_id"].as_str().unwrap()).unwrap();
    let outcome = sqlx::query_scalar::<_, String>(
        "SELECT grocery.resolve_price_report($1,false,'Synthetic rejection')",
    )
    .bind(ticket)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(outcome, "REJECTED");
    let (closed, _) = call(&app, "GET", &path, &owner, "", Value::Null, 200).await;
    assert_eq!(closed["items"][0]["status"], "REJECTED");
    assert!(!closed.to_string().contains("Synthetic rejection"));
}
