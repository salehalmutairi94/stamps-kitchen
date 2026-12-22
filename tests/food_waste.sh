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
DO $$
DECLARE
 h uuid:=uuidv7(); g uuid:=uuidv7(); ea uuid:=uuidv7(); i uuid; lot uuid; first_lot uuid; piece uuid:=uuidv7();
 r jsonb; a jsonb; b jsonb; change_sum numeric;
BEGIN
 INSERT INTO units VALUES(g,'G'),(ea,'EA');
 FOR k IN 1..7 LOOP
   i:=('00000000-0000-0000-0000-'||lpad(k::text,12,'0'))::uuid;
   lot:=uuidv7();
   INSERT INTO pantry_stock VALUES(lot,h,i,true);
   INSERT INTO pantry_movements VALUES(h,lot,g,'WASTE',-k,'2024-02-02 00:00:00+00');
   IF k=1 THEN
     lot:=uuidv7(); first_lot:=lot;
     INSERT INTO pantry_stock VALUES(lot,h,i,true);
     INSERT INTO pantry_movements VALUES
       (h,lot,g,'SPOILAGE',-8,'2024-03-01 00:00:00+00'),
       (h,lot,g,'WASTE',-99,'2024-03-30 00:00:00+00');
   END IF;
 END LOOP;
 INSERT INTO pantry_stock VALUES(piece,h,uuidv7(),true);
 INSERT INTO pantry_movements VALUES
 (h,piece,ea,'CONSUME',-1,'2024-03-01 00:00:00+00');
 r:=pg_temp.report(h,2024,3)::jsonb;
 a:=r#>'{matched_period,units,1}';
 IF a IS NULL OR NOT (a @> '{"unit":"G","changed_ingredients":7,"discarded_change":"-20","other_discarded_change":"-5"}')
 OR jsonb_array_length(a->'top_changes') IS DISTINCT FROM 5
 OR a#>>'{top_changes,0,discarded_change}' IS DISTINCT FROM '7'
 OR a#>>'{top_changes,0,wasted_change}' IS DISTINCT FROM '-1'
 OR a#>>'{top_changes,0,spoiled_change}' IS DISTINCT FROM '8'
 OR a#>>'{top_changes,1,discarded_change}' IS DISTINCT FROM '-7'
 OR r#>'{matched_period,units,0,top_changes}' IS DISTINCT FROM '[]'::jsonb
 THEN RAISE EXCEPTION 'Ranking or date cutoff %',r; END IF;
 SELECT sum((item->>'discarded_change')::numeric) INTO change_sum FROM jsonb_array_elements(a->'top_changes') item;
 IF change_sum+(a->>'other_discarded_change')::numeric IS DISTINCT FROM (a->>'discarded_change')::numeric
 THEN RAISE EXCEPTION 'Changes do not reconcile'; END IF;
 INSERT INTO pantry_movements VALUES
 (h,first_lot,g,'WASTE',-7,'2024-02-01 00:00:00+00');
 b:=pg_temp.report(h,2024,3)::jsonb#>'{matched_period,units,1}';
 IF b->>'changed_ingredients' IS DISTINCT FROM '6' OR b#>>'{top_changes,0,discarded_change}' IS DISTINCT FROM '-7'
 THEN RAISE EXCEPTION 'Unchanged loss should drop from ranking %',b; END IF;
 RAISE NOTICE '016GHI passed';
END $$;
DO $$
DECLARE
 h uuid:=uuidv7(); g uuid:=uuidv7(); ea uuid:=uuidv7(); l uuid:=uuidv7(); x uuid:=uuidv7();
 r jsonb; a jsonb;
BEGIN
 INSERT INTO units VALUES(g,'G'),(ea,'EA');
 INSERT INTO pantry_stock VALUES(l,h,uuidv7(),true),(x,h,uuidv7(),true);
 INSERT INTO pantry_movements VALUES
 (h,l,g,'CONSUME',-8,'2024-02-01 00:00:00+00'),
 (h,l,g,'SPOILAGE',-2,'2024-02-02 00:00:00+00'),
 (h,l,g,'CONSUME',-27,'2024-03-01 00:00:00+00'),
 (h,l,g,'WASTE',-1,'2024-03-02 00:00:00+00'),
 (h,l,g,'SPOILAGE',-2,'2024-03-03 00:00:00+00'),
 (h,l,g,'WASTE',-10,'2024-03-30 00:00:00+00'),
 (h,x,ea,'CONSUME',-2,'2024-03-01 00:00:00+00');
 r:=pg_temp.report(h,2024,3)::jsonb;
 IF r IS NULL OR NOT (r @> '{"units":[{"unit":"G","discarded_share_bps":3250},{"unit":"EA","discarded_share_bps":0}],
 "matched_period":{"units":[{"unit":"G","consumed":"27","previous_consumed":"8","discarded_change":"1",
 "discarded_share_bps":1000,"previous_discarded_share_bps":2000,"share_change_bps":-1000},
 {"unit":"EA","discarded_share_bps":0,"previous_discarded_share_bps":null,"share_change_bps":null}]}}')
 THEN RAISE EXCEPTION 'Share comparison %',r; END IF;
 INSERT INTO pantry_movements VALUES
 (h,l,g,'CONSUME',-0.019999,'2024-04-01 00:00:00+00'),
 (h,l,g,'WASTE',-0.000001,'2024-04-02 00:00:00+00'),
 (h,x,ea,'SPOILAGE',-3,'2024-04-01 00:00:00+00');
 a:=pg_temp.report(h,2024,4)::jsonb;
 IF a IS NULL OR NOT (a @> '{"units":[{"unit":"G","discarded_share_bps":1},{"unit":"EA","discarded_share_bps":10000}]}')
 OR pg_temp.report(h,2024,5)::jsonb#>'{matched_period,units,0,discarded_share_bps}' IS DISTINCT FROM 'null'::jsonb
 THEN RAISE EXCEPTION 'Rounding or missing activity %',a; END IF;
 RAISE NOTICE '016JKL passed';
END $$;
DO $$
DECLARE
 h uuid:=uuidv7(); g uuid:=uuidv7(); ea uuid:=uuidv7(); l uuid:=uuidv7(); x uuid:=uuidv7();
 r jsonb; a jsonb; b jsonb; row_data jsonb; field_name text; quantity numeric;
BEGIN
 INSERT INTO units VALUES(g,'G'),(ea,'EA');
 INSERT INTO pantry_stock VALUES(l,h,uuidv7(),true),(x,h,uuidv7(),true);
 INSERT INTO pantry_movements VALUES
 (h,l,g,'WASTE',-99,'2024-01-31 20:59:59+00'),
 (h,l,g,'WASTE',-1.000001,'2024-01-31 21:00:00+00'),
 (h,l,g,'SPOILAGE',-2,'2024-02-01 11:00:00+00'),
 (h,l,g,'CONSUME',-9.000003,'2024-02-01 20:59:59+00'),
 (h,l,g,'CONSUME',-1,'2024-02-01 21:00:00+00'),
 (h,l,g,'RETURN',-5,'2024-02-04 11:00:00+00'),
 (h,x,ea,'CONSUME',-1,'2024-02-02 12:00:00+00'),
 (h,l,g,'WASTE',-3,'2024-02-29 20:59:59+00'),
 (h,l,g,'WASTE',-99,'2024-02-29 21:00:00+00');
 r:=pg_temp.report(h,2024,2)::jsonb;
 SELECT item INTO a FROM jsonb_array_elements(r->'units') item WHERE item->>'unit'='G';
 SELECT item INTO b FROM jsonb_array_elements(r->'units') item WHERE item->>'unit'='EA';
 IF a IS NULL OR b IS NULL OR NOT (a @> '{"loss_days":2,"discarded":"6.000001","entry_count":5}')
 OR jsonb_array_length(a->'days') IS DISTINCT FROM 3
 OR NOT (a#>'{days,0}' @> '{"date":"2024-02-01","entry_count":3,"discarded":"3.000001","discarded_share_bps":2500}')
 OR NOT (a#>'{days,1}' @> '{"date":"2024-02-02","discarded":"0","cumulative_discarded":"3.000001","discarded_share_bps":0}')
 OR NOT (a#>'{days,2}' @> '{"date":"2024-02-29","discarded":"3","discarded_share_bps":10000}')
 OR NOT (b @> '{"loss_days":0,"days":[{"cumulative_discarded":"0","consumed":"1"}]}')
 THEN RAISE EXCEPTION 'Daily boundaries or unit isolation %',r; END IF;
 FOR row_data IN SELECT value FROM jsonb_array_elements(r->'units') LOOP
   FOREACH field_name IN ARRAY ARRAY['entry_count','consumed','wasted','spoiled','discarded'] LOOP
     SELECT sum((item->>field_name)::numeric) INTO quantity FROM jsonb_array_elements(row_data->'days') item;
     IF quantity IS NULL OR quantity IS DISTINCT FROM (row_data->>field_name)::numeric
     THEN RAISE EXCEPTION 'Daily sum mismatch %',field_name; END IF;
   END LOOP;
   IF row_data#>>'{days,-1,cumulative_discarded}' IS DISTINCT FROM row_data->>'discarded'
   THEN RAISE EXCEPTION 'Closing total mismatch'; END IF;
 END LOOP;
 RAISE NOTICE '016MNO passed';
END $$;
ROLLBACK;
SQL
