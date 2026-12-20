LOCK TABLE grocery.mapping_reviews,grocery.price_reports,grocery.price_decisions IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM grocery.mapping_reviews) OR EXISTS(SELECT FROM grocery.price_reports)
 THEN RAISE EXCEPTION 'Preserve market review history before rollback'; END IF;
END $$;
DROP FUNCTION grocery.resolve_price_report(uuid,boolean,text,uuid,timestamptz,bigint),
 grocery.report_price(uuid,uuid,uuid,bigint),grocery.review_mapping(uuid,uuid,jsonb,boolean,text);
DROP TABLE grocery.price_decisions,grocery.price_reports,grocery.mapping_reviews;
DROP FUNCTION grocery.reject_review_change();
