#!/bin/bash
# Emit one transaction using the actual queries shipped in the API.
set -euo pipefail
echo 'BEGIN;'
echo "DO \$\$ BEGIN IF current_database() <> 'stamps_kitchen_009abc' THEN RAISE EXCEPTION 'Disposable clone required'; END IF; END \$\$;"
cat data/nutrition/expansion/import.sql
echo 'CREATE FUNCTION pg_temp.preview(uuid,uuid,text,text) RETURNS text LANGUAGE sql AS $query$'
cat apps/api/src/auth/diners/cooking.sql
echo
echo '$query$;'
echo 'CREATE FUNCTION pg_temp.coverage(uuid[],text[]) RETURNS text LANGUAGE sql AS $query$'
cat apps/api/src/auth/diners/nutrition_coverage.sql
echo
echo '$query$;'
cat tests/nutrition_lifecycle.sql
echo 'ROLLBACK;'
