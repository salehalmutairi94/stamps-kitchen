use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn market_journey_review() {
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
    let (_, owner) = account(&app, &pool, "owner013mno@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other013mno@sample.invalid").await;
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
    sqlx::query(include_str!("market_lifecycle.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let (src,store,product)=sqlx::query_as::<_,(Uuid,String,String)>(
 "SELECT source_id,store_id::text,product_id::text FROM grocery.market_current WHERE external_ref='initial013'")
 .fetch_one(&pool).await.unwrap();
    let root = format!("{ROOT}/{h}");
    let pref = format!("{root}/preferred-stores");
    let coverage = format!("{root}/market-coverage");
    let quotes = format!("{root}/basket-quotes");
    let reports = format!("{root}/price-reports");
    let (_, headers) = call(&app, "GET", &pref, &owner, "", Value::Null, 200).await;
    call(
        &app,
        "PUT",
        &pref,
        &owner,
        headers["etag"].to_str().unwrap(),
        json!({"store_ids":[store]}),
        200,
    )
    .await;
    let check = json!({"store_ids":[store],"product_ids":[product]});
    let request = json!({"strategy":"SELECTED_STORES","budget_fils":1000,"lines":[{"product_id":product,"packages":1}]});
    let (eligible, _) = call(&app, "POST", &coverage, &owner, "", check.clone(), 200).await;
    assert_eq!(eligible["stores"][0]["lines"][0]["status"], "COVERED");
    let (first, _) = call(&app, "POST", &quotes, &owner, "", request.clone(), 200).await;
    assert_eq!(first["total_fils"], 1020, "{first}");
    assert_eq!(first["shortfall_fils"], 20);
    let report = json!({"snapshot_id":first["items"][0]["snapshot_id"],"reported_fils":875});
    call(&app, "POST", &reports, &other, "", report.clone(), 404).await;
    let (posted, _) = call(&app, "POST", &reports, &owner, "", report.clone(), 200).await;
    let (unchanged, _) = call(&app, "POST", &quotes, &owner, "", request.clone(), 200).await;
    assert_eq!(unchanged, first);
    let ticket = Uuid::parse_str(posted["report_id"].as_str().unwrap()).unwrap();
    let status=sqlx::query_scalar::<_,String>(
 "SELECT grocery.resolve_price_report($1,true,'Synthetic confirmation',$2,clock_timestamp(),875)")
 .bind(ticket).bind(src).fetch_one(&pool).await.unwrap();
    assert_eq!(status, "APPROVED");
    let (uncertain, _) = call(&app, "POST", &coverage, &owner, "", check.clone(), 200).await;
    assert_eq!(
        uncertain["stores"][0]["lines"][0]["status"],
        "STOCK_UNKNOWN"
    );
    let (held, _) = call(&app, "POST", &quotes, &owner, "", request.clone(), 200).await;
    assert_eq!(held["status"], "UNAVAILABLE");
    sqlx::query(include_str!("market_restock.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let (confirmed, _) = call(&app, "POST", &quotes, &owner, "", request.clone(), 200).await;
    assert_eq!(confirmed["total_fils"], 975, "{confirmed}");
    assert_eq!(confirmed["remaining_fils"], 25);
    assert_ne!(
        first["items"][0]["snapshot_id"],
        confirmed["items"][0]["snapshot_id"]
    );
    sqlx::query("SELECT grocery.withdraw_feed_source($1,'End synthetic permission')")
        .bind(src)
        .execute(&pool)
        .await
        .unwrap();
    let (removed, _) = call(&app, "POST", &coverage, &owner, "", check, 200).await;
    assert_eq!(
        removed["stores"][0]["lines"][0]["status"],
        "NO_ELIGIBLE_DATA"
    );
    assert_eq!(removed["stores"][0]["has_current_terms"], false);
    let (hidden, _) = call(&app, "POST", &quotes, &owner, "", request, 200).await;
    assert_eq!(hidden["status"], "UNAVAILABLE");
    let (retry, _) = call(&app, "POST", &reports, &owner, "", report, 200).await;
    assert_eq!(retry, posted);
    let (history, _) = call(&app, "GET", &reports, &owner, "", Value::Null, 200).await;
    assert_eq!(history["items"].as_array().unwrap().len(), 1);
    assert_eq!(history["items"][0]["status"], "APPROVED");
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM grocery.price_snapshots WHERE source_id=$1",
    )
    .bind(src)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 3);
}
