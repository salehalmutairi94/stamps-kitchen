-- Isolated fixture. The first purchase is one second before the Kuwait month boundary.
DO $$
DECLARE
 h uuid:=uuidv7(); a uuid:=uuidv7(); editor uuid:=uuidv7();
 l uuid:=uuidv7(); private_id uuid:=uuidv7(); outside_id uuid:=uuidv7();
 p uuid:=uuidv7(); r jsonb;
BEGIN
 INSERT INTO pg_temp.shopping_lists VALUES(l,h,a,true),(private_id,h,a,false),(outside_id,uuidv7(),a,true);
 INSERT INTO pg_temp.shopping_purchases VALUES
 (p,l,900,100,'2026-01-31 20:59:59+00'),
 (uuidv7(),private_id,300,NULL,'2026-02-01 00:00:00+00'),
 (uuidv7(),outside_id,9000,NULL,'2026-02-01 00:00:00+00');
 INSERT INTO pg_temp.trip_events VALUES
 (p,l,2,'CORRECTION',800,100,'2026-01-31 21:00:00+00'),
 (p,l,3,'CORRECTION',850,100,'2026-02-02 00:00:00+00'),
 (NULL,l,4,'COMPLETE',NULL,NULL,'2026-02-02 01:00:00+00'),
 (p,l,5,'REFUND',750,0,'2026-02-28 21:00:00+00');
 r:=pg_temp.report(h,a,2026,1,999)::jsonb;
 IF r IS NULL OR NOT (r @> '{"net_fils":"1000","balance_fils":"-1","status":"OVER","entry_count":1}') THEN RAISE EXCEPTION 'January %',r; END IF;
 r:=pg_temp.report(h,a,2026,2,250)::jsonb;
 IF r IS NULL OR NOT (r @> '{"gross_fils":"300","correction_delta_fils":"-50","refund_fils":"0","balance_fils":"0","status":"AT_LIMIT","active_lists":2}')
 OR r->'days' IS DISTINCT FROM '[{"date":"2026-02-01","net_fils":"200"},{"date":"2026-02-02","net_fils":"50"}]'::jsonb
 THEN RAISE EXCEPTION 'February %',r; END IF;
 r:=pg_temp.report(h,editor,2026,2,0)::jsonb;
 IF r IS NULL OR NOT (r @> '{"net_fils":"-50","active_lists":1,"entry_count":2}') THEN RAISE EXCEPTION 'Private list leaked %',r; END IF;
 r:=pg_temp.report(h,a,2026,3,100)::jsonb;
 IF r IS NULL OR NOT (r @> '{"refund_fils":"200","net_fils":"-200","balance_fils":"300","goods_net_fils":"-100","delivery_net_fils":"-100","status":"UNDER"}')
 THEN RAISE EXCEPTION 'March %',r; END IF;
 UPDATE pg_temp.shopping_lists SET shared=false;
 r:=pg_temp.report(h,editor,2026,3,100)::jsonb;
 IF r IS NULL OR NOT (r @> '{"net_fils":"0","days":[],"active_lists":0,"entry_count":0}') THEN RAISE EXCEPTION 'Revocation %',r; END IF;
 RAISE NOTICE '015ABC monthly report passed';
END $$;

DO $$
DECLARE
 h uuid:=uuidv7(); a uuid:=uuidv7(); editor uuid:=uuidv7();
 l uuid:=uuidv7(); p uuid:=uuidv7(); r jsonb; w jsonb;
BEGIN
 -- May 2026 spans six calendar weeks. The last Sunday reverses the overage.
 INSERT INTO pg_temp.shopping_lists VALUES(l,h,a,false);
 INSERT INTO pg_temp.shopping_purchases VALUES
 (p,l,950,50,'2026-05-02 20:59:59+00'),
 (uuidv7(),l,25,NULL,'2026-05-02 21:00:00+00');
 INSERT INTO pg_temp.trip_events VALUES
 (p,l,3,'REFUND',850,50,'2026-05-30 21:00:00+00');
 r:=pg_temp.report(h,a,2026,5,1000)::jsonb;
 w:=r->'weeks';
 IF r IS NULL OR NOT (r @> '{"first_over_budget_date":"2026-05-03","status":"UNDER","net_fils":"925"}')
 OR jsonb_array_length(w) IS DISTINCT FROM 6
 OR w->0 IS DISTINCT FROM '{"start_date":"2026-05-01","end_date":"2026-05-02","net_fils":"1000","cumulative_net_fils":"1000","balance_fils":"0"}'::jsonb
 OR w->1->>'balance_fils' IS DISTINCT FROM '-25'
 OR w->4->>'cumulative_net_fils' IS DISTINCT FROM '1025'
 OR w->5 IS DISTINCT FROM '{"start_date":"2026-05-31","end_date":"2026-05-31","net_fils":"-100","cumulative_net_fils":"925","balance_fils":"75"}'::jsonb
 THEN RAISE EXCEPTION 'Weekly reconciliation %',r; END IF;
 r:=pg_temp.report(h,editor,2026,5,0)::jsonb;
 IF NOT (r @> '{"first_over_budget_date":null,"days":[]}')
 OR EXISTS (SELECT FROM jsonb_array_elements(r->'weeks') x WHERE NOT (x @> '{"net_fils":"0","cumulative_net_fils":"0","balance_fils":"0"}'))
 THEN RAISE EXCEPTION 'Private activity exposed %',r; END IF;
 UPDATE pg_temp.shopping_lists SET shared=true WHERE id=l;
 IF pg_temp.report(h,editor,2026,5,1000)::jsonb->'weeks' IS DISTINCT FROM w
 THEN RAISE EXCEPTION 'Sharing did not restore weeks'; END IF;
 IF jsonb_array_length(pg_temp.report(h,a,2026,2,0)::jsonb->'weeks') IS DISTINCT FROM 4
 OR pg_temp.report(h,a,2024,2,0)::jsonb#>>'{weeks,-1,end_date}' IS DISTINCT FROM '2024-02-29'
 OR pg_temp.report(h,a,1,1,0)::jsonb#>>'{weeks,0,start_date}' IS DISTINCT FROM '0001-01-01'
 OR pg_temp.report(h,a,9999,12,0)::jsonb#>>'{weeks,-1,end_date}' IS DISTINCT FROM '9999-12-31'
 THEN RAISE EXCEPTION 'Calendar clipping failed'; END IF;
 RAISE NOTICE '015DEF weekly checks passed';
END $$;

DO $$
DECLARE
 h uuid:=uuidv7(); a uuid:=uuidv7(); editor uuid:=uuidv7();
 l uuid:=uuidv7(); p uuid:=uuidv7(); r jsonb; prior jsonb;
BEGIN
 INSERT INTO pg_temp.shopping_lists VALUES(l,h,a,false);
 INSERT INTO pg_temp.shopping_purchases VALUES
 (p,l,1000,100,'2026-11-30 20:59:59+00'),
 (uuidv7(),l,400,50,'2026-12-31 21:00:00+00'),
 (uuidv7(),l,900,0,'2027-01-31 21:00:00+00');
 INSERT INTO pg_temp.trip_events VALUES
 (p,l,2,'CORRECTION',900,100,'2026-11-30 21:00:00+00'),
 (p,l,3,'REFUND',800,0,'2026-12-31 20:59:59+00');
 r:=pg_temp.report(h,a,2027,1,450)::jsonb;
 prior:=pg_temp.report(h,a,2026,12,0)::jsonb;
 IF r IS NULL OR NOT (r @> '{"net_fils":"450","balance_fils":"0","entry_count":1,"first_over_budget_date":null,
 "previous_month":{"year":2026,"month":12,"entry_count":2,"net_fils":"-300","goods_net_fils":"-200","delivery_net_fils":"-100","change_fils":"750"}}')
 OR r#>>'{previous_month,net_fils}' IS DISTINCT FROM prior->>'net_fils'
 OR r#>>'{weeks,-1,cumulative_net_fils}' IS DISTINCT FROM '450'
 THEN RAISE EXCEPTION 'January comparison failed %',r; END IF;
 r:=pg_temp.report(h,editor,2027,1,0)::jsonb;
 IF r IS NULL OR NOT (r @> '{"entry_count":0,"previous_month":{"entry_count":0,"net_fils":"0","change_fils":"0"}}')
 THEN RAISE EXCEPTION 'Private comparison leaked %',r; END IF;
 UPDATE pg_temp.shopping_lists SET shared=true WHERE id=l;
 r:=pg_temp.report(h,editor,2026,12,0)::jsonb;
 IF r IS DISTINCT FROM prior OR NOT (r @> '{"previous_month":{"net_fils":"1100","change_fils":"-1400"}}')
 THEN RAISE EXCEPTION 'Shared comparison failed %',r; END IF;
 IF pg_temp.report(h,a,1,1,0)::jsonb->'previous_month' IS DISTINCT FROM 'null'::jsonb
 OR pg_temp.report(h,a,2024,3,0)::jsonb#>>'{previous_month,month}' IS DISTINCT FROM '2'
 THEN RAISE EXCEPTION 'Calendar range failed'; END IF;
 RAISE NOTICE '015GHI comparison checks passed';
END $$;

DO $$
DECLARE
 h uuid:=uuidv7(); a uuid:=uuidv7(); editor uuid:=uuidv7();
 l uuid:=uuidv7(); p uuid:=uuidv7(); r jsonb; v jsonb;
 today_kw date:=(statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date;
 first_kw date:=date_trunc('month',today_kw::timestamp)::date;
 n int:=least(today_kw-first_kw,first_kw-(first_kw-interval '1 month')::date);
BEGIN
 INSERT INTO pg_temp.shopping_lists VALUES(l,h,a,false);
 INSERT INTO pg_temp.shopping_purchases VALUES
 (p,l,900,100,'2024-02-29 20:59:59+00'),
 (uuidv7(),l,400,50,'2024-02-29 21:00:00+00'),
 (uuidv7(),l,800,0,'2024-03-29 21:00:00+00');
 INSERT INTO pg_temp.trip_events VALUES
 (p,l,3,'REFUND',800,0,'2024-03-29 20:59:59+00');
 r:=pg_temp.report(h,a,2024,3,1000)::jsonb;
 IF r IS NULL OR NOT (r @> '{"net_fils":"1050","previous_month":{"change_fils":"50"},
 "matched_period":{"day_count":29,"start_date":"2024-03-01","end_date":"2024-03-29",
 "previous_start_date":"2024-02-01","previous_end_date":"2024-02-29",
 "entry_count":2,"previous_entry_count":1,"net_fils":"250","previous_net_fils":"1000","change_fils":"-750"}}')
 THEN RAISE EXCEPTION 'Leap month or full comparison failed %',r; END IF;
 v:=pg_temp.report(h,editor,2024,3,0)::jsonb->'matched_period';
 IF v IS NULL OR NOT (v @> '{"entry_count":0,"previous_entry_count":0,"net_fils":"0","previous_net_fils":"0","change_fils":"0"}')
 THEN RAISE EXCEPTION 'Private activity leaked %',v; END IF;
 UPDATE pg_temp.shopping_lists SET shared=true WHERE id=l;
 IF pg_temp.report(h,editor,2024,3,0)::jsonb->'matched_period' IS DISTINCT FROM r->'matched_period'
 OR pg_temp.report(h,a,2023,2,0)::jsonb#>>'{matched_period,previous_end_date}' IS DISTINCT FROM '2023-01-28'
 OR pg_temp.report(h,a,2024,1,0)::jsonb#>>'{matched_period,previous_start_date}' IS DISTINCT FROM '2023-12-01'
 OR pg_temp.report(h,a,1,1,0)::jsonb->'matched_period' IS DISTINCT FROM 'null'::jsonb
 OR pg_temp.report(h,a,9999,12,0)::jsonb->'matched_period' IS DISTINCT FROM 'null'::jsonb
 THEN RAISE EXCEPTION 'Calendar or sharing failure'; END IF;
 h:=uuidv7(); l:=uuidv7();
 INSERT INTO pg_temp.shopping_lists VALUES(l,h,a,false);
 INSERT INTO pg_temp.shopping_purchases VALUES
 (uuidv7(),l,900,0,today_kw::timestamp AT TIME ZONE 'Asia/Kuwait');
 IF n > 0 THEN
   INSERT INTO pg_temp.shopping_purchases VALUES
   (uuidv7(),l,123,0,first_kw::timestamp AT TIME ZONE 'Asia/Kuwait');
 END IF;
 r:=pg_temp.report(h,a,extract(year FROM today_kw)::int,extract(month FROM today_kw)::int,0)::jsonb;
 v:=r->'matched_period';
 IF (n=0 AND v IS DISTINCT FROM 'null'::jsonb)
 OR (n>0 AND (v->>'day_count' IS DISTINCT FROM n::text OR v->>'net_fils' IS DISTINCT FROM '123'
 OR r->>'net_fils' IS DISTINCT FROM '1023'))
 THEN RAISE EXCEPTION 'Current day exclusion failed %',r; END IF;
 RAISE NOTICE '015JKL matched period checks passed';
END $$;

DO $$
DECLARE
 h uuid:=uuidv7(); a uuid:=uuidv7(); editor uuid:=uuidv7();
 l uuid:=uuidv7(); p uuid:=uuidv7(); r jsonb; g jsonb;
 d date:=(statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date;
 y int:=extract(year FROM d)::int; m int:=extract(month FROM d)::int;
 last_kw date:=(make_date(y,m,1)+interval '1 month')::date-1;
 n int:=last_kw-d+1;
 target bigint:=400+101*n+n-1;
BEGIN
 INSERT INTO pg_temp.shopping_lists VALUES(l,h,a,false);
 INSERT INTO pg_temp.shopping_purchases VALUES
 (p,l,350,50,d::timestamp AT TIME ZONE 'Asia/Kuwait');
 r:=pg_temp.report(h,a,y,m,target)::jsonb;
 g:=r->'daily_guide';
 IF g IS DISTINCT FROM jsonb_build_object(
   'as_of_date',to_char(d,'YYYY-MM-DD'),'end_date',to_char(last_kw,'YYYY-MM-DD'),
   'days_left',n,'available_fils',(target-400)::text,'per_day_fils','101','remainder_fils',(n-1)::text)
 THEN RAISE EXCEPTION 'Daily allocation failed %',r; END IF;
 IF pg_temp.report(h,editor,y,m,target)::jsonb#>>'{daily_guide,available_fils}' IS DISTINCT FROM target::text
 THEN RAISE EXCEPTION 'Private purchase exposed'; END IF;
 UPDATE pg_temp.shopping_lists SET shared=true WHERE id=l;
 IF pg_temp.report(h,editor,y,m,target)::jsonb->'daily_guide' IS DISTINCT FROM g
 THEN RAISE EXCEPTION 'Shared guide mismatch'; END IF;
 r:=pg_temp.report(h,a,y,m,399)::jsonb;
 IF r IS NULL OR NOT (r @> '{"balance_fils":"-1","status":"OVER","daily_guide":{"available_fils":"0","per_day_fils":"0","remainder_fils":"0"}}')
 OR pg_temp.report(h,a,y,m,400)::jsonb#>>'{daily_guide,per_day_fils}' IS DISTINCT FROM '0'
 THEN RAISE EXCEPTION 'Limit handling failed %',r; END IF;
 INSERT INTO pg_temp.trip_events VALUES
 (p,l,2,'REFUND',300,0,d::timestamp AT TIME ZONE 'Asia/Kuwait');
 IF pg_temp.report(h,a,y,m,400)::jsonb#>>'{daily_guide,available_fils}' IS DISTINCT FROM '100'
 THEN RAISE EXCEPTION 'Refund missing'; END IF;
 g:=pg_temp.report(h,a,y,m,9007199254740991)::jsonb->'daily_guide';
 IF ((g->>'per_day_fils')::numeric*n+(g->>'remainder_fils')::numeric) IS DISTINCT FROM 9007199254740691::numeric
 THEN RAISE EXCEPTION 'Integer precision lost %',g; END IF;
 IF pg_temp.report(h,a,1,1,1)::jsonb->'daily_guide' IS DISTINCT FROM 'null'::jsonb
 OR pg_temp.report(h,a,9999,12,1)::jsonb->'daily_guide' IS DISTINCT FROM 'null'::jsonb
 THEN RAISE EXCEPTION 'Guide outside current month'; END IF;
 RAISE NOTICE '015MNO daily guide checks passed';
END $$;
