//! Read-only integration tests against the five committed USDA pilot profiles.
use sk_conversions::ConversionError;
use sk_nutrition::Coverage;
use sk_nutrition_service::{
    IngredientLine, NutritionRequest, NutritionResponse, ServiceError, calculate,
};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

async fn ingredient(pool: &PgPool, code: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM food.ingredients WHERE code=$1")
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}
async fn unit(pool: &PgPool, code: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM food.units WHERE code=$1")
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
}
fn line(id: Uuid, quantity: &str, unit_id: Uuid) -> IngredientLine {
    IngredientLine {
        ingredient_id: id,
        quantity: quantity.into(),
        unit_id,
    }
}
fn expect(
    response: &NutritionResponse,
    code: &str,
    total: Option<&str>,
    per: Option<&str>,
    coverage: Coverage,
) {
    let item = response
        .nutrients
        .iter()
        .find(|item| item.code == code)
        .unwrap();
    assert_eq!(item.total.as_deref(), total, "{code}");
    assert_eq!(item.per_serving.as_deref(), per, "{code}");
    assert_eq!(item.coverage, coverage, "{code}");
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires the local development database with the exact USDA pilot imported"]
async fn pilot_calculation_and_missing_data() {
    assert_eq!(std::env::var("SK_RUN_LOCAL_DB_TESTS").as_deref(), Ok("1"));
    let url = std::env::var("DATABASE_URL")
        .expect("export the existing local development DATABASE_URL first");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();
    let identity: (String, String) =
        sqlx::query_as("SELECT current_database()::text, current_user::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(identity, ("stamps_kitchen".into(), "sk_dev".into()));
    let g = unit(&pool, "G").await;
    let kg = unit(&pool, "KG").await;
    let ml = unit(&pool, "ML").await;
    let kcal = unit(&pool, "KCAL").await;
    let banana = ingredient(&pool, "BANANA_RAW").await;
    let carrot = ingredient(&pool, "CARROT_RAW").await;
    let apple = ingredient(&pool, "APPLE_RAW").await;
    let water = ingredient(&pool, "WATER").await;
    let mut request = NutritionRequest {
        ingredients: vec![line(banana, "0.1", kg), line(carrot, "200", g)],
        servings: "2".into(),
        nutrient_codes: [
            "ENERGY_KCAL",
            "PROTEIN",
            "CARBOHYDRATE",
            "FAT",
            "VITAMIN_K",
            "VITAMIN_B7",
            "TRANS_FAT",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect(),
    };
    let response = calculate(&pool, &request).await.unwrap();
    expect(
        &response,
        "ENERGY_KCAL",
        Some("171"),
        Some("85.5"),
        Coverage::Complete,
    );
    expect(
        &response,
        "PROTEIN",
        Some("2.95"),
        Some("1.475"),
        Coverage::Complete,
    );
    expect(
        &response,
        "CARBOHYDRATE",
        Some("42"),
        Some("21"),
        Coverage::Complete,
    );
    expect(
        &response,
        "FAT",
        Some("0.81"),
        Some("0.405"),
        Coverage::Complete,
    );
    expect(&response, "VITAMIN_K", None, None, Coverage::Unknown);
    expect(&response, "VITAMIN_B7", None, None, Coverage::Unknown);
    expect(
        &response,
        "TRANS_FAT",
        Some("0"),
        Some("0"),
        Coverage::Complete,
    );
    assert_eq!(response.ingredients[0].edible_grams, "100");
    assert!(!response.ingredients[0].conversion_estimated);
    let source = response.ingredients[0].profile.as_ref().unwrap();
    assert_eq!(source.source_code, "USDA_FDC_SR_LEGACY");
    assert_eq!(source.source_version, "2018-04");
    assert_eq!(source.source_record_reference, "FDC:173944");
    assert_eq!(source.revision, 1);
    // An unmapped ingredient remains in the calculation; known amounts are subtotals.
    request.ingredients.push(line(apple, "100", g));
    let partial = calculate(&pool, &request).await.unwrap();
    expect(
        &partial,
        "PROTEIN",
        Some("2.95"),
        Some("1.475"),
        Coverage::Partial,
    );
    assert!(partial.ingredients[2].profile.is_none());
    request.ingredients = vec![line(apple, "100", g)];
    let unknown = calculate(&pool, &request).await.unwrap();
    expect(&unknown, "PROTEIN", None, None, Coverage::Unknown);
    // No implicit volume-to-mass conversion, including for water.
    request.ingredients = vec![line(water, "100", ml)];
    assert!(matches!(
        calculate(&pool, &request).await,
        Err(ServiceError::Conversion(ConversionError::RuleUnavailable))
    ));
    request.ingredients = vec![line(banana, "100", kcal)];
    assert!(matches!(
        calculate(&pool, &request).await,
        Err(ServiceError::Conversion(ConversionError::IncompatibleUnit))
    ));
    request.ingredients = vec![line(banana, "100", g)];
    request.nutrient_codes = vec!["NOT_A_NUTRIENT".into()];
    assert!(matches!(
        calculate(&pool, &request).await,
        Err(ServiceError::UnknownNutrient(_))
    ));
    pool.close().await;
}
