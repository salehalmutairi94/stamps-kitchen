use super::*;
#[tokio::test]
#[ignore = "requires the disposable post-pilot recipe clone"]
async fn library_journey() {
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
    let (_, owner) = account(&app, &pool, "owner008jk@sample.invalid").await;
    let (other_id, other) = account(&app, &pool, "other008jk@sample.invalid").await;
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
    let draft = json!({"household_id":h,"title":"موز مهروس","language":"ar-KW","visibility":"PRIVATE",
 "meal_type_ids":[meal],"methods":[{"name":"يدوي","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"200","unit_id":unit}],"steps":[{"order":1,"instruction":"اهرِس الموز"}]}]});
    let (original, _) = call(&app, "POST", root, &owner, "library-recipe-001", draft, 201).await;
    let r = original["id"].as_str().unwrap();
    let base = format!("{root}/{r}");
    let shares = format!("{base}/shares");
    let resolve = "/api/v1/recipe-shares/resolve";
    call(
        &app,
        "POST",
        &shares,
        &other,
        "library-other-0001",
        json!({}),
        404,
    )
    .await;
    call(
        &app,
        "POST",
        &shares,
        &owner,
        "library-expired-001",
        json!({"expires_at":"2020-01-01T00:00:00Z"}),
        422,
    )
    .await;
    let k = "library-share-0001";
    let (link, _) = call(&app, "POST", &shares, &owner, k, json!({}), 201).await;
    let (retry, _) = call(&app, "POST", &shares, &owner, k, json!({}), 201).await;
    assert!(link == retry);
    let token = link["url"].as_str().unwrap().split_once('#').unwrap().1;
    let access = json!({"token":token});
    call(&app, "POST", resolve, "", "", access.clone(), 401).await;
    let (doc, _) = call(&app, "POST", resolve, &other, "", access.clone(), 200).await;
    assert_eq!(doc["id"], original["version_id"]);
    call(&app, "GET", &base, &other, "", Value::Null, 404).await;
    let revoke = format!("{shares}/{}", link["id"].as_str().unwrap());
    call(&app, "DELETE", &revoke, &other, "", Value::Null, 404).await;
    call(&app, "DELETE", &revoke, &owner, "", Value::Null, 204).await;
    call(&app, "POST", resolve, &other, "", access, 404).await;
    call(&app, "POST", &shares, &owner, k, json!({}), 409).await;
    let adapt = format!("{base}/adaptations");
    let input =
        json!({"household_id":h,"source_version_id":original["version_id"],"title":"نسختي"});
    let copy_key = "library-copy-00001";
    let (copy, headers) = call(&app, "POST", &adapt, &owner, copy_key, input.clone(), 201).await;
    assert_ne!(copy["id"], original["id"]);
    assert_eq!(copy["visibility"], "PRIVATE");
    assert_eq!(copy["source"], "ADAPTED");
    let (replayed, _) = call(&app, "POST", &adapt, &owner, copy_key, input.clone(), 201).await;
    assert_eq!(copy, replayed);
    let mut changed = input.clone();
    changed["title"] = json!("Different");
    call(&app, "POST", &adapt, &owner, copy_key, changed, 409).await;
    let copy_url = format!("{root}/{}", copy["id"].as_str().unwrap());
    let (copied, _) = call(
        &app,
        "GET",
        &format!(
            "{copy_url}/versions/{}",
            copy["version_id"].as_str().unwrap()
        ),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    assert_ne!(copied["methods"][0]["id"], doc["methods"][0]["id"]);
    assert_eq!(
        copied["methods"][0]["ingredients"],
        doc["methods"][0]["ingredients"]
    );
    assert_eq!(copied["methods"][0]["steps"], doc["methods"][0]["steps"]);
    assert!(headers.contains_key("etag"));
    let bookmarks = "/api/v1/me/saved-recipes";
    let saved = format!("{bookmarks}/{r}");
    call(&app, "PUT", &saved, &other, "", Value::Null, 404).await;
    for _ in 0..2 {
        call(&app, "PUT", &saved, &owner, "", Value::Null, 204).await;
    }
    let (items, _) = call(&app, "GET", bookmarks, &owner, "", Value::Null, 200).await;
    assert_eq!(items["items"].as_array().unwrap().len(), 1);
    call(&app, "DELETE", &saved, &owner, "", Value::Null, 204).await;
    let collections = "/api/v1/collections";
    let private = json!({"visibility":"PRIVATE","name":"المفضلة"});
    let ck = "library-group-0001";
    let (group, tag) = call(&app, "POST", collections, &owner, ck, private.clone(), 201).await;
    let (same, _) = call(&app, "POST", collections, &owner, ck, private.clone(), 201).await;
    assert_eq!(group, same);
    let url = format!("{collections}/{}", group["id"].as_str().unwrap());
    let item = format!("{url}/recipes/{r}");
    call(&app, "GET", &url, &other, "", Value::Null, 404).await;
    call(&app, "PUT", &item, &owner, "", Value::Null, 204).await;
    call(
        &app,
        "DELETE",
        &url,
        &owner,
        tag["etag"].to_str().unwrap(),
        Value::Null,
        412,
    )
    .await;
    let (_, fresh) = call(&app, "GET", &url, &owner, "", Value::Null, 200).await;
    call(&app, "PUT", &item, &owner, "", Value::Null, 204).await;
    call(
        &app,
        "DELETE",
        &url,
        &owner,
        fresh["etag"].to_str().unwrap(),
        Value::Null,
        204,
    )
    .await;
    call(&app, "POST", collections, &owner, ck, private, 409).await;
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES($1,$2,'EDITOR')",
    )
    .bind(Uuid::parse_str(h).unwrap())
    .bind(other_id)
    .execute(&pool)
    .await
    .unwrap();
    call(&app, "POST", &adapt, &other, copy_key, input, 404).await;
    let (family, _) = call(
        &app,
        "POST",
        collections,
        &owner,
        "library-group-0002",
        json!({"name":"العائلة","visibility":"FAMILY","household_id":h}),
        201,
    )
    .await;
    let list = format!("{collections}/{}/recipes", family["id"].as_str().unwrap());
    let target = format!("{list}/{r}");
    call(&app, "PUT", &target, &owner, "", Value::Null, 404).await;
    let (pending, _) = call(
        &app,
        "POST",
        &shares,
        &owner,
        "library-share-0002",
        json!({}),
        201,
    )
    .await;
    let token = pending["url"].as_str().unwrap().split_once('#').unwrap().1;
    let (_, tag) = call(&app, "GET", &base, &owner, "", Value::Null, 200).await;
    let (_, shared) = call(
        &app,
        "PATCH",
        &format!("{base}/visibility"),
        &owner,
        tag["etag"].to_str().unwrap(),
        json!({"visibility":"FAMILY"}),
        200,
    )
    .await;
    call(
        &app,
        "POST",
        resolve,
        &other,
        "",
        json!({"token":token}),
        404,
    )
    .await;
    call(&app, "PUT", &target, &owner, "", Value::Null, 204).await;
    call(&app, "PUT", &saved, &other, "", Value::Null, 204).await;
    let (items, _) = call(&app, "GET", &list, &other, "", Value::Null, 200).await;
    assert_eq!(items["items"].as_array().unwrap().len(), 1);
    call(
        &app,
        "PATCH",
        &format!("{base}/visibility"),
        &owner,
        shared["etag"].to_str().unwrap(),
        json!({"visibility":"PRIVATE"}),
        200,
    )
    .await;
    for path in [bookmarks, list.as_str()] {
        let (items, _) = call(&app, "GET", path, &other, "", Value::Null, 200).await;
        assert_eq!(items["items"], json!([]));
    }
}
