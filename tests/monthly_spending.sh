#!/bin/bash
set -euo pipefail
echo 'BEGIN;'
echo 'CREATE TEMP TABLE shopping_lists(id uuid,household_id uuid,author_id uuid,shared boolean);'
echo 'CREATE TEMP TABLE shopping_purchases(id uuid,list_id uuid,paid_fils bigint,delivery_fils bigint,recorded_at timestamptz);'
echo 'CREATE TEMP TABLE trip_events(purchase_id uuid,list_id uuid,list_version bigint,kind text,paid_fils bigint,delivery_fils bigint,recorded_at timestamptz);'
echo 'CREATE FUNCTION pg_temp.report(uuid,uuid,int,int,bigint) RETURNS text LANGUAGE sql AS $body$'
sed 's/household\./pg_temp./g' apps/api/src/auth/diners/monthly_spending.sql
echo '$body$;'
cat tests/monthly_spending.sql
echo 'ROLLBACK;'
