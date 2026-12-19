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
#[tokio::test]
#[ignore = "requires the disposable post-pilot recipe clone"]
async fn recipe_journey() {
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
    let (_, owner) = account(&app, &pool, "owner008gh@sample.invalid").await;
    let (other_id, other) = account(&app, &pool, "other008gh@sample.invalid").await;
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
    call(&app, "GET", root, "", "", Value::Null, 401).await;
    let (page, _) = call(&app, "GET", root, &owner, "", Value::Null, 200).await;
    assert_eq!(page["items"].as_array().unwrap().len(), 6);
    let (first, _) = call(
        &app,
        "GET",
        &format!("{root}?limit=1"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    let cursor = first["next_cursor"].as_str().unwrap();
    let (next, _) = call(
        &app,
        "GET",
        &format!("{root}?cursor={cursor}"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    assert_eq!(next["items"].as_array().unwrap().len(), 5);
    let (meal, food, unit) = sqlx::query_as::<_, (String, String, String)>(
        "SELECT c.id::text,i.id::text,u.id::text
 FROM food.recipe_categories c CROSS JOIN food.ingredients i CROSS JOIN food.units u
 WHERE c.code='SNACK' AND i.code='BANANA_RAW' AND u.code='G'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut draft = json!({"household_id":h,"title":"موز مهروس","language":"ar-KW","visibility":"FAMILY",
 "meal_type_ids":[meal],"methods":[{"name":"يدوي","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"200","unit_id":unit}],"steps":[{"order":1,"instruction":"اهرِس الموز"}]}]});
    let key = "recipe-create-008gh";
    call(&app, "POST", root, &other, key, draft.clone(), 404).await;
    let mut broken = draft.clone();
    broken["methods"][0]["steps"][0]["order"] = json!(2);
    call(&app, "POST", root, &owner, key, broken, 422).await;
    let (created, headers) = call(&app, "POST", root, &owner, key, draft.clone(), 201).await;
    let tag = headers["etag"].to_str().unwrap();
    let (again, _) = call(&app, "POST", root, &owner, key, draft.clone(), 201).await;
    assert_eq!(created, again);
    let r = created["id"].as_str().unwrap();
    let v = created["version_id"].as_str().unwrap();
    let url = format!("{root}/{r}");
    call(&app, "GET", &url, &other, "", Value::Null, 404).await;
    let versions = format!("{url}/versions");
    draft["title"] = json!("موز مهروس جديد");
    call(&app, "POST", root, &owner, key, draft.clone(), 409).await;
    call(
        &app,
        "POST",
        &versions,
        &owner,
        "recipe-append-008gh",
        draft.clone(),
        428,
    )
    .await;
    let updated = revise(
        &app,
        &versions,
        &owner,
        tag,
        "recipe-append-008gh",
        &draft,
        201,
    )
    .await;
    assert_eq!(updated["version_number"], 2);
    let replay = revise(
        &app,
        &versions,
        &owner,
        tag,
        "recipe-append-008gh",
        &draft,
        201,
    )
    .await;
    assert_eq!(updated, replay);
    revise(
        &app,
        &versions,
        &owner,
        tag,
        "recipe-stale-008gh",
        &draft,
        412,
    )
    .await;
    let (history, _) = call(&app, "GET", &versions, &owner, "", Value::Null, 200).await;
    assert_eq!(history["items"].as_array().unwrap().len(), 2);
    let (old, _) = call(
        &app,
        "GET",
        &format!("{versions}/{v}"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    assert_eq!(old["title"], "موز مهروس");
    let m = old["methods"][0]["id"].as_str().unwrap();
    call(
        &app,
        "GET",
        &format!("{versions}/{v}/methods/{m}"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    let (diner, _) = call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/diners"),
        &owner,
        "diner-create-008gh",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let eval = format!("{ROOT}/{h}/recipe-evaluations");
    let input = json!({"recipe_id":r,"version_id":v,"method_id":m,"diner_ids":[diner["id"]],"allergy_declaration":"NONE_DECLARED","nutrient_codes":["ENERGY_KCAL"]});
    let (value, _) = call(&app, "POST", &eval, &owner, "", input.clone(), 200).await;
    assert_eq!(value["status"], "EVALUATED");
    assert_eq!(value["nutrition"]["nutrients"][0]["total"], "89");
    // An appliance-only method must stop before nutritional calculation.
    let powered = "00800000-0000-4000-8000-000000000005";
    let (card, _) = call(
        &app,
        "GET",
        &format!("{root}/{powered}"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    let vid = card["version_id"].as_str().unwrap();
    let (detail, _) = call(
        &app,
        "GET",
        &format!("{root}/{powered}/versions/{vid}"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    let mut powered_input = input.clone();
    powered_input["recipe_id"] = json!(powered);
    powered_input["version_id"] = json!(vid);
    powered_input["method_id"] = detail["methods"][0]["id"].clone();
    sqlx::query("INSERT INTO household.equipment_settings(household_id,mode,revision) VALUES($1,'NO_APPLIANCES',1)")
 .bind(Uuid::parse_str(h).unwrap()).execute(&pool).await.unwrap();
    let (unavailable, _) = call(&app, "POST", &eval, &owner, "", powered_input, 200).await;
    assert_eq!(unavailable["status"], "METHOD_UNAVAILABLE");
    assert!(unavailable.get("nutrition").is_none());
    sqlx::query(
        "INSERT INTO household.memberships(household_id,user_id,role) VALUES($1,$2,'COOK')",
    )
    .bind(Uuid::parse_str(h).unwrap())
    .bind(other_id)
    .execute(&pool)
    .await
    .unwrap();
    call(&app, "POST", &eval, &other, "", input.clone(), 403).await;
    sqlx::query("INSERT INTO household.restriction_versions VALUES($1,1)")
        .bind(Uuid::parse_str(h).unwrap())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO household.diet_entries(household_id,ordinal_no,kind,ingredient_id) VALUES($1,1,'INGREDIENT',$2)")
 .bind(Uuid::parse_str(h).unwrap()).bind(Uuid::parse_str(&food).unwrap()).execute(&pool).await.unwrap();
    let (blocked, _) = call(&app, "POST", &eval, &owner, "", input, 200).await;
    assert_eq!(blocked["status"], "BLOCKED");
    assert!(blocked.get("nutrition").is_none());
}
