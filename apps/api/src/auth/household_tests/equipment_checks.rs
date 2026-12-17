use super::*;
#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn equipment_journey() {
    isolated(scenario).await
}
fn tag(headers: &HeaderMap) -> &str {
    headers["etag"].to_str().unwrap()
}
async fn fits(pool: &PgPool, h: Uuid, ids: &[Uuid]) -> bool {
    sqlx::query_scalar("SELECT household.equipment_compatible($1,$2::uuid[])")
        .bind(h)
        .bind(ids)
        .fetch_one(pool)
        .await
        .unwrap()
}
async fn device(pool: &PgPool, code: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM food.equipment WHERE code=$1")
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}
async fn scenario(pool: PgPool) {
    prepare(&pool).await;
    for sql in [
        "CREATE SCHEMA IF NOT EXISTS food; CREATE SCHEMA IF NOT EXISTS grocery;",
        include_str!("../../../../../migrations/20261215080416_grocery_catalogue.up.sql"),
        include_str!("../../../../../migrations/20261217143000_household_equipment.up.sql"),
    ] {
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();
    }
    let app = with_delivery(&pool, Arc::new(Some(EmailKey::random().unwrap())))
        .merge(crate::auth::equipment_catalogue::routes())
        .with_state(AppState { db: pool.clone() });
    let oven = device(&pool, "OVEN").await;
    let pan = device(&pool, "PAN").await;
    let knife = device(&pool, "KNIFE").await;
    let unknown = Uuid::new_v4();
    let public = "/api/v1/equipment";
    let (page, _) = call(
        &app,
        "GET",
        &format!("{public}?limit=1"),
        "",
        "",
        Value::Null,
        200,
    )
    .await;
    let cursor = page["next_cursor"].as_str().unwrap();
    let (next, _) = call(
        &app,
        "GET",
        &format!("{public}?cursor={cursor}&limit=100"),
        "",
        "",
        Value::Null,
        200,
    )
    .await;
    assert_eq!(next["items"].as_array().unwrap().len(), 27);
    call(
        &app,
        "GET",
        &format!("{public}?limit=101"),
        "",
        "",
        Value::Null,
        400,
    )
    .await;
    let (hit, _) = call(
        &app,
        "GET",
        &format!("{public}?q=oven"),
        "",
        "",
        Value::Null,
        200,
    )
    .await;
    assert_eq!(hit["items"][0]["code"], "OVEN");
    let req = Request::get(format!("{public}/{oven}"))
        .header("accept-language", "ar-KW")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);
    let etag = tag(res.headers()).to_owned();
    let item: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(item["name"], "فرن");
    assert_eq!(item["etag"], etag);
    assert_ne!(item["etag"], hit["items"][0]["etag"]);
    let (_, owner) = account(&app, &pool, "a007@sample.invalid").await;
    let (uid, other) = account(&app, &pool, "b007@sample.invalid").await;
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
    let h = Uuid::parse_str(home["id"].as_str().unwrap()).unwrap();
    let url = format!("{ROOT}/{h}/equipment");
    let auto = json!({"mode":"AUTOMATIC","equipment_ids":[]});
    let none = json!({"mode":"NO_APPLIANCES","equipment_ids":[]});
    let selected =
        json!({"mode":"SELECTED_ONLY","equipment_ids":[oven.to_string(),knife.to_string()]});
    call(&app, "GET", &url, "", "", Value::Null, 401).await;
    call(&app, "GET", &url, &other, "", Value::Null, 404).await;
    let (initial, v0) = call(&app, "GET", &url, &owner, "", Value::Null, 200).await;
    assert_eq!(initial, auto);
    assert!(fits(&pool, h, &[oven, pan]).await);
    assert!(!fits(&pool, h, &[unknown]).await);
    assert!(!fits(&pool, unknown, &[]).await);
    call(&app, "PUT", &url, &owner, "", selected.clone(), 428).await;
    for invalid in [
        json!({"mode":"SELECTED_ONLY","equipment_ids":[]}),
        json!({"mode":"AUTOMATIC","equipment_ids":[knife.to_string()]}),
        json!({"mode":"NO_APPLIANCES","equipment_ids":[oven.to_string()]}),
        json!({"mode":"SELECTED_ONLY","equipment_ids":[oven.to_string(),oven.to_string()]}),
        json!({"mode":"SELECTED_ONLY","equipment_ids":[unknown.to_string()]}),
    ] {
        call(&app, "PUT", &url, &owner, tag(&v0), invalid, 422).await;
    }
    let (saved, v1) = call(&app, "PUT", &url, &owner, tag(&v0), selected.clone(), 200).await;
    assert_eq!(saved["equipment_ids"].as_array().unwrap().len(), 2);
    assert!(fits(&pool, h, &[oven, knife]).await);
    assert!(!fits(&pool, h, &[oven, pan]).await);
    assert!(fits(&pool, h, &[]).await);
    call(&app, "PUT", &url, &owner, tag(&v0), auto.clone(), 412).await;
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES($1,$2,'COOK')",
    )
    .bind(h)
    .bind(uid)
    .execute(&pool)
    .await
    .unwrap();
    call(&app, "GET", &url, &other, "", Value::Null, 403).await;
    call(&app, "PUT", &url, &other, tag(&v1), none.clone(), 403).await;
    sqlx::query(
        "UPDATE household.memberships SET role='EDITOR' WHERE household_id=$1 AND user_id=$2",
    )
    .bind(h)
    .bind(uid)
    .execute(&pool)
    .await
    .unwrap();
    let (manual, v2) = call(&app, "PUT", &url, &other, tag(&v1), none.clone(), 200).await;
    assert_eq!(manual, none);
    assert!(fits(&pool, h, &[knife, pan]).await);
    assert!(!fits(&pool, h, &[knife, oven]).await);
    let (reset, v3) = call(&app, "PUT", &url, &owner, tag(&v2), auto.clone(), 200).await;
    assert_eq!(reset, auto);
    assert!(fits(&pool, h, &[oven]).await);
    sqlx::query("UPDATE food.equipment SET active=false WHERE id=$1")
        .bind(oven)
        .execute(&pool)
        .await
        .unwrap();
    assert!(!fits(&pool, h, &[oven]).await);
    call(
        &app,
        "GET",
        &format!("{public}/{oven}"),
        "",
        "",
        Value::Null,
        404,
    )
    .await;
    call(&app, "PUT", &url, &owner, tag(&v3), selected, 422).await;
    let (unchanged, last) = call(&app, "GET", &url, &owner, "", Value::Null, 200).await;
    assert_eq!(unchanged, auto);
    assert_eq!(tag(&last), tag(&v3));
}
