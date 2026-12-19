LOCK TABLE grocery.retailers,grocery.stores,grocery.brands,grocery.products,grocery.market_sources,
 grocery.product_mappings,grocery.offers,grocery.price_snapshots IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM grocery.retailers) OR EXISTS(SELECT FROM grocery.products)
 OR EXISTS(SELECT FROM grocery.brands) OR EXISTS(SELECT FROM grocery.market_sources)
 THEN RAISE EXCEPTION 'Refusing to discard market data'; END IF;
END $$;
DROP FUNCTION grocery.compare_packs(uuid,numeric,uuid);
DROP VIEW grocery.planning_offers,grocery.market_current,grocery.market_history,grocery.market_matches,
 grocery.market_products,grocery.market_stores;
DROP TABLE grocery.price_snapshots,grocery.offers,grocery.product_mappings,grocery.products,
 grocery.market_sources,grocery.stores,grocery.brands,grocery.retailers;
ALTER TABLE food.ingredients DROP CONSTRAINT market_ingredient_pair;
DROP FUNCTION grocery.check_market_pack(),grocery.fixed_market_identity(),grocery.guard_observation(),grocery.valid_gtin(text);
DROP DOMAIN grocery.fils;
