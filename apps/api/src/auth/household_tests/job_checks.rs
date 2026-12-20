use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn job_journey() {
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
    let (_, owner) = account(&app, &pool, "owner010jkl@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other010jkl@sample.invalid").await;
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
    let url = format!("{ROOT}/{h}/meal-plan-previews");
    let (meal, food, unit, _) = sqlx::query_as::<_, (String, String, String, String)>(
        "SELECT c.id::text,i.id::text,u.id::text,o.product_id::text FROM food.recipe_categories c
 CROSS JOIN food.ingredients i CROSS JOIN food.units u CROSS JOIN grocery.offers o
 WHERE c.code='DINNER' AND i.code='LENTILS_DRY' AND u.code='G' AND o.store_sku='A4'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (diner, _) = call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/diners"),
        &owner,
        "diner-create-010jkl",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let mut draft = json!({"household_id":h,"title":"Test lentils","language":"en","visibility":"PRIVATE",
 "meal_type_ids":[meal],"methods":[{"name":"Fixture","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"500","unit_id":unit}],"steps":[{"order":1,"instruction":"Synthetic pricing fixture only"}]}]});
    call(
        &app,
        "POST",
        "/api/v1/recipes",
        &owner,
        "planning-job-recipe-001",
        draft.clone(),
        201,
    )
    .await;
    draft["title"] = json!("Large fixture");
    draft["methods"][0]["ingredients"][0]["quantity"] = json!("1200");
    call(
        &app,
        "POST",
        "/api/v1/recipes",
        &owner,
        "planning-job-recipe-002",
        draft,
        201,
    )
    .await;
    let mut req = json!({"days":2,"meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":525,"strategy":"CHEAPEST_BASKET"});
    use crate::auth::diners::basket::planner::jobs::tick;
    let (plan, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    let id = Uuid::new_v4().to_string();
    let save = json!({"plan_id":id,"revision":1,"request":req,"expected":plan});
    call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/saved-plans"),
        &owner,
        "",
        save,
        200,
    )
    .await;
    req["budget_fils"] = json!(900);
    req["changes"] = json!({"plan_id":id,"revision":1,"lock":[1],"replace":[2]});
    let queue = format!("{ROOT}/{h}/planning-jobs");
    let key = "planning-submit-0001";
    call(&app, "POST", &queue, &other, key, req.clone(), 404).await;
    let (job, _) = call(&app, "POST", &queue, &owner, key, req.clone(), 202).await;
    assert_eq!(job["state"], "QUEUED");
    let (same, _) = call(&app, "POST", &queue, &owner, key, req.clone(), 202).await;
    assert_eq!(same, job);
    let mut changed = req.clone();
    changed["days"] = json!(3);
    call(&app, "POST", &queue, &owner, key, changed, 409).await;
    let j = job["id"].as_str().unwrap();
    let detail = format!("{ROOT}/{h}/jobs/{j}");
    let receipt = format!("{queue}/{j}/result");
    call(&app, "GET", &receipt, &owner, "", Value::Null, 409).await;
    let (second, _) = call(
        &app,
        "POST",
        &queue,
        &owner,
        "planning-submit-0002",
        req.clone(),
        202,
    )
    .await;
    call(
        &app,
        "POST",
        &queue,
        &owner,
        "planning-submit-0003",
        req.clone(),
        429,
    )
    .await;
    let stop = format!("{ROOT}/{h}/jobs/{}/cancel", second["id"].as_str().unwrap());
    let second_id = Uuid::parse_str(second["id"].as_str().unwrap()).unwrap();
    let old_lease=sqlx::query_scalar::<_,Uuid>("UPDATE household.planning_jobs SET state='RUNNING',attempts=1,
 lease_id=uuidv7(),lease_until=clock_timestamp()+interval '90 seconds' WHERE id=$1 RETURNING lease_id")
 .bind(second_id).fetch_one(&pool).await.unwrap();
    for _ in 0..2 {
        let (canceled, _) = call(
            &app,
            "POST",
            &stop,
            &owner,
            "planning-cancel-0002",
            Value::Null,
            202,
        )
        .await;
        assert_eq!(canceled["state"], "CANCELED");
    }
    let late =
        sqlx::query("UPDATE household.planning_jobs SET stage='LATE' WHERE id=$1 AND lease_id=$2")
            .bind(second_id)
            .bind(old_lease)
            .execute(&pool)
            .await
            .unwrap();
    assert_eq!(late.rows_affected(), 0);
    sqlx::query(
        "UPDATE household.planning_jobs SET state='RUNNING',attempts=1,lease_id=uuidv7(),
 lease_until=clock_timestamp()-interval '1 second' WHERE id=$1",
    )
    .bind(Uuid::parse_str(j).unwrap())
    .execute(&pool)
    .await
    .unwrap();
    let (left, right) = tokio::join!(tick(&pool), tick(&pool));
    assert_ne!(left.unwrap(), right.unwrap());
    let (done, _) = call(&app, "GET", &detail, &owner, "", Value::Null, 200).await;
    assert_eq!(done["state"], "SUCCEEDED", "{done}");
    assert_eq!(done["outcome"], "FEASIBLE");
    call(&app, "GET", &receipt, &other, "", Value::Null, 404).await;
    let (updated, _) = call(&app, "GET", &receipt, &owner, "", Value::Null, 200).await;
    assert_eq!(
        updated["meals"][0]["method_id"],
        plan["meals"][0]["method_id"]
    );
    assert_ne!(
        updated["meals"][1]["recipe_id"],
        plan["meals"][1]["recipe_id"]
    );
    assert_eq!(updated["basket"]["total_fils"], 880);
    let revised = json!({"plan_id":id,"revision":2,"request":req,"expected":updated});
    call(
        &app,
        "POST",
        &format!("{ROOT}/{h}/saved-plans"),
        &owner,
        "",
        revised,
        200,
    )
    .await;
    let (third, _) = call(
        &app,
        "POST",
        &queue,
        &owner,
        "planning-submit-0003",
        req.clone(),
        202,
    )
    .await;
    call(
        &app,
        "POST",
        &queue,
        &owner,
        "planning-submit-0004",
        req,
        429,
    )
    .await;
    let last = third["id"].as_str().unwrap();
    sqlx::query(
        "UPDATE household.planning_jobs SET state='RUNNING',attempts=3,lease_id=uuidv7(),
 lease_until=clock_timestamp()-interval '1 second' WHERE id=$1",
    )
    .bind(Uuid::parse_str(last).unwrap())
    .execute(&pool)
    .await
    .unwrap();
    assert!(!tick(&pool).await.unwrap());
    let (failed, _) = call(
        &app,
        "GET",
        &format!("{ROOT}/{h}/jobs/{last}"),
        &owner,
        "",
        Value::Null,
        200,
    )
    .await;
    assert_eq!(failed["error_code"], "LEASE_EXPIRED");
}
