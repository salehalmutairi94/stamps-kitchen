use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn movement_journey() {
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
    let (_, owner) = account(&app, &pool, "owner012ghi@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other012ghi@sample.invalid").await;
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
    let base = format!("{ROOT}/{h}/pantry");
    let supplies = format!("{base}-supplies");
    let (food,kg,g,ml,ea,tissue)=sqlx::query_as::<_,(String,String,String,String,String,String)>(
 "SELECT i.id::text,k.id::text,b.id::text,m.id::text,u.id::text,t.id::text
 FROM food.ingredients i CROSS JOIN food.units k CROSS JOIN food.units b CROSS JOIN food.units m
 CROSS JOIN food.units u CROSS JOIN grocery.item_types t
 WHERE i.code='LENTILS_DRY' AND k.code='KG' AND b.code='G' AND m.code='ML' AND u.code='EA' AND t.code='TISSUES'")
 .fetch_one(&pool).await.unwrap();
    let start = json!({"ingredient_id":food,"quantity":"1","unit_id":kg});
    let (lot, _) = call(
        &app,
        "POST",
        &base,
        &owner,
        "movement-start-food",
        start.clone(),
        201,
    )
    .await;
    let path = format!("{base}/{}/movements", lot["id"].as_str().unwrap());
    let use_food = json!({"kind":"CONSUME","quantity":"0.125001","unit_id":kg});
    let key = "movement-first-consume";
    call(&app, "GET", &path, &other, "", Value::Null, 404).await;
    call(&app, "POST", &path, &other, key, use_food.clone(), 404).await;
    let ((one, _), (retry, _)) = tokio::join!(
        call(&app, "POST", &path, &owner, key, use_food.clone(), 200),
        call(&app, "POST", &path, &owner, key, use_food.clone(), 200)
    );
    assert_eq!(one, retry);
    assert_eq!(one["available_quantity"], "874.999");
    let waste = json!({"kind":"WASTE","quantity":"24.999","unit_id":g});
    call(&app, "POST", &path, &owner, key, waste.clone(), 409).await;
    let (after, _) = call(
        &app,
        "POST",
        &path,
        &owner,
        "movement-food-waste",
        waste,
        200,
    )
    .await;
    assert_eq!(after["available_quantity"], "850");
    for (amount, unit) in [("851", &g), ("0", &g), ("0.0000001", &g), ("1", &ml)] {
        call(
            &app,
            "POST",
            &path,
            &owner,
            "movement-invalid-food",
            json!({"kind":"CONSUME","quantity":amount,"unit_id":unit}),
            422,
        )
        .await;
    }
    let mut correction = json!({"kind":"CORRECT","quantity":"800","unit_id":g});
    let fix = "movement-correct-food";
    call(&app, "POST", &path, &owner, fix, correction.clone(), 428).await;
    correction["expected_etag"] = one["etag"].clone();
    call(&app, "POST", &path, &owner, fix, correction.clone(), 412).await;
    correction["expected_etag"] = after["etag"].clone();
    let (fixed, _) = call(&app, "POST", &path, &owner, fix, correction.clone(), 200).await;
    assert_eq!(fixed["available_quantity"], "800");
    call(
        &app,
        "POST",
        &path,
        &owner,
        "movement-add-to-food",
        json!({"kind":"ADD","quantity":"200","unit_id":g}),
        200,
    )
    .await;
    let (replayed, _) = call(&app, "POST", &path, &owner, fix, correction, 200).await;
    assert_eq!(fixed, replayed);
    let (audit, _) = call(
        &app,
        "GET",
        &format!("{path}?limit=2"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    assert_eq!(audit["audit"]["balanced"], true);
    assert_eq!(audit["audit"]["ledger_quantity"], "1000");
    assert_eq!(audit["audit"]["consumed"], "125.001");
    assert_eq!(audit["audit"]["wasted"], "24.999");
    assert_eq!(audit["audit"]["correction_delta"], "-50");
    assert_eq!(audit["items"][0]["kind"], "ADD");
    let cursor = audit["next_cursor"].as_str().unwrap();
    let (older, _) = call(
        &app,
        "GET",
        &format!("{path}?cursor={cursor}"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    assert_eq!(older["items"][0]["kind"], "WASTE");
    assert_eq!(older["items"][2]["kind"], "OPENING");
    let mut past = start;
    past["expires_on"] = json!("2000-01-01");
    let (old, _) = call(
        &app,
        "POST",
        &base,
        &owner,
        "movement-old-lentils",
        past,
        201,
    )
    .await;
    let expired = format!("{base}/{}/movements", old["id"].as_str().unwrap());
    call(
        &app,
        "POST",
        &expired,
        &owner,
        "movement-expired-use",
        use_food,
        422,
    )
    .await;
    let (empty, _) = call(
        &app,
        "POST",
        &expired,
        &owner,
        "movement-spoiled-food",
        json!({"kind":"SPOILAGE","quantity":"1","unit_id":kg}),
        200,
    )
    .await;
    assert_eq!(empty["available_quantity"], "0");
    let (paper, _) = call(
        &app,
        "POST",
        &supplies,
        &owner,
        "movement-start-paper",
        json!({"item_type_id":tissue,"quantity":"4","unit_id":ea}),
        201,
    )
    .await;
    let tissues = format!("{supplies}/{}/movements", paper["id"].as_str().unwrap());
    let mut take = json!({"kind":"CONSUME","quantity":"1.5","unit_id":ea});
    call(
        &app,
        "POST",
        &tissues,
        &owner,
        "movement-paper-quantity",
        take.clone(),
        422,
    )
    .await;
    take["quantity"] = json!("1");
    let (left, _) = call(
        &app,
        "POST",
        &tissues,
        &owner,
        "movement-paper-quantity",
        take,
        200,
    )
    .await;
    assert_eq!(left["available_quantity"], "3");
    let id = Uuid::parse_str(lot["id"].as_str().unwrap()).unwrap();
    let denied =
        sqlx::query("UPDATE household.pantry_movements SET balance=balance WHERE stock_id=$1")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap_err();
    assert_eq!(
        denied.as_database_error().unwrap().code().as_deref(),
        Some("23514")
    );
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE household.pantry_stock SET quantity=1,revision=revision+1 WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .unwrap();
    let err = sqlx::query("SET CONSTRAINTS ALL IMMEDIATE")
        .execute(&mut *tx)
        .await
        .unwrap_err();
    assert_eq!(
        err.as_database_error().unwrap().code().as_deref(),
        Some("23514")
    );
    tx.rollback().await.unwrap();
    let report_path = format!("{ROOT}/{h}/monthly-food-waste");
    let periods = sqlx::query_as::<_, (i32, i32)>(
        "SELECT DISTINCT extract(year FROM local_day)::int, extract(month FROM local_day)::int
         FROM (SELECT recorded_at AT TIME ZONE 'Asia/Kuwait' AS local_day
               FROM household.pantry_movements WHERE household_id=$1) AS dates",
    )
    .bind(Uuid::parse_str(h).unwrap())
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut counts = 0_u64;
    let mut losses = Vec::new();
    for (year, month) in periods {
        let request = json!({"year":year,"month":month});
        call(&app, "POST", &report_path, &other, "", request.clone(), 404).await;
        let (report, _) = call(&app, "POST", &report_path, &owner, "", request, 200).await;
        for row in report["units"].as_array().unwrap() {
            assert_eq!(row["unit"], "G");
            counts += row["entry_count"].as_u64().unwrap();
            if row["wasted"] != "0" {
                assert_eq!(row["wasted"], "24.999");
                losses.push("waste");
            }
            if row["spoiled"] != "0" {
                assert_eq!(row["spoiled"], "1000");
                losses.push("spoilage");
            }
        }
    }
    assert_eq!(counts, 3);
    losses.sort_unstable();
    assert_eq!(losses, ["spoilage", "waste"]);
    call(
        &app,
        "POST",
        &report_path,
        &owner,
        "",
        json!({"year":2026,"month":13}),
        422,
    )
    .await;
}
