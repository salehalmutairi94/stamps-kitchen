#!/bin/bash
set -euo pipefail
test "${SK_RUN_CI_INTEGRATION:-}" = 1
container_id="${1:?disposable CI container required}"
test "$container_id" != sk-postgres
psql_feed() {
 docker exec -i "$container_id" psql -XqAt -v ON_ERROR_STOP=1 -U sk_dev -d "$1"
}
db=stamps_kitchen_feed_workers
psql_feed postgres <<'SQL'
CREATE DATABASE stamps_kitchen_feed_workers TEMPLATE stamps_kitchen_009abc;
SQL
psql_feed "$db" <<'SQL'
SELECT grocery.schedule_feed(p.id,'race-'||x,jsonb_build_array(jsonb_build_object(
 'offer_id',o.id,'external_ref','race-'||x,'price_fils',700,
 'observed_at',statement_timestamp()-x*interval '10 minutes','stock_status','IN_STOCK')),
 statement_timestamp()-x*interval '1 minute')
 FROM grocery.providers p CROSS JOIN grocery.offers o CROSS JOIN generate_series(1,2) x
 WHERE o.store_sku='A4' AND p.code='DEMO';
SQL
# Keep the first transaction open until the second worker commits.
work=$(mktemp -d)
trap 'rm -f "$work/input" "$work/result"; rmdir "$work"' EXIT
mkfifo "$work/input"
psql_feed "$db" <"$work/input" >"$work/result" &
worker=$!
exec 3>"$work/input"
printf '%s\n' "BEGIN; SET idle_in_transaction_session_timeout='30s'; SELECT grocery.tick_feed();" >&3
for ((i=0;i<100;i++)); do
 if test -s "$work/result"; then break; fi
 sleep 0.1
done
test -s "$work/result"
first=$(cat "$work/result")
second=$(printf '%s\n' "SET statement_timeout='5s'; SELECT grocery.tick_feed();" | psql_feed "$db")
test -n "$second"
test "$second" != "$first"
# EOF disconnects psql without a COMMIT and PostgreSQL releases the claim.
exec 3>&-
wait "$worker"
recovered=$(echo 'SELECT grocery.tick_feed();' | psql_feed "$db")
test "$recovered" = "$first"
test "$(echo "SELECT count(*) FROM grocery.price_snapshots WHERE external_ref IN ('race-1','race-2');" | psql_feed "$db")" = 2
test "$(echo "SELECT count(*) FROM grocery.feed_jobs WHERE state='IMPORTED' AND tries=1;" | psql_feed "$db")" = 2
echo "Concurrent feed workers and disconnect recovery passed"
