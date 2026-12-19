BEGIN;
DO $$
DECLARE dry uuid; g uuid; p uuid; src uuid; listing uuid; best numeric; n numeric;
BEGIN
 SELECT id INTO STRICT dry FROM food.ingredients WHERE code='LENTILS_DRY';
 SELECT id INTO STRICT g FROM food.units WHERE code='G';
 SELECT id INTO STRICT src FROM grocery.market_sources WHERE code='TEST';
 SELECT id INTO STRICT listing FROM grocery.offers WHERE store_sku='A500';
 SELECT id INTO STRICT p FROM grocery.products WHERE name_en='Tissues 4 packs';
 IF (SELECT count(*) FROM grocery.market_current)<>5 OR (SELECT count(*) FROM grocery.market_history)<>7
 OR (SELECT count(*) FROM grocery.planning_offers)<>2 OR (SELECT count(*) FROM grocery.market_matches)<>2
 THEN RAISE EXCEPTION 'Wrong market eligibility'; END IF;
 IF (SELECT effective_fils FROM grocery.market_current WHERE external_ref='b1') IS DISTINCT FROM 780
 OR (SELECT historical_fils FROM grocery.market_history WHERE external_ref='b1') IS DISTINCT FROM 650
 OR (SELECT effective_fils FROM grocery.market_current WHERE offer_id=listing) IS DISTINCT FROM 425
 THEN RAISE EXCEPTION 'Promotion window or late observation mismatch'; END IF;
 SELECT cost_fils,packages INTO STRICT best,n FROM grocery.compare_packs(dry,500,g) WHERE offer_id=listing;
 IF best<>425 OR n<>1 THEN RAISE EXCEPTION 'Exact pack boundary'; END IF;
 SELECT cost_fils,packages INTO STRICT best,n FROM grocery.compare_packs(dry,500.000001,g) WHERE offer_id=listing;
 IF best<>850 OR n<>2 THEN RAISE EXCEPTION 'Fractional shortfall'; END IF;
 SELECT min(cost_fils) INTO best FROM grocery.compare_packs(dry,750,g);
 IF best IS DISTINCT FROM 780 THEN RAISE EXCEPTION 'Whole pack cost mismatch'; END IF;
 IF EXISTS(SELECT FROM grocery.compare_packs(dry,750,(SELECT id FROM food.units WHERE code='ML')))
 THEN RAISE EXCEPTION 'Implicit mass conversion'; END IF;
 BEGIN
  INSERT INTO grocery.product_mappings SELECT p,item_type_id,dry,'MASS',1,g,'DIRECT',src,true FROM grocery.products WHERE id=p;
  RAISE EXCEPTION 'Nonfood matched';
 EXCEPTION WHEN foreign_key_violation THEN NULL; END;
 BEGIN
  PERFORM 0.5::grocery.fils;
  RAISE EXCEPTION 'Fractional fils accepted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 BEGIN
  UPDATE grocery.price_snapshots SET price_fils=1 WHERE offer_id=listing;
  RAISE EXCEPTION 'History changed';
 EXCEPTION WHEN check_violation THEN NULL; END;
 BEGIN
  INSERT INTO grocery.price_snapshots(offer_id,source_id,external_ref,price_fils,observed_at,stock_status)
  VALUES(listing,src,'future',5,clock_timestamp()+interval '1 day','UNKNOWN');
  RAISE EXCEPTION 'Future observation accepted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 IF grocery.valid_gtin('2000000000016') OR NOT grocery.valid_gtin('2000000000015')
 THEN RAISE EXCEPTION 'Barcode check digit'; END IF;
 UPDATE grocery.product_mappings SET reviewed=false;
 IF EXISTS(SELECT FROM grocery.compare_packs(dry,1,g)) THEN RAISE EXCEPTION 'Unreviewed mapping'; END IF;
 UPDATE grocery.market_sources SET permitted=false;
 IF EXISTS(SELECT FROM grocery.market_history) THEN RAISE EXCEPTION 'Source still visible'; END IF;
 UPDATE grocery.market_sources SET permitted=true;
 UPDATE grocery.product_categories SET active=false WHERE code='FOOD';
 IF EXISTS(SELECT FROM grocery.market_matches) OR (SELECT count(*) FROM grocery.market_products)<>1
 THEN RAISE EXCEPTION 'Category deactivation ignored'; END IF;
END $$;
ROLLBACK;
