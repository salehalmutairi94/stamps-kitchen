LOCK TABLE grocery.feed_jobs IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM grocery.feed_jobs) THEN RAISE EXCEPTION 'Preserve scheduled feeds and history before rollback'; END IF;
END $$;
DROP VIEW grocery.feed_monitor;
DROP FUNCTION grocery.tick_feed(),grocery.schedule_feed(uuid,text,jsonb,timestamptz);
DROP TABLE grocery.feed_job_attempts,grocery.feed_jobs;
