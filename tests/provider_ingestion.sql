BEGIN;
DO $$
DECLARE
 src uuid; pid uuid; a uuid; b uuid; branch uuid; data jsonb; bad jsonb; run uuid; rejected uuid;
 t timestamptz:=statement_timestamp()-interval '10 seconds';
BEGIN
 IF current_database()<>'stamps_kitchen_009abc' THEN RAISE EXCEPTION 'Disposable market required'; END IF;
 SELECT source_id,id INTO STRICT src,pid FROM grocery.providers WHERE code='DEMO';
 SELECT id INTO STRICT a FROM grocery.offers WHERE store_sku='A4';
 SELECT id,store_id INTO STRICT b,branch FROM grocery.offers WHERE store_sku='B4';
 data:=jsonb_build_array(
 jsonb_build_object('offer_id',a,'price_fils',950,'external_ref','review-a','observed_at',t,'stock_status','IN_STOCK'),
 jsonb_build_object('offer_id',b,'price_fils',750,'external_ref','review-b','observed_at',t,'stock_status','IN_STOCK'));
 PERFORM grocery.set_feed_enabled(pid,false,'Pause for review');
 BEGIN
 PERFORM grocery.submit_feed(pid,'scope',data);
 RAISE EXCEPTION 'Disabled provider accepted';
 EXCEPTION WHEN insufficient_privilege THEN NULL; END;
 PERFORM grocery.set_feed_enabled(pid,true,'Approved');
 DELETE FROM grocery.provider_stores WHERE provider_id=pid AND store_id=branch;
 run:=grocery.submit_feed(pid,'scope',data);
 IF grocery.submit_feed(pid,'scope',data)<>run OR NOT EXISTS(
 SELECT FROM grocery.feed_runs WHERE id=run AND attempts=1 AND status='QUARANTINED')
 OR EXISTS(SELECT FROM grocery.price_snapshots WHERE external_ref='review-a')
 THEN RAISE EXCEPTION 'Atomic rejection or replay failed'; END IF;
 INSERT INTO grocery.provider_stores VALUES(pid,branch);
 PERFORM grocery.submit_feed(pid,'scope',data,1);
 PERFORM grocery.submit_feed(pid,'scope',data,1);
 IF NOT EXISTS(SELECT FROM grocery.feed_runs WHERE id=run AND status='IMPORTED' AND attempts=2)
 OR (SELECT count(*) FROM grocery.price_snapshots WHERE external_ref IN ('review-a','review-b'))<>2
 THEN RAISE EXCEPTION 'Retry failed'; END IF;
 bad:=jsonb_set(data,'{0,price_fils}','1.5');
 BEGIN
 PERFORM grocery.submit_feed(pid,'scope',bad);
 RAISE EXCEPTION 'Changed batch accepted';
 EXCEPTION WHEN unique_violation THEN NULL; END;
 bad:=jsonb_set(bad,'{0,external_ref}','"review-invalid"');
 bad:=jsonb_set(bad,'{0,observed_at}',to_jsonb(t-interval '1 second'));
 rejected:=grocery.submit_feed(pid,'fractional',bad);
 FOR n IN 1..6 LOOP PERFORM grocery.submit_feed(pid,'fractional',bad,n); END LOOP;
 IF NOT EXISTS(SELECT FROM grocery.feed_health WHERE provider_id=pid AND imported=1 AND quarantined=1 AND exhausted=1)
 OR (SELECT count(*) FROM grocery.feed_events WHERE run_id=rejected)<>5
 OR EXISTS(SELECT FROM grocery.price_snapshots WHERE external_ref='review-invalid')
 THEN RAISE EXCEPTION 'Quarantine monitoring failed'; END IF;
 PERFORM grocery.withdraw_feed_source(src,'Fixture permission withdrawn');
 PERFORM grocery.withdraw_feed_source(src,'Fixture permission withdrawn');
 IF EXISTS(SELECT FROM grocery.market_current WHERE source_id=src)
 OR EXISTS(SELECT FROM grocery.current_terms WHERE source_id=src)
 OR EXISTS(SELECT FROM grocery.providers WHERE source_id=src AND enabled)
 OR (SELECT count(*) FROM grocery.feed_events WHERE source_id=src AND action='WITHDRAWN')<>1
 THEN RAISE EXCEPTION 'Withdrawal failed'; END IF;
 BEGIN
 PERFORM grocery.submit_feed(pid,'scope',data);
 RAISE EXCEPTION 'Withdrawn replay permitted';
 EXCEPTION WHEN insufficient_privilege THEN NULL; END;
 RAISE NOTICE '013DEF ingestion checks passed';
END $$;
ROLLBACK;
