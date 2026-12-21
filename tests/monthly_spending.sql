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
