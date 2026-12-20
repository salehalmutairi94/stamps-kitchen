-- Each approved payload has one due time. Never manufacture new observations by replaying old data.
CREATE TABLE grocery.feed_jobs(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 provider_id uuid NOT NULL REFERENCES grocery.providers,
 source_id uuid NOT NULL REFERENCES grocery.market_sources,
 batch_key text NOT NULL CHECK(length(batch_key) BETWEEN 1 AND 128 AND btrim(batch_key)<>''),
 payload jsonb NOT NULL CHECK(octet_length(payload::text)<=1048576),
 scheduled_at timestamptz NOT NULL CHECK(isfinite(scheduled_at)),
 due_at timestamptz NOT NULL CHECK(isfinite(due_at)),
 state text NOT NULL DEFAULT 'QUEUED' CHECK(state IN ('QUEUED','RETRY','IMPORTED','QUARANTINED','FAILED','CANCELLED')),
 tries int NOT NULL DEFAULT 0 CHECK(tries BETWEEN 0 AND 5),
 run_id uuid REFERENCES grocery.feed_runs,
 reason text,
 updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(provider_id,batch_key),
 CHECK((state IN ('IMPORTED','QUARANTINED'))=(run_id IS NOT NULL))
);
CREATE INDEX feed_due ON grocery.feed_jobs(due_at,id) WHERE state IN ('QUEUED','RETRY');
CREATE TABLE grocery.feed_job_attempts(
 job_id uuid NOT NULL REFERENCES grocery.feed_jobs,
 attempt int NOT NULL CHECK(attempt BETWEEN 1 AND 5),
 outcome text NOT NULL, reason text, recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(job_id,attempt)
);

CREATE FUNCTION grocery.schedule_feed(p uuid,k text,body jsonb,at_time timestamptz) RETURNS uuid
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE src uuid; job grocery.feed_jobs%ROWTYPE;
BEGIN
 SELECT s.id INTO src FROM grocery.market_sources s JOIN grocery.providers f ON f.source_id=s.id
 WHERE f.id=p AND f.enabled AND s.permitted
 AND (s.valid_until IS NULL OR s.valid_until>greatest(clock_timestamp(),at_time)) FOR SHARE OF s,f;
 IF src IS NULL THEN RAISE EXCEPTION 'Feed unavailable' USING ERRCODE='42501'; END IF;
 INSERT INTO grocery.feed_jobs(provider_id,source_id,batch_key,payload,scheduled_at,due_at)
 VALUES(p,src,k,body,at_time,at_time) ON CONFLICT(provider_id,batch_key) DO NOTHING;
 SELECT * INTO STRICT job FROM grocery.feed_jobs WHERE provider_id=p AND batch_key=k;
 IF job.source_id<>src OR job.payload<>body OR job.scheduled_at<>at_time THEN
 RAISE EXCEPTION 'Schedule conflict' USING ERRCODE='23505'; END IF;
 RETURN job.id;
END $$;

-- A claim, import and receipt commit together. Disconnects release the row lock.
CREATE FUNCTION grocery.tick_feed() RETURNS uuid
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE j grocery.feed_jobs%ROWTYPE; outcome text; issue text; receipt uuid;
 live boolean; enabled_now boolean; attempt_no int; finished timestamptz;
BEGIN
 SELECT q.* INTO j FROM grocery.feed_jobs q JOIN grocery.providers p ON p.id=q.provider_id
 JOIN grocery.market_sources s ON s.id=q.source_id
 WHERE q.state IN ('QUEUED','RETRY') AND q.due_at<=statement_timestamp()
 AND (p.enabled OR p.source_id<>q.source_id OR NOT s.permitted OR s.valid_until<=statement_timestamp())
 ORDER BY q.due_at,q.id LIMIT 1 FOR UPDATE OF q SKIP LOCKED;
 IF NOT FOUND THEN RETURN NULL; END IF;
 attempt_no:=j.tries+1;
 BEGIN
 SELECT permitted AND (valid_until IS NULL OR valid_until>clock_timestamp()) INTO STRICT live
 FROM grocery.market_sources WHERE id=j.source_id FOR SHARE;
 SELECT enabled, live AND source_id=j.source_id INTO STRICT enabled_now,live
 FROM grocery.providers WHERE id=j.provider_id FOR SHARE;
 IF NOT live THEN
 outcome:='CANCELLED'; issue:='SOURCE_UNAVAILABLE';
 ELSIF NOT enabled_now THEN RETURN NULL;
 ELSE
 receipt:=grocery.submit_feed(j.provider_id,j.batch_key,j.payload);
 SELECT status,reason INTO STRICT outcome,issue FROM grocery.feed_runs WHERE id=receipt;
 END IF;
 EXCEPTION
 WHEN lock_not_available OR deadlock_detected THEN
 receipt:=NULL; issue:=SQLSTATE;
 outcome:=CASE WHEN attempt_no<5 THEN 'RETRY' ELSE 'FAILED' END;
 WHEN unique_violation OR no_data_found THEN
 receipt:=NULL; outcome:='FAILED'; issue:='KEY_CONFLICT';
 WHEN insufficient_privilege THEN
 IF SQLERRM<>'Feed unavailable' THEN RAISE; END IF;
 receipt:=NULL; outcome:='CANCELLED'; issue:='SOURCE_UNAVAILABLE';
 END;
 finished:=clock_timestamp();
 UPDATE grocery.feed_jobs SET tries=attempt_no,state=outcome,run_id=receipt,reason=issue,
 updated_at=finished,due_at=CASE WHEN outcome='RETRY' THEN
 finished+make_interval(secs=>30*(1<<(attempt_no-1))) ELSE due_at END WHERE id=j.id;
 INSERT INTO grocery.feed_job_attempts(job_id,attempt,outcome,reason)
 VALUES(j.id,attempt_no,outcome,issue);
 RETURN j.id;
END $$;

-- Source-wide freshness is separate from provider-specific job activity.
CREATE VIEW grocery.feed_monitor AS
 WITH prices AS (
 SELECT source_id,max(observed_at) AS newest_price,
 count(*) FILTER(WHERE freshness='STALE') AS stale_prices,
 count(*) FILTER(WHERE freshness='AGING') AS aging_prices,
 count(*) FILTER(WHERE current_stock='UNKNOWN') AS unknown_stock
 FROM grocery.market_current GROUP BY source_id
 ), jobs AS (
 SELECT provider_id,count(*) FILTER(WHERE state IN ('QUEUED','RETRY')) AS pending,
 count(*) FILTER(WHERE state='RETRY') AS retrying,
 count(*) FILTER(WHERE state='FAILED') AS failed_jobs,
 min(due_at) FILTER(WHERE state IN ('QUEUED','RETRY')) AS next_due
 FROM grocery.feed_jobs GROUP BY provider_id
 )
 SELECT h.*,coalesce(j.pending,0) AS pending,coalesce(j.retrying,0) AS retrying,
 coalesce(j.failed_jobs,0) AS failed_jobs,j.next_due,p.newest_price,
 coalesce(p.stale_prices,0) AS stale_prices,coalesce(p.aging_prices,0) AS aging_prices,
 coalesce(p.unknown_stock,0) AS unknown_stock,
 CASE WHEN NOT h.source_allowed THEN 'WITHDRAWN_OR_EXPIRED' WHEN NOT h.enabled THEN 'PAUSED'
 WHEN p.newest_price IS NULL THEN 'NO_DATA'
 WHEN p.newest_price<=statement_timestamp()-interval '72 hours' THEN 'STALE'
 WHEN p.stale_prices>0 THEN 'PARTIAL_STALE'
 WHEN p.aging_prices>0 THEN 'AGING' ELSE 'RECENT' END AS price_status
 FROM grocery.feed_health h LEFT JOIN prices p ON p.source_id=h.source_id
 LEFT JOIN jobs j ON j.provider_id=h.provider_id;
REVOKE ALL ON grocery.feed_jobs,grocery.feed_job_attempts,grocery.feed_monitor FROM PUBLIC;
REVOKE ALL ON FUNCTION grocery.schedule_feed(uuid,text,jsonb,timestamptz),grocery.tick_feed() FROM PUBLIC;
