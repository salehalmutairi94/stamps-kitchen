use super::*;
#[tokio::test]
#[ignore = "requires the disposable market clone"]
async fn alternative_journey() {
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
    let (_, owner) = account(&app, &pool, "owner010mno@sample.invalid").await;
    let (_, other) = account(&app, &pool, "other010mno@sample.invalid").await;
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
    let (meal, food, unit, tissue) = sqlx::query_as::<_, (String, String, String, String)>(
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
        "diner-create-010mno",
        json!({"age_group":"ADULT","portion_factor":"1"}),
        201,
    )
    .await;
    let draft = json!({"household_id":h,"title":"Test lentils","language":"en","visibility":"PRIVATE",
 "meal_type_ids":[meal],"methods":[{"name":"Fixture","base_servings":"2","required_equipment_ids":[],
 "optional_equipment_ids":[],"no_appliance_method":true,"preparation_minutes":2,"cooking_minutes":0,
 "ingredients":[{"ingredient_id":food,"quantity":"1500","unit_id":unit}],"steps":[{"order":1,"instruction":"Synthetic pricing fixture only"}]}]});
    call(
        &app,
        "POST",
        "/api/v1/recipes",
        &owner,
        "alternative-meal-001",
        draft,
        201,
    )
    .await;
    use crate::auth::diners::basket::planner::jobs::tick;
    // A single branch now offers both sizes, avoiding a second delivery fee.
    let offer = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO grocery.offers(store_id,product_id,store_sku)
 SELECT a.store_id,b.product_id,'A1000' FROM grocery.offers a CROSS JOIN grocery.offers b
 WHERE a.store_sku='A500' AND b.store_sku='B1000' RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status,stock_observed_at)
 SELECT $1,id,'A1000-first',780,statement_timestamp(),'IN_STOCK',statement_timestamp()
 FROM grocery.market_sources WHERE code='TEST'").bind(offer).execute(&pool).await.unwrap();
    let mut req = json!({"days":2,"start_date":"2027-02-01","meal_types":["DINNER"],"language":"en","diner_ids":[diner["id"]],
 "allergy_declaration":"NONE_DECLARED","budget_fils":1305,"strategy":"SINGLE_STORE"});
    let (base, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(base["basket"]["total_fils"], 1375);
    req["mix_packs"] = json!(true);
    let (mixed, _) = call(&app, "POST", &url, &owner, "", req.clone(), 200).await;
    assert_eq!(mixed["basket"]["total_fils"], 1305, "{mixed}");
    assert_eq!(mixed["basket"]["items"].as_array().unwrap().len(), 2);
    req["budget_fils"] = json!(880);
    req["reducible_meals"] = json!([2]);
    let mut essential = req.clone();
    essential["extras"] = json!([{"product_id":tissue,"packages":1}]);
    let (protected, _) = call(&app, "POST", &url, &owner, "", essential, 200).await;
    assert!(protected.get("alternative").is_none());
    let queue = format!("{ROOT}/{h}/planning-jobs");
    for round in 0..3 {
        let (job, _) = call(
            &app,
            "POST",
            &queue,
            &owner,
            &format!("submit-alternative-{round}"),
            req.clone(),
            202,
        )
        .await;
        assert!(tick(&pool).await.unwrap());
        let job_id = job["id"].as_str().unwrap();
        let path = format!("{queue}/{job_id}");
        let receipt = format!("{path}/result");
        let accept = format!("{path}/accept-alternative");
        let (doc, _) = call(&app, "GET", &receipt, &owner, "", Value::Null, 200).await;
        let alt = &doc["alternative"];
        assert_eq!(alt["kind"], "PARTIAL", "{doc}");
        assert_eq!(alt["requested_meal_count"], 2);
        assert_eq!(alt["covered_meal_count"], 1);
        assert_eq!(alt["uncovered_meal_occasions"][0]["date"], "2027-02-02");
        assert_eq!(alt["basket"]["total_fils"], 880);
        assert_eq!(alt["requirements"][0]["amount"], "750");
        let token = format!("consent-alternative-{round}");
        let mut consent = json!({"alternative_id":alt["id"],"accept_disclosed_reductions":true});
        match round {
            0 => {
                call(&app, "POST", &accept, &other, &token, consent.clone(), 404).await;
                consent["accept_disclosed_reductions"] = json!(false);
                call(&app, "POST", &accept, &owner, &token, consent.clone(), 422).await;
                consent["accept_disclosed_reductions"] = json!(true);
                for _ in 0..2 {
                    let (accepted, _) =
                        call(&app, "POST", &accept, &owner, &token, consent.clone(), 202).await;
                    assert_eq!(accepted["outcome"], "PARTIAL_ACCEPTED");
                }
                let (finalized, _) =
                    call(&app, "GET", &receipt, &owner, "", Value::Null, 200).await;
                assert_eq!(finalized["accepted_plan"]["requires_acceptance"], false);
            }
            1 => {
                sqlx::query("UPDATE household.planning_jobs SET result=jsonb_set(result,'{alternative,expires_at}',to_jsonb(now()-interval '1 minute')) WHERE id=$1")
 .bind(Uuid::parse_str(job_id).unwrap()).execute(&pool).await.unwrap();
                call(&app, "POST", &accept, &owner, &token, consent, 409).await;
            }
            _ => {
                sqlx::query("UPDATE grocery.delivery_terms SET fee_fils=101")
                    .execute(&pool)
                    .await
                    .unwrap();
                call(&app, "POST", &accept, &owner, &token, consent, 409).await;
                sqlx::query("UPDATE grocery.delivery_terms SET fee_fils=100")
                    .execute(&pool)
                    .await
                    .unwrap();
            }
        }
    }
    let accepted = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM household.accepted_alternatives WHERE household_id=$1",
    )
    .bind(Uuid::parse_str(h).unwrap())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(accepted, 1);
    sqlx::query("UPDATE grocery.offers SET active=false WHERE id=$1")
        .bind(offer)
        .execute(&pool)
        .await
        .unwrap();
}
