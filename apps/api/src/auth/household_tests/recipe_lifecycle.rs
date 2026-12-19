use super::*;

async fn revise(
    app: &Router,
    url: &str,
    auth: &str,
    tag: &str,
    key: &str,
    data: &Value,
    status: u16,
) -> Value {
    let req = Request::post(url)
        .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 8091))))
        .header("content-type", "application/json")
        .header("authorization", auth)
        .header("if-match", tag)
        .header("idempotency-key", key)
        .body(Body::from(data.to_string()))
        .unwrap();
    let response = app.clone().oneshot(req).await.unwrap();
    assert_eq!(response.status().as_u16(), status);
    serde_json::from_slice(&to_bytes(response.into_body(), 16384).await.unwrap()).unwrap()
}
fn tag(h: &HeaderMap) -> &str {
    h["etag"].to_str().unwrap()
}
async fn ticket(pool: &PgPool, r: &str) -> Uuid {
    sqlx::query_scalar("SELECT review_id FROM food.recipe_cards WHERE id=$1")
        .bind(Uuid::parse_str(r).unwrap())
        .fetch_one(pool)
        .await
        .unwrap()
}
async fn decide(pool: &PgPool, t: Uuid, action: &str) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT food.review_recipe($1,$2,'Synthetic integration decision')")
        .bind(t)
        .bind(action)
        .execute(pool)
        .await?;
    Ok(())
}
#[tokio::test]
#[ignore = "requires the disposable post-pilot recipe clone"]
async fn publication() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let opts: PgConnectOptions = std::env::var("SK_RECIPE_API_URL").unwrap().parse().unwrap();
    assert_eq!(opts.get_database(), Some("stamps_kitchen_008gh"));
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
    let (_, owner) = account(&app, &pool, "owner008i@sample.invalid").await;
    let (other_id, other) = account(&app, &pool, "other008i@sample.invalid").await;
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
    let root = "/api/v1/recipes";
    let (meal, food, unit) = sqlx::query_as::<_, (String, String, String)>(
        "SELECT c.id::text,i.id::text,u.id::text
 FROM food.recipe_categories c CROSS JOIN food.ingredients i CROSS JOIN food.units u
 WHERE c.code='SNACK' AND i.code='BANANA_RAW' AND u.code='G'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut draft = json!({"household_id":h,"title":"موز مهروس","language":"ar-KW","visibility":"PRIVATE",
 "meal_type_ids":[meal],"methods":[{"name":"يدوي","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"200","unit_id":unit}],"steps":[{"order":1,"instruction":"اهرِس الموز"}]}]});
    let (_, reader) = account(&app, &pool, "reader008i@sample.invalid").await;
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES($1,$2,'EDITOR')",
    )
    .bind(Uuid::parse_str(h).unwrap())
    .bind(other_id)
    .execute(&pool)
    .await
    .unwrap();
    let (created, initial) = call(
        &app,
        "POST",
        root,
        &owner,
        "private-create-008i",
        draft.clone(),
        201,
    )
    .await;
    let r = created["id"].as_str().unwrap();
    let v1 = created["version_id"].as_str().unwrap();
    let url = format!("{root}/{r}");
    let versions = format!("{url}/versions");
    let first = format!("{versions}/{v1}");
    let change = format!("{url}/visibility");
    let publish = format!("{url}/publish");
    let family = json!({"visibility":"FAMILY"});
    let private = json!({"visibility":"PRIVATE"});
    call(&app, "GET", &url, &other, "", Value::Null, 404).await;
    call(&app, "GET", &first, &other, "", Value::Null, 404).await;
    let (first_body, _) = call(&app, "GET", &first, &owner, "", Value::Null, 200).await;
    let (diner, _) = call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/diners"),
        &owner,
        "private-diner-008i",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let eval = format!("{ROOT}/{h}/recipe-evaluations");
    let input = json!({"recipe_id":r,"version_id":v1,"method_id":first_body["methods"][0]["id"],
 "diner_ids":[diner["id"]],"allergy_declaration":"NONE_DECLARED","nutrient_codes":["ENERGY_KCAL"]});
    let (result, _) = call(&app, "POST", &eval, &owner, "", input.clone(), 200).await;
    assert_eq!(result["status"], "EVALUATED");
    call(&app, "POST", &eval, &other, "", input.clone(), 404).await;
    call(
        &app,
        "PATCH",
        &change,
        &owner,
        tag(&initial),
        json!({"visibility":"PUBLIC"}),
        422,
    )
    .await;
    draft["title"] = json!("موز مهروس للمشاركة");
    let revised = revise(
        &app,
        &versions,
        &owner,
        tag(&initial),
        "private-append-008i",
        &draft,
        201,
    )
    .await;
    let v2 = revised["id"].as_str().unwrap();
    let (summary, h2) = call(&app, "GET", &url, &owner, "", Value::Null, 200).await;
    assert_eq!(summary["version_id"], v2);
    call(
        &app,
        "PATCH",
        &change,
        &owner,
        tag(&initial),
        family.clone(),
        412,
    )
    .await;
    let (_, shared) = call(&app, "PATCH", &change, &owner, tag(&h2), family, 200).await;
    call(&app, "GET", &url, &other, "", Value::Null, 200).await;
    call(&app, "GET", &first, &other, "", Value::Null, 404).await;
    call(&app, "POST", &eval, &other, "", input, 404).await;
    call(
        &app,
        "PATCH",
        &change,
        &other,
        tag(&shared),
        private.clone(),
        404,
    )
    .await;
    let (_, hidden) = call(
        &app,
        "PATCH",
        &change,
        &owner,
        tag(&shared),
        private.clone(),
        200,
    )
    .await;
    call(&app, "GET", &url, &other, "", Value::Null, 404).await;
    let body = json!({"version_id":v2});
    let key = "publish-recipe-008i";
    call(&app, "POST", &publish, &owner, key, body.clone(), 428).await;
    let pending = revise(&app, &publish, &owner, tag(&hidden), key, &body, 200).await;
    assert_eq!(pending["lifecycle_status"], "PENDING_REVIEW");
    assert_eq!(pending["visibility"], "PRIVATE");
    assert_eq!(
        revise(&app, &publish, &owner, tag(&hidden), key, &body, 200).await,
        pending
    );
    call(&app, "GET", &url, &reader, "", Value::Null, 404).await;
    let t = ticket(&pool, r).await;
    decide(&pool, t, "REJECT").await.unwrap();
    assert!(decide(&pool, t, "APPROVE").await.is_err());
    let (rejected, retry) = call(&app, "GET", &url, &owner, "", Value::Null, 200).await;
    assert_eq!(rejected["lifecycle_status"], "REJECTED");
    revise(
        &app,
        &publish,
        &owner,
        tag(&retry),
        "publish-retry-008i",
        &body,
        200,
    )
    .await;
    let t = ticket(&pool, r).await;
    decide(&pool, t, "APPROVE").await.unwrap();
    let (public, _) = call(&app, "GET", &url, &reader, "", Value::Null, 200).await;
    assert_eq!(public["lifecycle_status"], "PUBLISHED");
    let (history, _) = call(&app, "GET", &versions, &reader, "", Value::Null, 200).await;
    assert_eq!(history["items"].as_array().unwrap().len(), 1);
    assert_eq!(history["items"][0]["id"], v2);
    call(&app, "GET", &first, &reader, "", Value::Null, 404).await;
    decide(&pool, t, "REVOKE").await.unwrap();
    call(&app, "GET", &url, &reader, "", Value::Null, 404).await;
    let (revoked, latest) = call(&app, "GET", &url, &owner, "", Value::Null, 200).await;
    assert_eq!(revoked["lifecycle_status"], "REVOKED");
    revise(
        &app,
        &publish,
        &owner,
        tag(&latest),
        "publish-cancel-008i",
        &body,
        200,
    )
    .await;
    let t = ticket(&pool, r).await;
    let (_, cancel) = call(&app, "GET", &url, &owner, "", Value::Null, 200).await;
    call(&app, "PATCH", &change, &owner, tag(&cancel), private, 200).await;
    assert!(decide(&pool, t, "APPROVE").await.is_err());
}
