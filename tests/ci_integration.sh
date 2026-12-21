#!/usr/bin/env bash
set -euo pipefail

# Run only on a disposable, script-owned PostgreSQL container.
[[ "${SK_RUN_CI_INTEGRATION:-}" == 1 ]] || { echo 'Explicit SK_RUN_CI_INTEGRATION=1 required'; exit 1; }
cd "$(dirname "$0")/.."
port="${SK_CI_DB_PORT:-5434}"
case "$port" in
  5434) ;;
  5433) [[ "${GITHUB_ACTIONS:-}" == true ]] || { echo 'Port 5433 reserved for hosted CI'; exit 1; } ;;
  *) echo 'Unsupported test port'; exit 1 ;;
esac
name=sk-postgres-003g-ci
image="${SK_CI_IMAGE:-postgres:18}"
if docker container inspect "$name" >/dev/null 2>&1; then
    echo 'CI container already exists; refusing to reuse it'
    exit 1
fi
# Do not accidentally exercise an old API or a database on an occupied port.
python3 - "$port" <<'PY'
import socket
import sys
for port in (int(sys.argv[1]), 8080):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', port))
print('Local test ports available')
PY
command -v sqlx >/dev/null
sqlx --version
# Verify committed source bytes before applying any database changes.
(
    cd data/nutrition/usda-sr-legacy-2018-04/pilot
    if command -v sha256sum >/dev/null; then
        sha256sum -c SHA256.txt
    else
        shasum -a 256 -c SHA256.txt
    fi
)
# Build before starting the API and use the committed lockfile throughout.
cargo build -p sk-api --locked
password="$(python3 -c 'import secrets; print(secrets.token_hex(24))')"
export DATABASE_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen?sslmode=disable"
export APP_HOST=127.0.0.1 APP_PORT=8080
export SK_LOCAL_DB_TEST_PORT="$port"
container_id=''
api_pid=''
log_file="$(mktemp)"
cleanup() {
    status=$?
    trap - EXIT
    if [[ -n "$api_pid" ]]; then
        kill "$api_pid" 2>/dev/null || true
        wait "$api_pid" 2>/dev/null || true
    fi
    if [[ "$status" != 0 ]]; then
        echo 'Integration failed; API log follows (if started)'
        cat "$log_file"
    fi
    rm -f "$log_file"
    # Stop only the container created by this invocation; --rm removes it.
    if [[ -n "$container_id" ]]; then
        docker stop "$container_id" >/dev/null || true
    fi
    exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
container_id="$(POSTGRES_PASSWORD="$password" docker run --rm -d --name "$name" \
    --publish "127.0.0.1:${port}:5432" \
    --env POSTGRES_USER=sk_dev --env POSTGRES_DB=stamps_kitchen --env POSTGRES_PASSWORD \
    "$image")"
# TCP readiness avoids the temporary initialization-only socket server.
for ((attempt=0; attempt<60; attempt++)); do
    if docker exec "$container_id" pg_isready -h 127.0.0.1 -U sk_dev -d stamps_kitchen >/dev/null 2>&1; then
        break
    fi
    sleep 2
done
docker exec "$container_id" pg_isready -h 127.0.0.1 -U sk_dev -d stamps_kitchen
psql_ci() {
    docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen -v ON_ERROR_STOP=1 "$@"
}
# A fresh database must have no user tables.
[[ "$(psql_ci -Atc "SELECT count(*) FROM pg_tables WHERE schemaname NOT IN ('pg_catalog','information_schema')")" == 0 ]]
echo '=== Migrations and pre-import SQL integrity ==='
sqlx migrate run
psql_ci < tests/account_integrity.sql
echo '=== SK-DEV-004C registered accounts and sessions ==='
SK_IDENTITY_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-identity --test repository -- --ignored
echo '=== SK-DEV-004D and SK-DEV-004H2 registration, email verification and login ==='
SK_AUTH_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::tests::auth_http_flow -- --ignored --exact
echo '=== SK-DEV-004E session rotation, concurrency and logout ==='
SK_AUTH_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::session_tests::session_lifecycle -- --ignored --exact
echo '=== SK-DEV-004F registered access middleware ==='
SK_AUTH_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::guard_tests::protected_profile -- --ignored --exact
echo '=== SK-DEV-004G1 registered household integrity ==='
psql_ci < tests/household_integrity.sql
echo '=== SK-DEV-004G2 household repository ==='
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-households --test repository -- --ignored
echo '=== SK-DEV-004G3 household HTTP ==='
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::household_http -- --ignored --exact
echo '=== SK-DEV-004G4 member permissions ==='
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::members::member_http -- --ignored --exact
echo '=== SK-DEV-004G5 household invitations ==='
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::invitations::invitation_http -- --ignored --exact
echo '=== SK-DEV-004G6 ownership transfer ==='
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::transfer::transfer_http -- --ignored --exact
echo '=== SK-DEV-008ABC recipes, ingredients and methods ==='
cargo test --locked -p sk-api auth::household_tests::recipe_checks::recipe_foundation -- --exact --list | grep -F "auth::household_tests::recipe_checks::recipe_foundation: test" || exit 1
SK_RECIPE_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::recipe_checks::recipe_foundation -- --ignored --exact
echo '=== SK-DEV-007 household equipment ==='
cargo test --locked -p sk-api auth::household_tests::equipment_checks::equipment_journey -- --exact --list | grep -F "auth::household_tests::equipment_checks::equipment_journey: test" || exit 1
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::equipment_checks::equipment_journey -- --ignored --exact
echo '=== SK-DEV-006 restrictions and preferences ==='
cargo test --locked -p sk-api auth::household_tests::diet_checks::diet_journey -- --exact --list | grep -F "auth::household_tests::diet_checks::diet_journey: test" || exit 1
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::diet_checks::diet_journey -- --ignored --exact
echo '=== SK-DEV-005 diner profiles ==='
cargo test --locked -p sk-api auth::household_tests::diner_checks::diner_journey -- --exact --list | grep -F "auth::household_tests::diner_checks::diner_journey: test" || exit 1
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::diner_checks::diner_journey -- --ignored --exact
echo '=== SK-DEV-004K identity lifecycle and route boundaries ==='
SK_DEV_AUTH=1 cargo test --locked -p sk-api auth::household_tests::identity_review::non_loopback_has_no_identity_routes -- --exact
SK_HOUSEHOLD_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-api auth::household_tests::verification::email_journey -- --ignored --exact
echo '=== SK-DEV-004H1 email verification integrity ==='
psql_ci < tests/email_verification_integrity.sql
# Exercise all seven down scripts in reverse dependency order, then roll back.
if [[ "$(psql_ci -Atc 'SELECT max(version) FROM _sqlx_migrations')" == 20261221120000 ]]; then
    {
        echo 'BEGIN;'
        cat migrations/20261221120000_cooking_yields.down.sql
        cat migrations/20261221050000_market_review.down.sql
        cat migrations/20261221040000_feed_scheduler.down.sql
        cat migrations/20261221030000_provider_ingestion.down.sql
        cat migrations/20261221020000_pantry_movements.down.sql
        cat migrations/20261221010000_pantry_lots.down.sql
        cat migrations/20261221000000_pantry_foundation.down.sql
        cat migrations/20261220230000_shopping_settlement.down.sql
        cat migrations/20261220220000_shopping_trips.down.sql
        cat migrations/20261220210000_shopping_lists.down.sql
        cat migrations/20261220180000_plan_alternatives.down.sql
        cat migrations/20261220160000_planning_jobs.down.sql
        cat migrations/20261220140000_planning_defaults.down.sql
        cat migrations/20261220020000_plan_revisions.down.sql
        cat migrations/20261220001500_basket_pricing.down.sql
        cat migrations/20261219233000_market.down.sql
        cat migrations/20261219200000_recipe_library.down.sql
        cat migrations/20261219193000_recipe_lifecycle.down.sql
        cat migrations/20261219180000_recipe_api.down.sql
        cat migrations/20261217153000_recipe_foundation.down.sql
        cat migrations/20261217143000_household_equipment.down.sql
        cat migrations/20261217120000_household_restrictions.down.sql
        cat migrations/20261217103000_household_diners.down.sql
        cat migrations/20261217081500_password_recovery.down.sql
        cat migrations/20261217074500_local_mail_queue.down.sql
        cat migrations/20261217034500_email_delivery.down.sql
        echo "SELECT 1 / ((NOT EXISTS (SELECT FROM information_schema.columns WHERE table_schema='identity' AND table_name='email_verifications' AND column_name='delivery_nonce'))::int);"
        cat migrations/20261217023000_email_verification.down.sql
        echo "SELECT 1 / ((to_regclass('identity.email_verifications') IS NULL)::int);"
        cat migrations/20261217013500_household_transfer_keys.down.sql
        echo "SELECT 1 / ((to_regclass('household.transfer_keys') IS NULL)::int);"
        cat migrations/20261217011000_household_invitation_keys.down.sql
        echo "SELECT 1 / ((to_regclass('household.invitation_keys') IS NULL)::int);"
        cat migrations/20261216133000_household_creation_keys.down.sql
        echo "SELECT 1 / ((to_regclass('household.creation_keys') IS NULL)::int);"
        cat migrations/20261216101000_household_foundation.down.sql
        echo "SELECT 1 / ((to_regnamespace('household') IS NOT NULL AND to_regclass('household.households') IS NULL AND to_regclass('household.memberships') IS NULL AND to_regclass('household.invitations') IS NULL AND to_regclass('household.v_active_memberships') IS NULL AND to_regclass('identity.accounts') IS NOT NULL)::int);"
        cat migrations/20261216060000_account_sessions.down.sql
        echo "SELECT 1 / ((to_regnamespace('identity') IS NOT NULL AND to_regclass('identity.accounts') IS NULL AND to_regclass('identity.tokens') IS NULL AND to_regclass('identity.sessions') IS NULL AND to_regclass('identity.passwords') IS NULL AND to_regclass('identity.v_valid_access') IS NULL)::int);"
        echo 'ROLLBACK;'
    } | psql_ci
    psql_ci < tests/account_integrity.sql
    psql_ci < tests/household_integrity.sql
    psql_ci < tests/email_verification_integrity.sql
fi
sqlx migrate info
psql_ci < tests/catalogue_integrity.sql
psql_ci < tests/nutrition_integrity.sql
# The initial nutrition integrity test requires no external data.
echo '=== Pilot dry run, persistent import and repeat ==='
pilot=data/nutrition/usda-sr-legacy-2018-04/pilot/import_pilot.sql
psql_ci < "$pilot"
[[ "$(psql_ci -Atc 'SELECT count(*) FROM nutrition.data_sources')" == 0 ]]
psql_ci -v apply=true < "$pilot"
psql_ci < "$pilot"
counts="$(psql_ci -Atc "SELECT (SELECT count(*) FROM grocery.item_types), (SELECT count(*) FROM food.ingredients), (SELECT count(*) FROM food.units), (SELECT count(*) FROM nutrition.nutrients), (SELECT count(*) FROM nutrition.data_sources), (SELECT count(*) FROM nutrition.nutrition_profiles), (SELECT count(*) FROM nutrition.v_eligible_profiles), (SELECT count(*) FROM nutrition.nutrient_values), (SELECT count(*) FROM food.ingredient_conversions)")"
[[ "$counts" == '113|26|9|34|1|5|5|170|0' ]]
echo "Pilot counts verified: $counts"
psql_ci < tests/pilot_snapshot.sql
echo '=== Read-only and rollback-only database integration ==='
SK_RUN_LOCAL_DB_TESTS=1 cargo test -p sk-nutrition-service --locked --test local_database -- --ignored --nocapture
SK_RUN_LOCAL_DB_TESTS=1 cargo test -p sk-conversions --locked --test local_database -- --ignored --nocapture
# Clone the CI pilot only. No connection to the normal development server.
echo '=== SK-DEV-008DEF recipe evaluation ==='
cargo test --locked -p sk-nutrition-service --lib recipe::tests::recipe_evaluation -- --exact --list | grep -F "recipe::tests::recipe_evaluation: test" || exit 1
SK_RECIPE_TEST_URL="${DATABASE_URL:?Disposable database required}" cargo test --locked -p sk-nutrition-service --lib recipe::tests::recipe_evaluation -- --ignored --exact
echo '=== SK-DEV-008GH recipe HTTP and bilingual starter data ==='
docker exec "$container_id" createdb -U sk_dev -T template0 stamps_kitchen_008gh
docker exec "$container_id" pg_dump -U sk_dev -d stamps_kitchen -Fc | docker exec -i "$container_id" pg_restore -U sk_dev -d stamps_kitchen_008gh --exit-on-error --single-transaction
for pass in 1 2; do
    docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_008gh -v ON_ERROR_STOP=1 < data/recipes/starter.sql
done
cargo test --locked -p sk-api auth::household_tests::recipe_api::recipe_journey -- --exact --list | grep -F "auth::household_tests::recipe_api::recipe_journey: test" || exit 1
SK_RECIPE_API_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_008gh?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::recipe_api::recipe_journey -- --ignored --exact
echo '=== SK-DEV-008I private recipes and publication review ==='
cargo test --locked -p sk-api auth::household_tests::recipe_lifecycle::publication -- --exact --list | grep -F "auth::household_tests::recipe_lifecycle::publication: test" || exit 1
SK_RECIPE_API_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_008gh?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::recipe_lifecycle::publication -- --ignored --exact
echo '=== SK-DEV-008JK recipe library ==='
cargo test --locked -p sk-api auth::household_tests::recipe_library::library_journey -- --exact --list | grep -F "auth::household_tests::recipe_library::library_journey: test" || exit 1
SK_RECIPE_API_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_008gh?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::recipe_library::library_journey -- --ignored --exact
echo '=== SK-DEV-009ABC synthetic retail market ==='
docker exec "$container_id" createdb -U sk_dev -T template0 stamps_kitchen_009abc
docker exec "$container_id" pg_dump -U sk_dev -d stamps_kitchen -Fc | docker exec -i "$container_id" pg_restore -U sk_dev -d stamps_kitchen_009abc --exit-on-error --single-transaction
for sql in tests/market_fixture.sql tests/market_checks.sql; do
    docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1 < "$sql"
done
cargo test --locked -p sk-api auth::household_tests::market_checks::market_journey -- --exact --list | grep -F "auth::household_tests::market_checks::market_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::market_checks::market_journey -- --ignored --exact
echo '=== SK-DEV-009DEF basket pricing ==='
docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1 < tests/basket_checks.sql
echo '=== SK-DEV-013DEF provider ingestion ==='
docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1 < tests/provider_ingestion.sql
echo '=== SK-DEV-013GHI scheduled feeds ==='
docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1 < tests/feed_scheduler.sql
bash tests/feed_concurrency.sh "$container_id"
echo '=== SK-DEV-009GHI optional purchase previews ==='
cargo test --locked -p sk-api auth::household_tests::preview_checks::preview_journey -- --exact --list | grep -F "auth::household_tests::preview_checks::preview_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::preview_checks::preview_journey -- --ignored --exact
echo '=== SK-DEV-010ABC household meal planner ==='
cargo test --locked -p sk-api auth::household_tests::planner_checks::planner_journey -- --exact --list | grep -F "auth::household_tests::planner_checks::planner_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::planner_checks::planner_journey -- --ignored --exact
echo '=== SK-DEV-010DEF saved plans ==='
cargo test --locked -p sk-api auth::household_tests::revision_checks::revision_journey -- --exact --list | grep -F "auth::household_tests::revision_checks::revision_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::revision_checks::revision_journey -- --ignored --exact
echo '=== SK-DEV-010GHI calendar and attendance ==='
cargo test --locked -p sk-api auth::household_tests::calendar_checks::calendar_journey -- --exact --list | grep -F "auth::household_tests::calendar_checks::calendar_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::calendar_checks::calendar_journey -- --ignored --exact
echo '=== SK-DEV-010JKL durable planning jobs ==='
cargo test --locked -p sk-api auth::household_tests::job_checks::job_journey -- --exact --list | grep -F "auth::household_tests::job_checks::job_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::job_checks::job_journey -- --ignored --exact
echo '=== SK-DEV-010MNO package mixtures and acceptance ==='
cargo test --locked -p sk-api auth::household_tests::alternative_checks::alternative_journey -- --exact --list | grep -F "auth::household_tests::alternative_checks::alternative_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::alternative_checks::alternative_journey -- --ignored --exact
echo '=== SK-DEV-010PQR planning review ==='
cargo test --locked -p sk-api auth::diners::basket::performance::pricing_benchmark -- --exact --list | grep -F "auth::diners::basket::performance::pricing_benchmark: test" || exit 1
cargo test --locked -p sk-api auth::diners::basket::performance::pricing_benchmark -- --ignored --exact --nocapture
cargo test --locked -p sk-api auth::household_tests::planning_review::planning_review_journey -- --exact --list | grep -F "auth::household_tests::planning_review::planning_review_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::planning_review::planning_review_journey -- --ignored --exact
echo '=== SK-DEV-011ABC shopping lists ==='
cargo test --locked -p sk-api auth::household_tests::shopping_checks::shopping_journey -- --exact --list | grep -F "auth::household_tests::shopping_checks::shopping_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::shopping_checks::shopping_journey -- --ignored --exact
echo '=== SK-DEV-011DEF shared shopping trips ==='
cargo test --locked -p sk-api auth::household_tests::trip_checks::trip_journey -- --exact --list | grep -F "auth::household_tests::trip_checks::trip_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::trip_checks::trip_journey -- --ignored --exact
echo '=== SK-DEV-015ABC monthly spending ==='
bash tests/monthly_spending.sh | docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1
echo '=== SK-DEV-016DEF food waste ==='
bash tests/food_waste.sh | docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1
echo '=== SK-DEV-011GHI shopping settlement ==='
cargo test --locked -p sk-api auth::household_tests::settlement_checks::settlement_journey -- --exact --list | grep -F "auth::household_tests::settlement_checks::settlement_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::settlement_checks::settlement_journey -- --ignored --exact
echo '=== SK-DEV-012ABC pantry foundation ==='
cargo test --locked -p sk-api auth::household_tests::pantry_checks::pantry_journey -- --exact --list | grep -F "auth::household_tests::pantry_checks::pantry_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::pantry_checks::pantry_journey -- --ignored --exact
echo '=== SK-DEV-012DEF pantry purchase imports ==='
cargo test --locked -p sk-api auth::household_tests::lot_checks::lot_journey -- --exact --list | grep -F "auth::household_tests::lot_checks::lot_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::lot_checks::lot_journey -- --ignored --exact
echo '=== SK-DEV-012GHI pantry movements ==='
cargo test --locked -p sk-api auth::household_tests::movement_checks::movement_journey -- --exact --list | grep -F "auth::household_tests::movement_checks::movement_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::movement_checks::movement_journey -- --ignored --exact
echo '=== SK-DEV-012JKL pantry planning ==='
cargo test --locked -p sk-api auth::household_tests::inventory_checks::inventory_journey -- --exact --list | grep -F "auth::household_tests::inventory_checks::inventory_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::inventory_checks::inventory_journey -- --ignored --exact
echo '=== SK-DEV-012MNO pantry review ==='
cargo test --locked -p sk-api auth::household_tests::pantry_review::pantry_lifecycle -- --exact --list | grep -F "auth::household_tests::pantry_review::pantry_lifecycle: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::pantry_review::pantry_lifecycle -- --ignored --exact
echo '=== SK-DEV-013ABC branch coverage ==='
cargo test --locked -p sk-api auth::household_tests::market_coverage_checks::market_coverage_journey -- --exact --list | grep -F "auth::household_tests::market_coverage_checks::market_coverage_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::market_coverage_checks::market_coverage_journey -- --ignored --exact
echo '=== SK-DEV-013JKL market review ==='
cargo test --locked -p sk-api auth::household_tests::price_review_checks::price_review_journey -- --exact --list | grep -F "auth::household_tests::price_review_checks::price_review_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::price_review_checks::price_review_journey -- --ignored --exact
echo '=== SK-DEV-013MNO market lifecycle ==='
cargo test --locked -p sk-api auth::household_tests::market_lifecycle::market_journey_review -- --exact --list | grep -F "auth::household_tests::market_lifecycle::market_journey_review: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::market_lifecycle::market_journey_review -- --ignored --exact
echo '=== SK-DEV-014MNO nutrition lifecycle ==='
bash tests/nutrition_lifecycle.sh | docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1
echo '=== SK-DEV-014GHI cooking yields ==='
docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1 < tests/cooking_yields.sql
echo '=== SK-DEV-014DEF nutrition expansion ==='
python3 -B tests/nutrition_extractor.py
{
    echo 'BEGIN;'
    cat data/nutrition/expansion/import.sql tests/nutrition_expansion.sql
} | docker exec -i "$container_id" psql -X -U sk_dev -d stamps_kitchen_009abc -v ON_ERROR_STOP=1
echo '=== SK-DEV-014ABC nutrition coverage ==='
cargo test --locked -p sk-api auth::household_tests::nutrition_coverage_checks::nutrition_coverage_journey -- --exact --list | grep -F "auth::household_tests::nutrition_coverage_checks::nutrition_coverage_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::nutrition_coverage_checks::nutrition_coverage_journey -- --ignored --exact
echo '=== SK-DEV-014JKL cooking preview ==='
cargo test --locked -p sk-api auth::household_tests::cooking_checks::cooking_journey -- --exact --list | grep -F "auth::household_tests::cooking_checks::cooking_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::cooking_checks::cooking_journey -- --ignored --exact
cargo test --locked -p sk-api auth::household_tests::basket_checks::basket_journey -- --exact --list | grep -F "auth::household_tests::basket_checks::basket_journey: test" || exit 1
SK_MARKET_TEST_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_009abc?sslmode=disable" cargo test --locked -p sk-api auth::household_tests::basket_checks::basket_journey -- --ignored --exact
echo '=== Isolated reliability clone ==='
docker exec "$container_id" createdb -U sk_dev -T template0 stamps_kitchen_003e4
docker exec "$container_id" pg_dump -U sk_dev -d stamps_kitchen -Fc | \
    docker exec -i "$container_id" pg_restore -U sk_dev -d stamps_kitchen_003e4 --exit-on-error --single-transaction
SK_NUTRITION_TEST_DATABASE_URL="postgresql://sk_dev:${password}@127.0.0.1:${port}/stamps_kitchen_003e4?sslmode=disable" \
SK_RUN_RELIABILITY_TESTS=1 cargo test -p sk-nutrition-service --locked --test reliability -- --ignored --nocapture
# Start a fresh local API using the disposable database, never the normal .env URL.
echo '=== HTTP smoke tests ==='
cargo run -p sk-api --locked > "$log_file" 2>&1 &
api_pid=$!
for ((attempt=0; attempt<60; attempt++)); do
    kill -0 "$api_pid" 2>/dev/null || { echo 'API exited before readiness'; exit 1; }
    if curl -fsS --max-time 3 http://127.0.0.1:8080/api/v1/ready >/dev/null 2>&1; then
        break
    fi
    sleep 1
done
kill -0 "$api_pid"
curl -fsS --max-time 5 http://127.0.0.1:8080/api/v1/health
printf '\n'
curl -fsS --max-time 5 http://127.0.0.1:8080/api/v1/ready
printf '\n'
python3 tests/catalogue_smoke.py
python3 tests/measurements_smoke.py
echo 'ALL 003G.2 INTEGRATION CHECKS PASSED'
