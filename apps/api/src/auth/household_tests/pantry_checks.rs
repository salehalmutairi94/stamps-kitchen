use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn pantry_journey() {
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
    let (_, owner) = account(&app, &pool, "owner012abc@sample.invalid").await;
    let (uid, other) = account(&app, &pool, "other012abc@sample.invalid").await;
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
    let locations = format!("{base}-locations");
    let supplies = format!("{base}-supplies");
    let balances = format!("{base}-balances");
    let name = json!({"name":"  خزانة المطبخ  ","kind":"CUPBOARD"});
    let (place, _) = call(
        &app,
        "POST",
        &locations,
        &owner,
        "pantry-location-001",
        name.clone(),
        201,
    )
    .await;
    assert_eq!(place["name"], "خزانة المطبخ");
    let (again, _) = call(
        &app,
        "POST",
        &locations,
        &owner,
        "pantry-location-001",
        name.clone(),
        201,
    )
    .await;
    assert_eq!(place, again);
    call(
        &app,
        "POST",
        &locations,
        &owner,
        "pantry-location-002",
        name,
        409,
    )
    .await;
    let (cabinet, _) = call(
        &app,
        "POST",
        &locations,
        &owner,
        "pantry-supplies-001",
        json!({"name":"Supplies","kind":"SUPPLIES"}),
        201,
    )
    .await;
    let (food,kg,g,ml,ea,tissue)=sqlx::query_as::<_,(String,String,String,String,String,String)>(
 "SELECT i.id::text,k.id::text,b.id::text,m.id::text,u.id::text,t.id::text
 FROM food.ingredients i CROSS JOIN food.units k CROSS JOIN food.units b CROSS JOIN food.units m
 CROSS JOIN food.units u CROSS JOIN grocery.item_types t
 WHERE i.code='LENTILS_DRY' AND k.code='KG' AND b.code='G' AND m.code='ML' AND u.code='EA' AND t.code='TISSUES'")
 .fetch_one(&pool).await.unwrap();
    let item = json!({"ingredient_id":food,"unit_id":kg,"quantity":"1.250001","location_id":place["id"],"expires_on":"2096-02-29"});
    let key = "pantry-opening-stock-001";
    call(&app, "POST", &base, &other, key, item.clone(), 404).await;
    let (stock, headers) = call(&app, "POST", &base, &owner, key, item.clone(), 201).await;
    assert_eq!(stock["available_quantity"], "1250.001");
    assert_eq!(stock["unit_id"], g);
    assert_eq!(stock["expires_on"], "2096-02-29");
    let path = headers["location"].to_str().unwrap();
    let (read, tags) = call(&app, "GET", path, &owner, "", Value::Null, 200).await;
    assert_eq!(read, stock);
    assert_eq!(
        tags["etag"].to_str().unwrap(),
        stock["etag"].as_str().unwrap()
    );
    let (replay, _) = call(&app, "POST", &base, &owner, key, item.clone(), 201).await;
    assert_eq!(replay, stock);
    let mut prior = item.clone();
    prior["unit_id"] = json!(g);
    prior["quantity"] = json!("250");
    prior["expires_on"] = json!("2000-01-01");
    call(&app, "POST", &base, &owner, key, prior.clone(), 409).await;
    call(
        &app,
        "POST",
        &base,
        &owner,
        "pantry-opening-stock-002",
        prior,
        201,
    )
    .await;
    for (field, value) in [
        ("quantity", "0"),
        ("quantity", "-1"),
        ("quantity", "1e3"),
        ("quantity", "0.1234567"),
        ("unit_id", ml.as_str()),
        ("expires_on", "2027-02-29"),
        ("location_id", cabinet["id"].as_str().unwrap()),
    ] {
        let mut invalid = item.clone();
        invalid[field] = json!(value);
        call(
            &app,
            "POST",
            &base,
            &owner,
            "pantry-invalid-stock-001",
            invalid,
            422,
        )
        .await;
    }
    let mut nonfood =
        json!({"location_id":cabinet["id"],"item_type_id":tissue,"unit_id":ea,"quantity":"2.5"});
    call(
        &app,
        "POST",
        &supplies,
        &owner,
        "pantry-nonfood-001",
        nonfood.clone(),
        422,
    )
    .await;
    nonfood["quantity"] = json!("4");
    call(
        &app,
        "POST",
        &supplies,
        &owner,
        "pantry-nonfood-001",
        nonfood.clone(),
        201,
    )
    .await;
    call(
        &app,
        "POST",
        &base,
        &owner,
        "pantry-reject-food-001",
        nonfood,
        422,
    )
    .await;
    let (page, _) = call(
        &app,
        "GET",
        &format!("{base}?limit=1"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    let cursor = page["next_cursor"].as_str().unwrap();
    let (last, _) = call(
        &app,
        "GET",
        &format!("{base}?limit=1&cursor={cursor}"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    assert_ne!(page["items"][0]["id"], last["items"][0]["id"]);
    assert!(last["next_cursor"].is_null());
    call(
        &app,
        "GET",
        &format!("{supplies}?cursor={cursor}"),
        &owner,
        "",
        Value::Null,
        400,
    )
    .await;
    let filter = format!("{balances}?location_id={}", place["id"].as_str().unwrap());
    let (totals, _) = call(&app, "GET", &filter, &owner, "", Value::Null, 200).await;
    assert_eq!(totals["items"].as_array().unwrap().len(), 1);
    assert_eq!(totals["items"][0]["on_hand"], "1500.001");
    assert_eq!(totals["items"][0]["in_date"], "1250.001");
    let (all, _) = call(&app, "GET", &balances, &owner, "", Value::Null, 200).await;
    assert_eq!(all["items"].as_array().unwrap().len(), 2);
    let (foreign, _) = call(
        &app,
        "POST",
        ROOT,
        &other,
        "pantry-foreign-home-001",
        json!({"name":"Other home"}),
        201,
    )
    .await;
    let foreign_base = format!("{ROOT}/{}/pantry", foreign["id"].as_str().unwrap());
    call(&app, "POST", &foreign_base, &other, key, item, 422).await;
    call(
        &app,
        "GET",
        &format!("{foreign_base}/{}", stock["id"].as_str().unwrap()),
        &other,
        "",
        Value::Null,
        404,
    )
    .await;
    let household = Uuid::parse_str(h).unwrap();
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES($1,$2,'VIEWER')",
    )
    .bind(household)
    .bind(uid)
    .execute(&pool)
    .await
    .unwrap();
    call(&app, "GET", &base, &other, "", Value::Null, 403).await;
    sqlx::query(
        "UPDATE household.memberships SET role='EDITOR' WHERE household_id=$1 AND user_id=$2",
    )
    .bind(household)
    .bind(uid)
    .execute(&pool)
    .await
    .unwrap();
    call(&app, "GET", path, &other, "", Value::Null, 200).await;
    let plain = json!({"ingredient_id":food,"unit_id":g,"quantity":"10"});
    let retry_key = "pantry-concurrent-opening";
    let ((left, _), (right, _)) = tokio::join!(
        call(&app, "POST", &base, &other, retry_key, plain.clone(), 201),
        call(&app, "POST", &base, &other, retry_key, plain, 201)
    );
    assert_eq!(left, right);
    assert!(left.get("location_id").is_none());
    assert!(left.get("expires_on").is_none());
    let (entries, _) = call(&app, "GET", &base, &owner, "", Value::Null, 200).await;
    assert_eq!(entries["items"].as_array().unwrap().len(), 3);
    let n = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM household.pantry_stock
 WHERE household_id=$1 AND ingredient_id IS NOT NULL AND location_id IS NULL",
    )
    .bind(household)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(n, 1);
}
