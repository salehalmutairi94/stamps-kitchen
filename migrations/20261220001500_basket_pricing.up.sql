CREATE TABLE grocery.providers(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 code text UNIQUE NOT NULL CHECK(code ~ '^[A-Z][A-Z0-9_]{1,63}$'),
 source_id uuid NOT NULL REFERENCES grocery.market_sources,
 enabled boolean NOT NULL DEFAULT false
);
CREATE TABLE grocery.provider_stores(
 provider_id uuid NOT NULL REFERENCES grocery.providers,
 store_id uuid NOT NULL REFERENCES grocery.stores,
 PRIMARY KEY(provider_id,store_id)
);
CREATE TABLE grocery.import_batches(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 provider_id uuid NOT NULL REFERENCES grocery.providers,
 source_id uuid NOT NULL REFERENCES grocery.market_sources,
 batch_key text NOT NULL CHECK(length(btrim(batch_key)) BETWEEN 1 AND 128),
 payload jsonb NOT NULL,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(provider_id,batch_key)
);
ALTER TABLE grocery.price_snapshots ADD COLUMN batch_id uuid REFERENCES grocery.import_batches;
CREATE INDEX snapshots_batch ON grocery.price_snapshots(batch_id) WHERE batch_id IS NOT NULL;
CREATE FUNCTION grocery.import_prices(provider uuid,k text,rows_in jsonb) RETURNS uuid
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE src uuid; batch uuid; previous jsonb; r jsonb; obs timestamptz; listing uuid;
BEGIN
 SELECT s.id INTO src FROM grocery.providers p JOIN grocery.market_sources s ON s.id=p.source_id
 WHERE p.id=provider AND p.enabled AND s.permitted AND (s.valid_until IS NULL OR s.valid_until>clock_timestamp()) FOR SHARE;
 IF src IS NULL OR rows_in IS NULL OR jsonb_typeof(rows_in)<>'array' THEN
 RAISE EXCEPTION 'Unauthorized provider or invalid payload' USING ERRCODE='23514'; END IF;
 IF jsonb_array_length(rows_in) NOT BETWEEN 1 AND 500 OR octet_length(rows_in::text)>1048576 THEN
 RAISE EXCEPTION 'Invalid batch size' USING ERRCODE='23514'; END IF;
 INSERT INTO grocery.import_batches(provider_id,source_id,batch_key,payload) VALUES(provider,src,k,rows_in)
 ON CONFLICT(provider_id,batch_key) DO NOTHING RETURNING id INTO batch;
 IF batch IS NULL THEN
 SELECT id,payload INTO STRICT batch,previous FROM grocery.import_batches
 WHERE provider_id=provider AND batch_key=k AND source_id=src;
 IF previous<>rows_in THEN RAISE EXCEPTION 'Conflicting batch key' USING ERRCODE='23505'; END IF;
 RETURN batch;
 END IF;
 FOR r IN SELECT value FROM jsonb_array_elements(rows_in) LOOP
 IF jsonb_typeof(r)<>'object' OR r-ARRAY['offer_id','external_ref','price_fils','observed_at','stock_status']<>'{}'::jsonb
 OR jsonb_typeof(r->'offer_id') IS DISTINCT FROM 'string'
 OR jsonb_typeof(r->'external_ref') IS DISTINCT FROM 'string' OR length(r->>'external_ref')>128
 OR jsonb_typeof(r->'price_fils') IS DISTINCT FROM 'number'
 OR jsonb_typeof(r->'stock_status') IS DISTINCT FROM 'string'
 OR jsonb_typeof(r->'observed_at') IS DISTINCT FROM 'string'
 OR r->>'observed_at' !~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}([.][0-9]{1,6})?(Z|[+-][0-9]{2}:[0-9]{2})$'
 THEN RAISE EXCEPTION 'Invalid price row' USING ERRCODE='23514'; END IF;
 obs:=(r->>'observed_at')::timestamptz;
 SELECT o.id INTO listing FROM grocery.offers o JOIN grocery.provider_stores ps ON ps.store_id=o.store_id
 JOIN grocery.market_stores s ON s.id=o.store_id
 WHERE o.active AND o.id=(r->>'offer_id')::uuid AND ps.provider_id=provider FOR SHARE OF o,ps;
 IF listing IS NULL THEN RAISE EXCEPTION 'Offer outside provider scope' USING ERRCODE='23514'; END IF;
 INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status,stock_observed_at,batch_id)
 VALUES(listing,src,r->>'external_ref',(r->>'price_fils')::numeric,obs,r->>'stock_status',obs,batch);
 END LOOP;
 RETURN batch;
END $$;
CREATE TABLE grocery.delivery_terms(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 store_id uuid NOT NULL REFERENCES grocery.stores,
 source_id uuid NOT NULL REFERENCES grocery.market_sources,
 minimum_fils grocery.fils NOT NULL,
 fee_fils grocery.fils NOT NULL,
 waive_at_fils grocery.fils,
 starts_at timestamptz NOT NULL,
 ends_at timestamptz NOT NULL,
 CHECK(isfinite(starts_at) AND isfinite(ends_at) AND starts_at<ends_at),
 UNIQUE(store_id,starts_at)
);
CREATE VIEW grocery.current_terms AS
 SELECT t.* FROM grocery.delivery_terms t JOIN grocery.market_sources s ON s.id=t.source_id
 WHERE s.permitted AND (s.valid_until IS NULL OR s.valid_until>statement_timestamp())
 AND t.ends_at>statement_timestamp() AND t.id=(SELECT id FROM grocery.delivery_terms d
 WHERE d.store_id=t.store_id AND d.starts_at<=statement_timestamp() ORDER BY d.starts_at DESC LIMIT 1);
CREATE TABLE household.store_settings(
 household_id uuid PRIMARY KEY REFERENCES household.households,
 revision bigint NOT NULL CHECK(revision>0)
);
CREATE TABLE household.preferred_stores(
 household_id uuid NOT NULL REFERENCES household.store_settings,
 store_id uuid NOT NULL REFERENCES grocery.stores,
 PRIMARY KEY(household_id,store_id)
);
REVOKE ALL ON grocery.providers,grocery.provider_stores,grocery.import_batches,grocery.delivery_terms,
 grocery.current_terms,household.store_settings,household.preferred_stores FROM PUBLIC;
REVOKE ALL ON FUNCTION grocery.import_prices(uuid,text,jsonb) FROM PUBLIC;
