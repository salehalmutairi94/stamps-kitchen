DO $$
DECLARE
 src uuid; pid uuid; listing uuid; job uuid; payload jsonb;
BEGIN
 IF current_database()<>'stamps_kitchen_009abc' THEN RAISE EXCEPTION 'Disposable market required'; END IF;
 SELECT id,source_id INTO STRICT pid,src FROM grocery.providers WHERE code='LIFECYCLE013';
 SELECT id INTO STRICT listing FROM grocery.offers WHERE store_sku='REVIEW013';
 IF NOT EXISTS(SELECT FROM grocery.market_current c JOIN grocery.price_decisions d ON d.replacement_id=c.id
 WHERE c.offer_id=listing AND d.outcome='APPROVED' AND c.effective_fils=875 AND c.current_stock='UNKNOWN')
 THEN RAISE EXCEPTION 'Invalid correction provenance'; END IF;
 payload:=jsonb_build_array(jsonb_build_object('offer_id',listing,'external_ref','confirm013',
 'price_fils',875,'stock_status','IN_STOCK','observed_at',clock_timestamp()));
 job:=grocery.schedule_feed(pid,'confirm013',payload,statement_timestamp());
 IF grocery.tick_feed() IS DISTINCT FROM job THEN RAISE EXCEPTION 'Confirmation missing'; END IF;
 IF NOT EXISTS(SELECT FROM grocery.feed_monitor WHERE provider_id=pid AND imported=2 AND pending=0
 AND price_status='RECENT' AND unknown_stock=0) THEN RAISE EXCEPTION 'Monitor inconsistent'; END IF;
 IF (SELECT count(*) FROM grocery.price_snapshots WHERE source_id=src AND offer_id=listing)<>3
 THEN RAISE EXCEPTION 'History lost or duplicated'; END IF;
END $$;
