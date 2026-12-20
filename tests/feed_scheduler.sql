BEGIN;
DO $$
BEGIN
 IF current_database()<>'stamps_kitchen_009abc' THEN RAISE EXCEPTION 'Disposable clone required'; END IF;
END $$;
-- Trigger a transient database failure without waiting for timers.
CREATE FUNCTION pg_temp.simulate_busy_feed() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
 IF NEW.batch_key LIKE 'busy-%' AND current_setting('sk.simulate_busy',true)='yes' THEN
 RAISE EXCEPTION 'Fixture lock timeout' USING ERRCODE='55P03';
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER simulate_busy BEFORE INSERT ON grocery.feed_runs
 FOR EACH ROW EXECUTE FUNCTION pg_temp.simulate_busy_feed();
DO $$
DECLARE
 pid uuid; src uuid; listing uuid; body jsonb; j uuid; later uuid; broken uuid;
 due timestamptz:=statement_timestamp()-interval '1 second';
BEGIN
 SELECT id,source_id INTO STRICT pid,src FROM grocery.providers WHERE code='DEMO';
 SELECT id INTO STRICT listing FROM grocery.offers WHERE store_sku='A4';
 body:=jsonb_build_array(jsonb_build_object('offer_id',listing,'external_ref','schedule-1',
 'price_fils',920,'observed_at',due-interval '10 seconds','stock_status','IN_STOCK'));
 later:=grocery.schedule_feed(pid,'later',body,due+interval '1 hour');
 IF grocery.tick_feed() IS NOT NULL THEN RAISE EXCEPTION 'Ran early'; END IF;
 j:=grocery.schedule_feed(pid,'busy-success',body,due);
 IF grocery.schedule_feed(pid,'busy-success',body,due)<>j THEN RAISE EXCEPTION 'Duplicate job'; END IF;
 BEGIN
 PERFORM grocery.schedule_feed(pid,'busy-success',body,due+interval '1 minute');
 RAISE EXCEPTION 'Schedule mutated';
 EXCEPTION WHEN unique_violation THEN NULL; END;
 PERFORM grocery.set_feed_enabled(pid,false,'Pause');
 IF grocery.tick_feed() IS NOT NULL THEN RAISE EXCEPTION 'Pause ignored'; END IF;
 PERFORM grocery.set_feed_enabled(pid,true,'Resume');
 PERFORM set_config('sk.simulate_busy','yes',true);
 IF grocery.tick_feed() IS DISTINCT FROM j THEN RAISE EXCEPTION 'Missing attempt'; END IF;
 IF NOT EXISTS(SELECT FROM grocery.feed_jobs WHERE id=j AND state='RETRY' AND due_at-updated_at=interval '30 seconds')
 OR grocery.tick_feed() IS NOT NULL THEN RAISE EXCEPTION 'Invalid retry time'; END IF;
 PERFORM set_config('sk.simulate_busy','no',true);
 UPDATE grocery.feed_jobs SET due_at=due WHERE id=j;
 BEGIN
 PERFORM grocery.tick_feed();
 IF NOT EXISTS(SELECT FROM grocery.feed_jobs WHERE id=j AND state='IMPORTED') THEN RAISE EXCEPTION 'Missing import'; END IF;
 RAISE EXCEPTION 'Simulated disconnect' USING ERRCODE='P9901';
 EXCEPTION WHEN SQLSTATE 'P9901' THEN NULL; END;
 IF EXISTS(SELECT FROM grocery.price_snapshots WHERE external_ref='schedule-1') THEN RAISE EXCEPTION 'Partial import'; END IF;
 PERFORM grocery.tick_feed();
 IF NOT EXISTS(SELECT FROM grocery.feed_jobs WHERE id=j AND state='IMPORTED' AND tries=2)
 OR (SELECT count(*) FROM grocery.price_snapshots WHERE external_ref='schedule-1')<>1
 THEN RAISE EXCEPTION 'Recovery failed'; END IF;
 broken:=grocery.schedule_feed(pid,'invalid',jsonb_build_array('{}'::jsonb),due);
 PERFORM grocery.tick_feed();
 IF NOT EXISTS(SELECT FROM grocery.feed_jobs WHERE id=broken AND state='QUARANTINED' AND tries=1)
 THEN RAISE EXCEPTION 'Invalid data retried'; END IF;
 PERFORM set_config('sk.simulate_busy','yes',true);
 j:=grocery.schedule_feed(pid,'busy-exhaust',body,due);
 FOR n IN 1..5 LOOP
 UPDATE grocery.feed_jobs SET due_at=due WHERE id=j;
 PERFORM grocery.tick_feed();
 IF n<5 AND NOT EXISTS(SELECT FROM grocery.feed_jobs WHERE id=j AND state='RETRY'
 AND due_at-updated_at=make_interval(secs=>30*(1<<(n-1)))) THEN RAISE EXCEPTION 'Backoff failed'; END IF;
 END LOOP;
 IF NOT EXISTS(SELECT FROM grocery.feed_monitor WHERE provider_id=pid AND pending=1 AND failed_jobs=1)
 OR (SELECT count(*) FROM grocery.feed_job_attempts WHERE job_id=j)<>5 THEN RAISE EXCEPTION 'Retry limit failed'; END IF;
 -- An older observation cannot replace the latest one.
 INSERT INTO grocery.market_sources(code,evidence,permitted) VALUES('OLD013','Synthetic',true) RETURNING id INTO src;
 INSERT INTO grocery.providers(code,source_id,enabled) VALUES('OLD013',src,true);
 INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status)
 SELECT id,src,'stale-013',800,due-interval '4 days','UNKNOWN' FROM grocery.offers WHERE store_sku='B4';
 IF NOT EXISTS(SELECT FROM grocery.feed_monitor WHERE source_id=src AND price_status='NO_DATA')
 THEN RAISE EXCEPTION 'Superseded price counted'; END IF;
 WITH branch AS (
 INSERT INTO grocery.stores(retailer_id,external_code,name_ar,name_en,area_ar,area_en,store_type)
 SELECT retailer_id,'SCHED013','اختبار','Test','اختبار','Test','BRANCH' FROM grocery.stores LIMIT 1 RETURNING id
 )
 INSERT INTO grocery.offers(store_id,product_id,store_sku)
 SELECT branch.id,o.product_id,'STALE013' FROM branch CROSS JOIN grocery.offers o WHERE o.id=listing
 RETURNING id INTO listing;
 INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status)
 VALUES(listing,src,'old-current',800,due-interval '4 days','UNKNOWN');
 IF NOT EXISTS(SELECT FROM grocery.feed_monitor WHERE source_id=src AND price_status='STALE' AND stale_prices=1)
 THEN RAISE EXCEPTION 'Stale price missed'; END IF;
 SELECT source_id INTO src FROM grocery.providers WHERE id=pid;
 PERFORM grocery.withdraw_feed_source(src,'End permission');
 UPDATE grocery.feed_jobs SET due_at=due WHERE id=later;
 PERFORM grocery.tick_feed();
 IF NOT EXISTS(SELECT FROM grocery.feed_jobs WHERE id=later AND state='CANCELLED')
 OR NOT EXISTS(SELECT FROM grocery.feed_monitor WHERE provider_id=pid AND price_status='WITHDRAWN_OR_EXPIRED')
 THEN RAISE EXCEPTION 'Withdrawal failed'; END IF;
END $$;
ROLLBACK;
