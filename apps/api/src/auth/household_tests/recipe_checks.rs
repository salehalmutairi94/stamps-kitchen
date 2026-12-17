use super::*;
use sk_conversions::{ConversionError, recipe::base_quantity};

#[tokio::test]
#[ignore = "requires migrated disposable PostgreSQL via tests/ci_integration.sh"]
async fn recipe_foundation() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let url = std::env::var("SK_RECIPE_TEST_URL").unwrap();
    let opts: PgConnectOptions = url.parse().unwrap();
    assert!(matches!(opts.get_host(), "localhost" | "127.0.0.1" | "::1"));
    let hosted_ci = std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true");
    assert!(
        opts.get_port() == 5434 || (hosted_ci && opts.get_port() == 5433),
        "Expected disposable PostgreSQL test port"
    );
    let db = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(opts)
        .await
        .unwrap();
    let app: Router =
        crate::auth::recipe_categories::routes().with_state(AppState { db: db.clone() });
    let (meals, _) = call(&app, "GET", "/api/v1/meal-types", "", "", Value::Null, 200).await;
    assert_eq!(meals["items"].as_array().unwrap().len(), 4);
    assert!(
        meals["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["code"] == "SNACK")
    );
    let (page, _) = call(
        &app,
        "GET",
        "/api/v1/cuisines?limit=1",
        "",
        "",
        Value::Null,
        200,
    )
    .await;
    let cursor = page["next_cursor"].as_str().unwrap();
    call(
        &app,
        "GET",
        &format!("/api/v1/meal-types?cursor={cursor}"),
        "",
        "",
        Value::Null,
        400,
    )
    .await;
    let req = Request::get("/api/v1/cuisines?q=kuwaiti")
        .header("accept-language", "ar-KW")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(req).await.unwrap();
    assert_eq!(response.status(), 200);
    let result: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap();
    assert_eq!(result["items"][0]["name"], "كويتي");
    let mut tx = db.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../../../../../tests/recipe_foundation.sql"))
        .execute(&mut *tx)
        .await
        .unwrap();
    let (version,method)=sqlx::query_as::<_,(Uuid,Uuid)>("SELECT current_setting('sk_test.recipe_version')::uuid,current_setting('sk_test.recipe_method')::uuid")
 .fetch_one(&mut *tx).await.unwrap();
    let amount = base_quantity(&mut tx, version, method, 1).await.unwrap();
    assert_eq!(amount.quantity, "250");
    assert!(!amount.estimated);
    assert!(matches!(
        base_quantity(&mut tx, Uuid::new_v4(), method, 1).await,
        Err(ConversionError::ResourceNotFound)
    ));
    tx.rollback().await.unwrap();
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT FROM food.recipe_versions WHERE id=$1)",
    )
    .bind(version)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!exists);
    db.close().await;
}
