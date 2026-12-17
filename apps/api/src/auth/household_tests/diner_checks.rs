use super::*;

#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn diner_journey() {
    isolated(scenario).await
}

async fn scenario(pool: PgPool) {
    prepare(&pool).await;
    sqlx::raw_sql(include_str!(
        "../../../../../migrations/20261217103000_household_diners.up.sql"
    ))
    .execute(&pool)
    .await
    .unwrap();
    let app = with_delivery(&pool, Arc::new(Some(EmailKey::random().unwrap())))
        .with_state(AppState { db: pool.clone() });
    let (_, a) = account(&app, &pool, "owner005@sample.invalid").await;
    let (uid, b) = account(&app, &pool, "editor005@sample.invalid").await;
    let (home, _) = call(&app, "POST", ROOT, &a, KEY, json!({"name":"بيتنا"}), 201).await;
    let h = Uuid::parse_str(home["id"].as_str().unwrap()).unwrap();
    let base = format!("{ROOT}/{h}/diners");
    call(&app, "GET", &base, "", "", Value::Null, 401).await;
    call(&app, "GET", &base, &b, "", Value::Null, 404).await;
    call(
        &app,
        "GET",
        &format!("{base}?limit=101"),
        &a,
        "",
        Value::Null,
        400,
    )
    .await;
    let data = json!({"age_group":"CHILD","nickname":" نورة ","portion_factor":"01.250000"});
    call(&app, "POST", &base, &a, "", data.clone(), 400).await;
    call(
        &app,
        "POST",
        &base,
        &a,
        KEY,
        json!({"age_group":"BABY"}),
        422,
    )
    .await;
    let ((one, headers), (again, _)) = tokio::join!(
        call(&app, "POST", &base, &a, KEY, data.clone(), 201),
        call(&app, "POST", &base, &a, KEY, data.clone(), 201)
    );
    assert_eq!(one, again);
    assert_eq!(one["nickname"], "نورة");
    assert_eq!(one["portion_factor"], "1.25");
    let url = format!("{base}/{}", one["id"].as_str().unwrap());
    assert_eq!(headers["location"].to_str().unwrap(), url);
    let tag = one["etag"].as_str().unwrap();
    assert_eq!(headers["etag"].to_str().unwrap(), tag);
    let infant = json!({"age_group":"INFANT"});
    call(&app, "POST", &base, &a, KEY, infant.clone(), 409).await;
    let (two, _) = call(&app, "POST", &base, &a, "diner-key-00000002", infant, 201).await;
    assert!(two.get("portion_factor").is_none());
    let (page, _) = call(
        &app,
        "GET",
        &format!("{base}?limit=1"),
        &a,
        "",
        Value::Null,
        200,
    )
    .await;
    let cursor = page["next_cursor"].as_str().unwrap();
    let next = format!("{base}?limit=1&cursor={cursor}");
    let (last, _) = call(&app, "GET", &next, &a, "", Value::Null, 200).await;
    assert_ne!(page["items"][0]["id"], last["items"][0]["id"]);
    assert!(last["next_cursor"].is_null());
    let (other, _) = call(
        &app,
        "POST",
        ROOT,
        &a,
        "another-home-00001",
        json!({"name":"Other"}),
        201,
    )
    .await;
    let foreign = format!(
        "{ROOT}/{}/diners/{}",
        other["id"].as_str().unwrap(),
        one["id"].as_str().unwrap()
    );
    call(&app, "DELETE", &foreign, &a, tag, Value::Null, 404).await;
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES($1,$2,'VIEWER')",
    )
    .bind(h)
    .bind(uid)
    .execute(&pool)
    .await
    .unwrap();
    for role in ["VIEWER", "SHOPPER", "COOK", "EDITOR"] {
        sqlx::query(
            "UPDATE household.memberships SET role=$3 WHERE household_id=$1 AND user_id=$2",
        )
        .bind(h)
        .bind(uid)
        .bind(role)
        .execute(&pool)
        .await
        .unwrap();
        if role != "EDITOR" {
            call(&app, "GET", &base, &b, "", Value::Null, 403).await;
            call(&app, "DELETE", &url, &b, tag, Value::Null, 403).await;
        }
    }
    call(&app, "GET", &next, &b, "", Value::Null, 400).await;
    let edit = json!({"age_group":"ADULT","nickname":"Dana"});
    call(&app, "PUT", &url, &b, "", edit.clone(), 428).await;
    let (updated, _) = call(&app, "PUT", &url, &b, tag, edit.clone(), 200).await;
    assert!(updated.get("portion_factor").is_none());
    call(&app, "PUT", &url, &a, tag, edit, 412).await;
    call(&app, "DELETE", &url, &a, tag, Value::Null, 412).await;
    call(
        &app,
        "DELETE",
        &url,
        &a,
        updated["etag"].as_str().unwrap(),
        Value::Null,
        204,
    )
    .await;
    call(&app, "POST", &base, &a, KEY, data, 409).await;
    let (remaining, _) = call(&app, "GET", &base, &a, "", Value::Null, 200).await;
    assert_eq!(remaining["items"], json!([two]));
}
