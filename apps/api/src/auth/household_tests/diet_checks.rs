use super::*;
#[tokio::test]
#[ignore = "requires disposable PostgreSQL 18 via tests/ci_integration.sh"]
async fn diet_journey() {
    isolated(scenario).await
}

async fn policy(pool: &PgPool, h: Uuid, d: Option<Uuid>, i: Uuid) -> String {
    sqlx::query_scalar("SELECT household.ingredient_policy($1,$2,$3)")
        .bind(h)
        .bind(d)
        .bind(i)
        .fetch_one(pool)
        .await
        .unwrap()
}
fn tag(headers: &HeaderMap) -> &str {
    headers["etag"].to_str().unwrap()
}
async fn scenario(pool: PgPool) {
    prepare(&pool).await;
    for sql in [
        "CREATE SCHEMA IF NOT EXISTS food; CREATE SCHEMA IF NOT EXISTS grocery;",
        include_str!("../../../../../migrations/20261215080416_grocery_catalogue.up.sql"),
        include_str!("../../../../../migrations/20261215081258_grocery_catalogue_seed.up.sql"),
        include_str!("../../../../../migrations/20261217103000_household_diners.up.sql"),
        include_str!("../../../../../migrations/20261217120000_household_restrictions.up.sql"),
    ] {
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();
    }
    let app = with_delivery(&pool, Arc::new(Some(EmailKey::random().unwrap())))
        .merge(crate::auth::diet_lookups::routes())
        .with_state(AppState { db: pool.clone() });
    let (_, a) = account(&app, &pool, "owner006@sample.invalid").await;
    let (uid, b) = account(&app, &pool, "second006@sample.invalid").await;
    let (home, _) = call(&app, "POST", ROOT, &a, KEY, json!({"name":"بيتنا"}), 201).await;
    let h = Uuid::parse_str(home["id"].as_str().unwrap()).unwrap();
    let base = format!("{ROOT}/{h}");
    let url = format!("{base}/restrictions");
    let (kid, _) = call(
        &app,
        "POST",
        &format!("{base}/diners"),
        &a,
        KEY,
        json!({"age_group":"CHILD"}),
        201,
    )
    .await;
    let d = Uuid::parse_str(kid["id"].as_str().unwrap()).unwrap();
    let i = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM food.v_active_ingredients ORDER BY id LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let req = Request::get("/api/v1/allergens?q=milk")
        .header("accept-language", "ar-KW")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status(), 200);
    let lookup: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    let milk = &lookup["items"][0];
    assert_eq!(milk["name"], "الحليب");
    let (rules, _) = call(
        &app,
        "GET",
        "/api/v1/dietary-rules?limit=1",
        "",
        "",
        Value::Null,
        200,
    )
    .await;
    assert!(rules["next_cursor"].is_string());
    call(&app, "GET", &url, "", "", Value::Null, 401).await;
    call(&app, "GET", &url, &b, "", Value::Null, 404).await;
    let (empty, first) = call(&app, "GET", &url, &a, "", Value::Null, 200).await;
    assert_eq!(empty, json!({"preferences":[],"restrictions":[]}));
    let like = json!({"kind":"LIKE","ingredient_id":i.to_string()});
    let avoid = json!({"kind":"AVOID","ingredient_id":i.to_string(),"diner_id":d.to_string()});
    let prefs = json!({"preferences":[like,avoid],"restrictions":[]});
    call(&app, "PUT", &url, &a, "", prefs.clone(), 428).await;
    let (saved, second) = call(&app, "PUT", &url, &a, tag(&first), prefs.clone(), 200).await;
    assert_eq!(saved, prefs);
    assert_eq!(policy(&pool, h, Some(d), i).await, "AVOID");
    call(&app, "PUT", &url, &a, tag(&first), empty.clone(), 412).await;
    let protected = json!({"preferences":[like],"restrictions":[
 {"kind":"ALLERGEN","target_id":milk["id"],"diner_id":d.to_string()},
 {"kind":"INGREDIENT","target_id":i.to_string()}]});
    let (saved, third) = call(&app, "PUT", &url, &a, tag(&second), protected.clone(), 200).await;
    assert_eq!(saved, protected);
    assert_eq!(policy(&pool, h, Some(d), i).await, "EXCLUDE");
    let (other, _) = call(
        &app,
        "POST",
        ROOT,
        &b,
        "second-home-000006",
        json!({"name":"Second"}),
        201,
    )
    .await;
    let (foreign, _) = call(
        &app,
        "POST",
        &format!("{ROOT}/{}/diners", other["id"].as_str().unwrap()),
        &b,
        KEY,
        json!({"age_group":"ADULT"}),
        201,
    )
    .await;
    for input in [
        json!({"preferences":[like,like],"restrictions":[]}),
        json!({"preferences":[],"restrictions":[{"kind":"CUSTOM","custom_text":" "}]}),
        json!({"preferences":[],"restrictions":[{"kind":"DIETARY_RULE","target_id":milk["id"]}]}),
        json!({"preferences":[like],"restrictions":[{"kind":"INGREDIENT","target_id":i.to_string(),"diner_id":foreign["id"]}]}),
        json!({"preferences":[],"restrictions":[{"kind":"INGREDIENT","target_id":Uuid::new_v4().to_string()}]}),
    ] {
        call(&app, "PUT", &url, &a, tag(&third), input, 422).await;
    }
    let (unchanged, still) = call(&app, "GET", &url, &a, "", Value::Null, 200).await;
    assert_eq!(unchanged, protected);
    assert_eq!(tag(&third), tag(&still));
    let kid_url = format!("{base}/diners/{d}");
    call(
        &app,
        "DELETE",
        &kid_url,
        &a,
        kid["etag"].as_str().unwrap(),
        Value::Null,
        409,
    )
    .await;
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES($1,$2,'SHOPPER')",
    )
    .bind(h)
    .bind(uid)
    .execute(&pool)
    .await
    .unwrap();
    call(&app, "GET", &url, &b, "", Value::Null, 403).await;
    call(&app, "PUT", &url, &b, tag(&third), empty.clone(), 403).await;
    sqlx::query(
        "UPDATE household.memberships SET role='EDITOR' WHERE household_id=$1 AND user_id=$2",
    )
    .bind(h)
    .bind(uid)
    .execute(&pool)
    .await
    .unwrap();
    let allergy = json!({"preferences":[like],"restrictions":[{"kind":"ALLERGEN","target_id":milk["id"],"diner_id":d.to_string()}]});
    let (_, fourth) = call(&app, "PUT", &url, &b, tag(&third), allergy, 200).await;
    assert_eq!(policy(&pool, h, None, i).await, "UNRESOLVED");
    sqlx::query("INSERT INTO food.ingredient_rule_reviews(ingredient_id,target_id,decision,evidence) VALUES($1,$2,'EXCLUDE','synthetic disposable fixture')")
 .bind(i).bind(Uuid::parse_str(milk["id"].as_str().unwrap()).unwrap()).execute(&pool).await.unwrap();
    assert_eq!(policy(&pool, h, Some(d), i).await, "EXCLUDE");
    let custom =
        json!({"preferences":[],"restrictions":[{"kind":"CUSTOM","custom_text":"قيد عائلي"}]});
    let (_, fifth) = call(&app, "PUT", &url, &a, tag(&fourth), custom, 200).await;
    assert_eq!(policy(&pool, h, None, i).await, "UNRESOLVED");
    call(&app, "PUT", &url, &a, tag(&fifth), empty, 200).await;
    call(
        &app,
        "DELETE",
        &kid_url,
        &a,
        kid["etag"].as_str().unwrap(),
        Value::Null,
        204,
    )
    .await;
    assert_eq!(policy(&pool, h, Some(d), i).await, "UNRESOLVED");
}
