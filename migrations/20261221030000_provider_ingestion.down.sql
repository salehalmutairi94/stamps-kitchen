LOCK TABLE grocery.feed_runs,grocery.feed_events IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM grocery.feed_runs) OR EXISTS(SELECT FROM grocery.feed_events)
 THEN RAISE EXCEPTION 'Preserve feed history before rollback'; END IF;
END $$;
DROP VIEW grocery.feed_health;
DROP FUNCTION grocery.submit_feed(uuid,text,jsonb,integer);
DROP FUNCTION grocery.withdraw_feed_source(uuid,text);
DROP FUNCTION grocery.set_feed_enabled(uuid,boolean,text);
DROP TABLE grocery.feed_events,grocery.feed_runs;
