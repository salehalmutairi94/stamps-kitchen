use super::*;
use sk_nutrition::Coverage;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

#[test]
fn exact_portions() {
    let d = |text: &str| text.parse::<Decimal>().unwrap();
    assert_eq!(scale(d("0.25"), d("2"), d("1.5")).unwrap(), d("0.1875"));
    assert_eq!(scale(d("10"), d("2.5"), d("0.5")).unwrap(), d("2"));
    assert!(matches!(
        scale(d("1"), d("3"), d("1")),
        Err(Error::PrecisionLoss)
    ));
    assert!(scale(d("1"), d("0"), d("1")).is_err());
    assert!(scale(d("1"), d("2"), d("0")).is_err());
    assert!(scale(d("999999999999"), d("1"), d("2")).is_err());
}

#[test]
fn distinct_diners() {
    let ids: Vec<_> = (1..=21).map(Uuid::from_u128).collect();
    assert!(party(&[]).is_err());
    assert!(party(&[ids[0], ids[0]]).is_err());
    assert!(party(&ids[..20]).is_ok());
    assert!(party(&ids).is_err());
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "requires disposable migrated CI database after pilot import"]
async fn recipe_evaluation() {
    assert_eq!(std::env::var("SK_RUN_CI_INTEGRATION").as_deref(), Ok("1"));
    let opts: PgConnectOptions = std::env::var("SK_RECIPE_TEST_URL")
        .unwrap()
        .parse()
        .unwrap();
    assert!(matches!(opts.get_host(), "127.0.0.1" | "localhost" | "::1"));
    let hosted = std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true");
    assert!(opts.get_port() == 5434 || (hosted && opts.get_port() == 5433));
    assert_eq!(opts.get_database(), Some("stamps_kitchen"));
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(opts)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("../../../../tests/recipe_foundation.sql"))
        .execute(&mut *tx)
        .await
        .unwrap();
    let (household,version,method)=sqlx::query_as::<_,(Uuid,Uuid,Uuid)>("SELECT c.household_id,v.id,current_setting('sk_test.recipe_method')::uuid
 FROM food.recipe_cards c JOIN food.recipe_versions v ON v.recipe_id=c.id WHERE v.id=current_setting('sk_test.recipe_version')::uuid").fetch_one(&mut *tx).await.unwrap();
    let adult:Uuid=sqlx::query_scalar("INSERT INTO household.diners(household_id,age_group,portion_factor) VALUES($1,'ADULT',1) RETURNING id").bind(household).fetch_one(&mut *tx).await.unwrap();
    let child: Uuid = sqlx::query_scalar(
        "INSERT INTO household.diners(household_id,age_group) VALUES($1,'CHILD') RETURNING id",
    )
    .bind(household)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let mut r = Request {
        household,
        version,
        method,
        diners: vec![adult, child],
        declaration: Declaration::NoneDeclared,
        nutrients: vec!["ENERGY_KCAL".into(), "VITAMIN_K".into()],
    };
    assert!(matches!(
        snapshot(&mut tx, &r).await,
        Err(Error::UnavailableMethod)
    ));
    sqlx::query(
        "INSERT INTO household.equipment_items SELECT $1,id FROM food.equipment WHERE code='KNIFE'",
    )
    .bind(household)
    .execute(&mut *tx)
    .await
    .unwrap();
    assert!(matches!(
        snapshot(&mut tx, &r).await,
        Err(Error::MissingFactor)
    ));
    sqlx::query("UPDATE household.diners SET portion_factor=0.5 WHERE id=$1")
        .bind(child)
        .execute(&mut *tx)
        .await
        .unwrap();
    r.declaration = Declaration::Unknown;
    assert!(matches!(
        snapshot(&mut tx, &r).await,
        Err(Error::DeclarationReview)
    ));
    r.declaration = Declaration::NoneDeclared;
    sqlx::query("INSERT INTO household.restriction_versions VALUES($1,1)")
        .bind(household)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO household.diet_entries(household_id,ordinal_no,diner_id,kind,ingredient_id)
 SELECT $1,1,$2,'AVOID',ingredient_id FROM food.recipe_inputs WHERE method_id=$3",
    )
    .bind(household)
    .bind(child)
    .bind(method)
    .execute(&mut *tx)
    .await
    .unwrap();
    let result = snapshot(&mut tx, &r).await.unwrap();
    assert_eq!(result.servings.to_string(), "1.5");
    assert_eq!(result.ingredients[0].quantity, "0.1875");
    assert_eq!(result.portions[0].ingredients[0].quantity, "0.125");
    assert_eq!(result.portions[1].ingredients[0].quantity, "0.0625");
    assert_eq!(result.findings[0].policy, Policy::Neutral);
    assert_eq!(result.findings[1].policy, Policy::Avoid);
    let kcal = &result.nutrition.nutrients[0];
    assert_eq!(kcal.total.as_deref(), Some("166.875"));
    assert_eq!(kcal.per_serving.as_deref(), Some("111.25"));
    assert_eq!(kcal.coverage, Coverage::Complete);
    assert_eq!(result.nutrition.nutrients[1].coverage, Coverage::Unknown);
    sqlx::query("INSERT INTO household.diet_entries(household_id,ordinal_no,kind,custom_text) VALUES($1,2,'CUSTOM','Review')").bind(household).execute(&mut *tx).await.unwrap();
    assert!(
        matches!(snapshot(&mut tx,&r).await,Err(Error::Blocked(f)) if f[0].policy==Policy::Unresolved)
    );
    sqlx::query("UPDATE household.diet_entries SET kind='INGREDIENT' WHERE household_id=$1 AND ordinal_no=1").bind(household).execute(&mut *tx).await.unwrap();
    assert!(
        matches!(snapshot(&mut tx,&r).await,Err(Error::Blocked(f)) if f[1].policy==Policy::Exclude)
    );
    tx.rollback().await.unwrap();
}
