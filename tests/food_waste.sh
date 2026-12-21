#!/bin/bash
set -euo pipefail
cat <<'SQL'
BEGIN;
CREATE TEMP TABLE units(id uuid,code text);
CREATE TEMP TABLE pantry_stock(id uuid,household_id uuid,ingredient_id uuid,edible boolean);
CREATE TEMP TABLE pantry_movements(household_id uuid,stock_id uuid,unit_id uuid,kind text,delta numeric,recorded_at timestamptz);
CREATE FUNCTION pg_temp.report(uuid,int,int) RETURNS text LANGUAGE sql AS $body$
SQL
sed 's/household\./pg_temp./g;s/food\.units/pg_temp.units/g' apps/api/src/auth/diners/food_waste.sql
cat <<'SQL'
$body$;
DO $$
DECLARE h uuid:=uuidv7(); g uuid:=uuidv7(); ea uuid:=uuidv7(); l uuid:=uuidv7(); other uuid:=uuidv7(); x uuid:=uuidv7(); r jsonb;
BEGIN
 INSERT INTO units VALUES(g,'G'),(ea,'EA');
 INSERT INTO pantry_stock VALUES(l,h,uuidv7(),true),(x,h,NULL,false);
 INSERT INTO pantry_movements VALUES
 (h,l,g,'WASTE',-1.000001,'2026-11-30 21:00:00+00'),
 (h,l,g,'SPOILAGE',-3,'2026-12-31 20:59:59+00'),
 (h,l,g,'CONSUME',-7,'2026-12-01 12:00:00+00'),
 (h,l,g,'WASTE',-999,'2026-12-31 21:00:00+00'),
 (h,l,g,'RETURN',-90,'2026-12-02 12:00:00+00'),
 (h,l,g,'CORRECT',-45,'2026-12-02 12:00:00+00'),
 (h,x,ea,'WASTE',-45,'2026-12-02 12:00:00+00');
 FOR i IN 1..7 LOOP
 x:=uuidv7();
 INSERT INTO pantry_stock VALUES(x,h,uuidv7(),true);
 INSERT INTO pantry_movements VALUES(h,x,ea,'WASTE',-i,'2026-12-02 00:00:00+00');
 END LOOP;
 r:=pg_temp.report(h,2026,12)::jsonb;
 IF r IS NULL OR NOT (r @> '{"units":[{"unit":"G","consumed":"7","wasted":"1.000001","spoiled":"3","discarded":"4.000001","entry_count":3},{"unit":"EA","discarded":"28","affected_ingredients":7}]}')
 OR jsonb_array_length(r#>'{units,0,top_losses}') IS DISTINCT FROM 5
 OR r#>>'{units,0,top_losses,4,discarded}' IS DISTINCT FROM '3'
 OR pg_temp.report(other,2026,12)::jsonb->'units' IS DISTINCT FROM '[]'::jsonb
 THEN RAISE EXCEPTION 'bad report %',r; END IF;
 RAISE NOTICE '016ABC passed';
END $$;
DO $$
DECLARE h uuid:=uuidv7(); g uuid:=uuidv7(); ea uuid:=uuidv7(); l uuid:=uuidv7(); x uuid:=uuidv7();
 other uuid:=uuidv7(); y uuid:=uuidv7(); r jsonb; d date:=(statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date;
 first_kw date:=date_trunc('month',d::timestamp)::date;
BEGIN
 INSERT INTO units VALUES(g,'G'),(ea,'EA');
 INSERT INTO pantry_stock VALUES(l,h,uuidv7(),true),(x,h,uuidv7(),true),(y,other,uuidv7(),true);
 INSERT INTO pantry_movements VALUES
 (h,l,g,'WASTE',-8.000001,'2024-02-29 20:59:59+00'),
 (h,l,g,'SPOILAGE',-3,'2024-02-29 21:00:00+00'),
 (h,l,g,'WASTE',-2,'2024-03-29 20:59:59+00'),
 (h,l,g,'WASTE',-100,'2024-03-29 21:00:00+00'),
 (h,x,ea,'SPOILAGE',-1,'2024-02-01 12:00:00+00'),
 (other,y,g,'WASTE',-500,'2024-02-15 00:00:00+00');
 r:=pg_temp.report(h,2024,3)::jsonb;
 IF r IS NULL OR NOT (r @> '{"units":[{"unit":"G","discarded":"105"}],"matched_period":{"day_count":29,"previous_end_date":"2024-02-29","end_date":"2024-03-29","units":[{"unit":"G","discarded":"5","previous_discarded":"8.000001","discarded_change":"-3.000001"},{"unit":"EA","entry_count":0,"previous_entry_count":1,"discarded_change":"-1"}]}}')
 OR jsonb_array_length(r->'units') IS DISTINCT FROM 1 THEN RAISE EXCEPTION 'Leap comparison %',r; END IF;
 IF pg_temp.report(h,2024,1)::jsonb#>>'{matched_period,previous_start_date}' IS DISTINCT FROM '2023-12-01'
 OR pg_temp.report(h,1,1)::jsonb->'matched_period' IS DISTINCT FROM 'null'::jsonb
 OR pg_temp.report(h,9999,12)::jsonb->'matched_period' IS DISTINCT FROM 'null'::jsonb
 THEN RAISE EXCEPTION 'Calendar bounds failed'; END IF;
 h:=uuidv7(); l:=uuidv7(); INSERT INTO pantry_stock VALUES(l,h,uuidv7(),true);
 INSERT INTO pantry_movements VALUES(h,l,g,'WASTE',-20,d::timestamp AT TIME ZONE 'Asia/Kuwait');
 r:=pg_temp.report(h,extract(year FROM d)::int,extract(month FROM d)::int)::jsonb;
 IF r#>>'{units,0,discarded}' IS DISTINCT FROM '20'
 OR (first_kw=d AND r->'matched_period' IS DISTINCT FROM 'null'::jsonb)
 OR (first_kw<d AND r#>'{matched_period,units}' IS DISTINCT FROM '[]'::jsonb)
 THEN RAISE EXCEPTION 'Partial day %',r; END IF;
 RAISE NOTICE '016DEF passed';
END $$;
ROLLBACK;
SQL
