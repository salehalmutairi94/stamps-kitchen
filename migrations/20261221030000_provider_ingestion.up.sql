-- Operator-only entry points. All operations run with the caller's privileges.
CREATE TABLE grocery.feed_runs(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 provider_id uuid NOT NULL REFERENCES grocery.providers,
 source_id uuid NOT NULL REFERENCES grocery.market_sources,
 batch_key text NOT NULL CHECK(length(batch_key) BETWEEN 1 AND 128 AND btrim(batch_key)<>''),
 payload jsonb NOT NULL CHECK(octet_length(payload::text)<=1048576),
 status text NOT NULL DEFAULT 'QUARANTINED' CHECK(status IN ('QUARANTINED','IMPORTED')),
 attempts integer NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 5),
 reason text,
 batch_id uuid UNIQUE REFERENCES grocery.import_batches,
 updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(provider_id,batch_key),
 CHECK((status='IMPORTED')=(batch_id IS NOT NULL))
);
CREATE INDEX feed_review ON grocery.feed_runs(provider_id,status,updated_at DESC);
CREATE TABLE grocery.feed_events(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 run_id uuid REFERENCES grocery.feed_runs,
 source_id uuid NOT NULL REFERENCES grocery.market_sources,
 provider_id uuid REFERENCES grocery.providers,
 action text NOT NULL CHECK(action IN ('IMPORTED','QUARANTINED','ENABLED','DISABLED','WITHDRAWN')),
 detail text CHECK(length(detail) BETWEEN 1 AND 256),
 operator_name text NOT NULL DEFAULT session_user,
 happened_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX feed_events_run ON grocery.feed_events(run_id,happened_at);

CREATE FUNCTION grocery.set_feed_enabled(p uuid, flag boolean, note text) RETURNS void
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE src uuid;
BEGIN
 IF flag IS NULL OR note IS NULL OR btrim(note)='' THEN RAISE EXCEPTION 'Decision required' USING ERRCODE='22023'; END IF;
 SELECT s.id INTO STRICT src FROM grocery.market_sources s JOIN grocery.providers f ON f.source_id=s.id
 WHERE f.id=p AND (NOT flag OR (s.permitted AND (s.valid_until IS NULL OR s.valid_until>clock_timestamp())))
 FOR SHARE OF s;
 IF flag AND NOT EXISTS(SELECT FROM grocery.provider_stores ps JOIN grocery.market_stores st ON st.id=ps.store_id
 WHERE ps.provider_id=p) THEN RAISE EXCEPTION 'Active branch required' USING ERRCODE='23514'; END IF;
 UPDATE grocery.providers SET enabled=flag WHERE id=p AND source_id=src AND enabled<>flag;
 IF FOUND THEN
 INSERT INTO grocery.feed_events(source_id,provider_id,action,detail)
 VALUES(src,p,CASE WHEN flag THEN 'ENABLED' ELSE 'DISABLED' END,note);
 END IF;
END $$;

CREATE FUNCTION grocery.withdraw_feed_source(src uuid,note text) RETURNS void
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 IF note IS NULL OR btrim(note)='' THEN RAISE EXCEPTION 'Reason required' USING ERRCODE='22023'; END IF;
 PERFORM 1 FROM grocery.market_sources WHERE id=src FOR UPDATE;
 IF NOT FOUND THEN RAISE EXCEPTION 'Unknown source' USING ERRCODE='22023'; END IF;
 UPDATE grocery.market_sources SET permitted=false WHERE id=src AND permitted;
 IF FOUND THEN
 INSERT INTO grocery.feed_events(source_id,action,detail) VALUES(src,'WITHDRAWN',note);
 END IF;
 UPDATE grocery.providers SET enabled=false WHERE source_id=src AND enabled;
END $$;

-- A retry must name the attempt number seen by the operator.
CREATE FUNCTION grocery.submit_feed(p uuid,k text,body jsonb,expected integer DEFAULT 0) RETURNS uuid
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE src uuid; item grocery.feed_runs%ROWTYPE; receipt uuid; issue text;
BEGIN
 IF body IS NULL OR octet_length(body::text)>1048576 OR expected IS NULL OR expected<0
 OR k IS NULL OR btrim(k)='' OR length(k)>128 THEN
 RAISE EXCEPTION 'Invalid feed envelope' USING ERRCODE='22023'; END IF;
 SELECT s.id INTO src FROM grocery.market_sources s JOIN grocery.providers f ON f.source_id=s.id
 WHERE f.id=p AND s.permitted AND (s.valid_until IS NULL OR s.valid_until>clock_timestamp()) FOR SHARE OF s;
 IF src IS NULL OR NOT EXISTS(SELECT FROM grocery.providers WHERE id=p AND source_id=src AND enabled FOR SHARE)
 THEN RAISE EXCEPTION 'Feed unavailable' USING ERRCODE='42501'; END IF;
 IF expected=0 THEN
 INSERT INTO grocery.feed_runs(provider_id,source_id,batch_key,payload) VALUES(p,src,k,body)
 ON CONFLICT(provider_id,batch_key) DO NOTHING;
 END IF;
 SELECT * INTO STRICT item FROM grocery.feed_runs WHERE provider_id=p AND batch_key=k FOR UPDATE;
 IF item.source_id<>src OR item.payload<>body THEN
 RAISE EXCEPTION 'Batch key conflict' USING ERRCODE='23505'; END IF;
 IF item.attempts<>expected OR item.status='IMPORTED' OR item.attempts>=5 THEN RETURN item.id; END IF;
 BEGIN
 receipt:=grocery.import_prices(p,k,body);
 EXCEPTION
 WHEN unique_violation THEN issue:='DUPLICATE';
 WHEN data_exception THEN issue:='INVALID_VALUE';
 WHEN check_violation OR not_null_violation THEN issue:='INVALID_ROW_OR_SCOPE';
 END;
 UPDATE grocery.feed_runs SET attempts=attempts+1,updated_at=clock_timestamp(),batch_id=receipt,
 status=CASE WHEN issue IS NULL THEN 'IMPORTED' ELSE 'QUARANTINED' END,reason=issue WHERE id=item.id;
 INSERT INTO grocery.feed_events(run_id,source_id,provider_id,action,detail)
 SELECT id,source_id,provider_id,status,reason FROM grocery.feed_runs WHERE id=item.id;
 RETURN item.id;
END $$;

CREATE VIEW grocery.feed_health AS
 SELECT p.id AS provider_id,p.code,p.source_id,p.enabled,
 (s.permitted AND (s.valid_until IS NULL OR s.valid_until>statement_timestamp())) AS source_allowed,
 count(r.id) FILTER(WHERE r.status='IMPORTED') AS imported,
 count(r.id) FILTER(WHERE r.status='QUARANTINED') AS quarantined,
 count(r.id) FILTER(WHERE r.status='QUARANTINED' AND r.attempts>=5) AS exhausted,
 max(r.updated_at) AS last_attempt,max(r.updated_at) FILTER(WHERE r.status='IMPORTED') AS last_success
 FROM grocery.providers p JOIN grocery.market_sources s ON s.id=p.source_id
 LEFT JOIN grocery.feed_runs r ON r.provider_id=p.id GROUP BY p.id,s.id;
REVOKE ALL ON grocery.feed_runs,grocery.feed_events,grocery.feed_health FROM PUBLIC;
REVOKE ALL ON FUNCTION grocery.submit_feed(uuid,text,jsonb,integer),
 grocery.withdraw_feed_source(uuid,text),grocery.set_feed_enabled(uuid,boolean,text) FROM PUBLIC;
