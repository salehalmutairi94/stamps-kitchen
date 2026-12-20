DO $$
DECLARE
 ticket uuid:=current_setting('sk.test_report')::uuid;
 r grocery.price_reports%ROWTYPE; src uuid; listing uuid; second uuid; stale uuid;
 target uuid; food uuid; old_map jsonb; updated jsonb;
BEGIN
 IF current_database()<>'stamps_kitchen_009abc' THEN RAISE EXCEPTION 'Disposable database required'; END IF;
 SELECT * INTO STRICT r FROM grocery.price_reports WHERE id=ticket;
 SELECT source_id,offer_id INTO STRICT src,listing FROM grocery.market_current
 WHERE id=r.snapshot_id AND effective_fils=1100;
 SELECT m.product_id,m.ingredient_id,to_jsonb(m) INTO STRICT target,food,old_map
 FROM grocery.product_mappings m JOIN grocery.offers o ON o.product_id=m.product_id WHERE o.store_sku='A500';
 PERFORM grocery.review_mapping(target,food,old_map,false,'Check package yield');
 IF EXISTS(SELECT FROM grocery.market_matches WHERE product_id=target AND ingredient_id=food)
 THEN RAISE EXCEPTION 'Rejected mapping visible'; END IF;
 BEGIN
 PERFORM grocery.review_mapping(target,food,old_map,true,'Stale decision');
 RAISE EXCEPTION 'Old mapping accepted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 SELECT to_jsonb(m) INTO STRICT updated FROM grocery.product_mappings m WHERE product_id=target AND ingredient_id=food;
 PERFORM grocery.review_mapping(target,food,updated,true,'Pack verified');
 IF NOT EXISTS(SELECT FROM grocery.market_matches WHERE product_id=target AND ingredient_id=food)
 OR (SELECT count(*) FROM grocery.mapping_reviews WHERE product_id=target AND ingredient_id=food)<>2
 THEN RAISE EXCEPTION 'Mapping audit failed'; END IF;
 BEGIN
 PERFORM grocery.resolve_price_report(ticket,true,'No proof');
 RAISE EXCEPTION 'Unverified approval';
 EXCEPTION WHEN check_violation THEN NULL; END;
 BEGIN
 PERFORM grocery.resolve_price_report(ticket,true,'Wrong price',src,clock_timestamp(),974);
 RAISE EXCEPTION 'Price mismatch';
 EXCEPTION WHEN check_violation THEN NULL; END;
 IF grocery.resolve_price_report(ticket,true,'Verified receipt',src,clock_timestamp(),975)<>'APPROVED'
 THEN RAISE EXCEPTION 'Approval failed'; END IF;
 SELECT id INTO STRICT second FROM grocery.market_current WHERE offer_id=listing AND effective_fils=975 AND current_stock='UNKNOWN';
 IF second=r.snapshot_id OR EXISTS(SELECT FROM grocery.planning_offers WHERE offer_id=listing)
 THEN RAISE EXCEPTION 'Incorrect stock or snapshot'; END IF;
 BEGIN
 PERFORM grocery.resolve_price_report(ticket,false,'Duplicate');
 RAISE EXCEPTION 'Second review accepted';
 EXCEPTION WHEN unique_violation THEN NULL; END;
 stale:=grocery.report_price(r.household_id,r.author_id,second,800);
 INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status)
 VALUES(listing,src,'new-after-review',850,clock_timestamp(),'UNKNOWN');
 IF grocery.resolve_price_report(stale,true,'Old receipt',src,clock_timestamp(),800)<>'SUPERSEDED'
 OR NOT EXISTS(SELECT FROM grocery.market_current WHERE offer_id=listing AND effective_fils=850)
 THEN RAISE EXCEPTION 'Newer price lost'; END IF;
 BEGIN
 DELETE FROM grocery.price_decisions WHERE report_id=ticket;
 RAISE EXCEPTION 'Review deleted';
 EXCEPTION WHEN check_violation THEN NULL; END;
END $$;
