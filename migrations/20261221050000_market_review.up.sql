-- Decisions retain the exact mapping inspected by the operator.
CREATE TABLE grocery.mapping_reviews(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 product_id uuid NOT NULL, ingredient_id uuid NOT NULL,
 prior_mapping jsonb NOT NULL, approved boolean NOT NULL,
 evidence text NOT NULL CHECK(length(btrim(evidence)) BETWEEN 1 AND 300),
 reviewer text NOT NULL DEFAULT session_user,
 decided_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX mapping_review_history ON grocery.mapping_reviews(product_id,ingredient_id,id DESC);
CREATE FUNCTION grocery.review_mapping(product uuid,ingredient uuid,expected jsonb,approve boolean,note text)
RETURNS uuid LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE prior jsonb; decision uuid;
BEGIN
 SELECT to_jsonb(m) INTO STRICT prior FROM grocery.product_mappings m
 WHERE product_id=product AND ingredient_id=ingredient FOR UPDATE;
 IF expected IS DISTINCT FROM prior THEN RAISE EXCEPTION 'Mapping changed' USING ERRCODE='23514'; END IF;
 UPDATE grocery.product_mappings SET reviewed=approve WHERE product_id=product AND ingredient_id=ingredient;
 IF approve AND NOT EXISTS(SELECT FROM grocery.market_matches WHERE product_id=product AND ingredient_id=ingredient)
 THEN RAISE EXCEPTION 'Ineligible mapping' USING ERRCODE='23514'; END IF;
 INSERT INTO grocery.mapping_reviews(product_id,ingredient_id,prior_mapping,approved,evidence)
 VALUES(product,ingredient,prior,approve,note) RETURNING id INTO decision;
 RETURN decision;
END $$;

CREATE TABLE grocery.price_reports(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 household_id uuid NOT NULL REFERENCES household.households(id),
 author_id uuid NOT NULL REFERENCES identity.accounts(id),
 snapshot_id uuid NOT NULL REFERENCES grocery.price_snapshots(id),
 expected_fils grocery.fils NOT NULL, reported_fils grocery.fils NOT NULL,
 submitted_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 CHECK(expected_fils<>reported_fils), UNIQUE(household_id,author_id,snapshot_id)
);
CREATE INDEX reports_by_author ON grocery.price_reports(household_id,author_id,id DESC);
CREATE INDEX reports_by_snapshot ON grocery.price_reports(snapshot_id);
CREATE TABLE grocery.price_decisions(
 report_id uuid PRIMARY KEY REFERENCES grocery.price_reports,
 outcome text NOT NULL CHECK(outcome IN ('APPROVED','REJECTED','SUPERSEDED')),
 replacement_id uuid UNIQUE REFERENCES grocery.price_snapshots,
 evidence text NOT NULL CHECK(length(btrim(evidence)) BETWEEN 1 AND 300),
 reviewer text NOT NULL DEFAULT session_user,
 decided_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 CHECK((outcome='APPROVED')=(replacement_id IS NOT NULL))
);
CREATE FUNCTION grocery.reject_review_change() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 RAISE EXCEPTION 'Market review history is immutable' USING ERRCODE='23514';
END $$;
CREATE TRIGGER immutable_mapping_review BEFORE UPDATE OR DELETE ON grocery.mapping_reviews
 FOR EACH ROW EXECUTE FUNCTION grocery.reject_review_change();
CREATE TRIGGER immutable_price_report BEFORE UPDATE OR DELETE ON grocery.price_reports
 FOR EACH ROW EXECUTE FUNCTION grocery.reject_review_change();
CREATE TRIGGER immutable_price_decision BEFORE UPDATE OR DELETE ON grocery.price_decisions
 FOR EACH ROW EXECUTE FUNCTION grocery.reject_review_change();

-- Reuse the authorized household lock taken by the HTTP handler.
CREATE FUNCTION grocery.report_price(h uuid,actor uuid,snap uuid,amount bigint)
RETURNS uuid LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE prior grocery.price_reports%ROWTYPE; ticket uuid;
BEGIN
 SELECT * INTO prior FROM grocery.price_reports WHERE household_id=h AND author_id=actor AND snapshot_id=snap;
 IF FOUND THEN
 IF prior.reported_fils<>amount THEN RAISE EXCEPTION 'Report conflict' USING ERRCODE='23505'; END IF;
 RETURN prior.id;
 END IF;
 INSERT INTO grocery.price_reports(household_id,author_id,snapshot_id,expected_fils,reported_fils)
 SELECT h,actor,id,effective_fils,amount FROM grocery.market_current
 WHERE id=snap AND effective_fils<>amount RETURNING id INTO ticket;
 IF ticket IS NULL THEN RAISE EXCEPTION 'Refresh observation' USING ERRCODE='23514'; END IF;
 RETURN ticket;
END $$;

-- Require a separate verified observation. A customer price never asserts stock.
CREATE FUNCTION grocery.resolve_price_report(ticket uuid,approve boolean,note text,
 verified_source uuid DEFAULT NULL,verified_at timestamptz DEFAULT NULL,verified_fils bigint DEFAULT NULL)
RETURNS text LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE r grocery.price_reports%ROWTYPE; listing uuid; replacement uuid; result text; original uuid;
BEGIN
 SELECT * INTO STRICT r FROM grocery.price_reports WHERE id=ticket FOR UPDATE;
 IF EXISTS(SELECT FROM grocery.price_decisions WHERE report_id=ticket) THEN
 RAISE EXCEPTION 'Already reviewed' USING ERRCODE='23505'; END IF;
 IF approve IS NULL THEN RAISE EXCEPTION 'Decision required' USING ERRCODE='22023'; END IF;
 result:='REJECTED';
 IF approve THEN
 SELECT offer_id,source_id INTO STRICT listing,original FROM grocery.price_snapshots WHERE id=r.snapshot_id;
 PERFORM 1 FROM grocery.market_sources WHERE id IN (original,verified_source) ORDER BY id FOR SHARE;
 PERFORM 1 FROM grocery.offers WHERE id=listing FOR UPDATE;
 IF NOT EXISTS(SELECT FROM grocery.market_current c JOIN grocery.market_sources s ON c.source_id=s.id
 WHERE c.id=r.snapshot_id AND c.effective_fils=r.expected_fils
 AND (s.valid_until IS NULL OR s.valid_until>clock_timestamp())) THEN
 result:='SUPERSEDED';
 ELSE
 IF verified_fils IS DISTINCT FROM r.reported_fils OR verified_at IS NULL OR NOT isfinite(verified_at)
 OR verified_at<=r.submitted_at OR verified_at>clock_timestamp() OR verified_at<=clock_timestamp()-interval '24 hours'
 OR NOT EXISTS(SELECT FROM grocery.market_sources WHERE id=verified_source AND permitted
 AND (valid_until IS NULL OR valid_until>clock_timestamp())) THEN
 RAISE EXCEPTION 'Fresh independent verification required' USING ERRCODE='23514'; END IF;
 INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status)
 VALUES(listing,verified_source,'review-'||ticket::text,verified_fils,verified_at,'UNKNOWN')
 RETURNING id INTO replacement;
 result:='APPROVED';
 END IF;
 END IF;
 INSERT INTO grocery.price_decisions(report_id,outcome,replacement_id,evidence)
 VALUES(ticket,result,replacement,note);
 RETURN result;
END $$;
REVOKE ALL ON grocery.mapping_reviews,grocery.price_reports,grocery.price_decisions FROM PUBLIC;
REVOKE ALL ON FUNCTION grocery.reject_review_change(),grocery.review_mapping(uuid,uuid,jsonb,boolean,text),
 grocery.report_price(uuid,uuid,uuid,bigint),
 grocery.resolve_price_report(uuid,boolean,text,uuid,timestamptz,bigint) FROM PUBLIC;
