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
