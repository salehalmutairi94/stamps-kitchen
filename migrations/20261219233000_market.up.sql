-- Monetary input must be integral before conversion. Never round a fractional fils.
CREATE DOMAIN grocery.fils AS numeric CHECK(
 VALUE BETWEEN 0 AND 9007199254740991 AND VALUE=trunc(VALUE)
);
CREATE FUNCTION grocery.valid_gtin(s text) RETURNS boolean
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE SET search_path=pg_catalog AS $$
 SELECT CASE WHEN length(s) IN (8,12,13,14) AND s ~ '^[0-9]+$' AND s !~ '^0+$'
 THEN (SELECT sum(substr(s,i,1)::int * CASE WHEN (length(s)-i)%2=1 THEN 3 ELSE 1 END)%10=0
 FROM generate_series(1,length(s)) i) ELSE false END
$$;
CREATE TABLE grocery.retailers(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 code text UNIQUE NOT NULL CHECK(code ~ '^[A-Z][A-Z0-9_]{1,63}$'),
 name_ar text NOT NULL CHECK(name_ar ~ '[^[:space:]]'),
 name_en text NOT NULL CHECK(name_en ~ '[^[:space:]]'),
 retailer_type text NOT NULL CHECK(retailer_type IN ('COOPERATIVE','SUPERMARKET','HYPERMARKET','ONLINE','OTHER')),
 active boolean NOT NULL DEFAULT true
);
CREATE TABLE grocery.stores(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 retailer_id uuid NOT NULL REFERENCES grocery.retailers,
 external_code text NOT NULL CHECK(btrim(external_code)<>''),
 country_code text NOT NULL DEFAULT 'KW' CHECK(country_code='KW'),
 name_ar text NOT NULL CHECK(btrim(name_ar)<>''),
 name_en text NOT NULL CHECK(btrim(name_en)<>''),
 area_ar text NOT NULL CHECK(btrim(area_ar)<>''),
 area_en text NOT NULL CHECK(btrim(area_en)<>''),
 store_type text NOT NULL CHECK(store_type IN ('BRANCH','ONLINE','HYBRID')),
 active boolean NOT NULL DEFAULT true,
 UNIQUE(retailer_id,external_code)
);
CREATE TABLE grocery.market_sources(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 code text NOT NULL UNIQUE CHECK(btrim(code)<>''),
 evidence text NOT NULL CHECK(btrim(evidence)<>''),
 permitted boolean NOT NULL DEFAULT false,
 valid_until timestamptz
);
CREATE TABLE grocery.brands(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 code text NOT NULL UNIQUE CHECK(btrim(code)<>''),
 name_ar text NOT NULL CHECK(btrim(name_ar)<>''),
 name_en text NOT NULL CHECK(btrim(name_en)<>''),
 active boolean NOT NULL DEFAULT true
);
CREATE TABLE grocery.products(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 item_type_id uuid NOT NULL REFERENCES grocery.item_types,
 brand_id uuid REFERENCES grocery.brands,
 name_ar text NOT NULL CHECK(btrim(name_ar)<>''),
 name_en text NOT NULL CHECK(btrim(name_en)<>''),
 barcode text CHECK(grocery.valid_gtin(barcode)),
 package_quantity numeric NOT NULL CHECK(package_quantity>0 AND scale(package_quantity)<=6),
 package_count integer NOT NULL DEFAULT 1 CHECK(package_count BETWEEN 1 AND 100000),
 package_unit_id uuid NOT NULL REFERENCES food.units,
 active boolean NOT NULL DEFAULT true,
 CHECK(package_quantity*package_count<1000000000000),
 UNIQUE(id,item_type_id)
);
CREATE UNIQUE INDEX market_gtin ON grocery.products(lpad(barcode,14,'0')) WHERE barcode IS NOT NULL;
CREATE INDEX market_type ON grocery.products(item_type_id,id);
ALTER TABLE food.ingredients ADD CONSTRAINT market_ingredient_pair UNIQUE(id,item_type_id,base_dimension);
CREATE TABLE grocery.product_mappings(
 product_id uuid NOT NULL,
 item_type_id uuid NOT NULL,
 ingredient_id uuid NOT NULL,
 dimension text NOT NULL,
 usable_quantity numeric NOT NULL CHECK(usable_quantity>0 AND usable_quantity<1000000000000 AND scale(usable_quantity)<=6),
 usable_unit_id uuid NOT NULL,
 mapping_type text NOT NULL CHECK(mapping_type IN ('DIRECT','REVIEWED_YIELD')),
 source_id uuid NOT NULL REFERENCES grocery.market_sources,
 reviewed boolean NOT NULL DEFAULT false,
 PRIMARY KEY(product_id,ingredient_id),
 FOREIGN KEY(product_id,item_type_id) REFERENCES grocery.products(id,item_type_id),
 FOREIGN KEY(ingredient_id,item_type_id,dimension) REFERENCES food.ingredients(id,item_type_id,base_dimension),
 FOREIGN KEY(usable_unit_id,dimension) REFERENCES food.units(id,dimension)
);
CREATE INDEX market_matches_by_ingredient ON grocery.product_mappings(ingredient_id,product_id);
CREATE TABLE grocery.offers(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 store_id uuid NOT NULL REFERENCES grocery.stores,
 product_id uuid NOT NULL REFERENCES grocery.products,
 store_sku text NOT NULL CHECK(btrim(store_sku)<>''),
 active boolean NOT NULL DEFAULT true,
 UNIQUE(store_id,store_sku), UNIQUE(store_id,product_id)
);
CREATE INDEX market_product_store ON grocery.offers(product_id,store_id);
CREATE TABLE grocery.price_snapshots(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 offer_id uuid NOT NULL REFERENCES grocery.offers,
 source_id uuid NOT NULL REFERENCES grocery.market_sources,
 external_ref text NOT NULL CHECK(btrim(external_ref)<>''),
 currency text NOT NULL DEFAULT 'KWD' CHECK(currency='KWD'),
 price_fils grocery.fils NOT NULL,
 observed_at timestamptz NOT NULL,
 received_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 stock_status text NOT NULL CHECK(stock_status IN ('IN_STOCK','OUT_OF_STOCK','UNKNOWN')),
 stock_observed_at timestamptz,
 promotion_code text,
 promotion_fils grocery.fils,
 starts_at timestamptz, ends_at timestamptz,
 CHECK(isfinite(observed_at) AND observed_at<=received_at),
 CHECK(stock_status='UNKNOWN' OR stock_observed_at IS NOT NULL),
 CHECK(stock_observed_at IS NULL OR (isfinite(stock_observed_at) AND stock_observed_at<=observed_at)),
 CHECK(num_nonnulls(promotion_code,promotion_fils,starts_at,ends_at)=0 OR
 (num_nonnulls(promotion_code,promotion_fils,starts_at,ends_at)=4 AND btrim(promotion_code)<>''
 AND isfinite(starts_at) AND isfinite(ends_at) AND starts_at<=observed_at AND observed_at<ends_at AND promotion_fils<price_fils)),
 UNIQUE(source_id,external_ref),
 UNIQUE(offer_id,source_id,observed_at)
);
CREATE INDEX market_latest ON grocery.price_snapshots(offer_id,observed_at DESC,id DESC);
CREATE FUNCTION grocery.guard_observation() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 IF TG_OP<>'INSERT' THEN RAISE EXCEPTION 'Append a new observation' USING ERRCODE='23514'; END IF;
 NEW.received_at:=clock_timestamp();
 IF NOT EXISTS(SELECT FROM grocery.market_sources WHERE id=NEW.source_id AND permitted
 AND (valid_until IS NULL OR valid_until>NEW.received_at))
 THEN RAISE EXCEPTION 'Source is not permitted' USING ERRCODE='23514'; END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER guard_market_observation BEFORE INSERT OR UPDATE OR DELETE ON grocery.price_snapshots
 FOR EACH ROW EXECUTE FUNCTION grocery.guard_observation();

CREATE VIEW grocery.market_stores AS
 SELECT s.* FROM grocery.stores s JOIN grocery.retailers r ON r.id=s.retailer_id WHERE s.active AND r.active;
CREATE FUNCTION grocery.check_market_pack() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 IF NEW.package_quantity<>trunc(NEW.package_quantity) AND EXISTS(
 SELECT FROM food.units WHERE id=NEW.package_unit_id AND dimension='COUNT')
 THEN RAISE EXCEPTION 'Packages must contain whole pieces' USING ERRCODE='23514'; END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER check_market_pack BEFORE INSERT OR UPDATE OF package_quantity,package_unit_id ON grocery.products
 FOR EACH ROW EXECUTE FUNCTION grocery.check_market_pack();
CREATE VIEW grocery.market_products AS
 SELECT p.*,t.category_id,trim_scale(p.package_quantity*p.package_count) AS total_quantity,
 grocery.normalize_name(concat_ws(' ',p.name_ar,p.name_en,b.name_ar,b.name_en,p.barcode,t.name_ar,t.name_en)) AS search_text
 FROM grocery.products p JOIN grocery.v_active_item_types t ON t.id=p.item_type_id
 JOIN food.units u ON u.id=p.package_unit_id AND u.active LEFT JOIN grocery.brands b ON b.id=p.brand_id
 WHERE p.active AND (p.brand_id IS NULL OR b.active) AND (u.dimension<>'COUNT' OR p.package_quantity=trunc(p.package_quantity));
CREATE VIEW grocery.market_matches AS
 SELECT m.* FROM grocery.product_mappings m JOIN grocery.market_products p ON p.id=m.product_id
 JOIN food.v_active_ingredients i ON i.id=m.ingredient_id
 JOIN food.units u ON u.id=m.usable_unit_id AND u.active JOIN food.units pack ON pack.id=p.package_unit_id
 JOIN grocery.market_sources s ON s.id=m.source_id
 WHERE m.reviewed AND s.permitted AND (s.valid_until IS NULL OR s.valid_until>statement_timestamp())
 AND CASE WHEN pack.dimension=m.dimension THEN
   (CASE WHEN m.mapping_type='DIRECT' THEN m.usable_quantity*u.factor_to_base=p.total_quantity*pack.factor_to_base
    ELSE m.usable_quantity*u.factor_to_base<=p.total_quantity*pack.factor_to_base END)
 ELSE m.mapping_type='REVIEWED_YIELD' AND EXISTS(
 SELECT FROM food.ingredients fi JOIN food.v_eligible_ingredient_conversions cv ON cv.ingredient_id=fi.id
 WHERE fi.id=m.ingredient_id AND cv.from_unit_id=p.package_unit_id AND cv.to_unit_id=fi.base_unit_id AND NOT cv.estimated
 AND m.usable_quantity*u.factor_to_base<=p.total_quantity*cv.factor) END;
CREATE VIEW grocery.market_history AS
 SELECT x.*,o.product_id,o.store_id,
 CASE WHEN x.observed_at>statement_timestamp()-interval '24 hours' THEN 'RECENT'
 WHEN x.observed_at>statement_timestamp()-interval '72 hours' THEN 'AGING' ELSE 'STALE' END AS freshness,
 CASE WHEN x.stock_observed_at>statement_timestamp()-interval '24 hours' THEN x.stock_status ELSE 'UNKNOWN' END AS current_stock,
 CASE WHEN statement_timestamp()>=x.starts_at AND statement_timestamp()<x.ends_at THEN x.promotion_fils ELSE x.price_fils END::bigint AS effective_fils,
 coalesce(x.promotion_fils,x.price_fils)::bigint AS historical_fils
 FROM grocery.price_snapshots x JOIN grocery.offers o ON o.id=x.offer_id
 JOIN grocery.market_stores s ON s.id=o.store_id JOIN grocery.market_products p ON p.id=o.product_id
 JOIN grocery.market_sources src ON src.id=x.source_id
 WHERE o.active AND src.permitted AND (src.valid_until IS NULL OR src.valid_until>statement_timestamp());
-- First choose the latest observation of any kind. Suppressed observations
-- cannot cause an older price or old stock claim to reappear.
CREATE VIEW grocery.market_current AS
 SELECT h.* FROM grocery.market_history h WHERE h.id=(
 SELECT id FROM grocery.price_snapshots x WHERE x.offer_id=h.offer_id ORDER BY observed_at DESC,id DESC LIMIT 1);
CREATE VIEW grocery.planning_offers AS
 SELECT * FROM grocery.market_current WHERE freshness<>'STALE' AND current_stock='IN_STOCK';
REVOKE ALL ON grocery.retailers,grocery.stores,grocery.brands,grocery.products,grocery.market_sources,
 grocery.product_mappings,grocery.offers,grocery.price_snapshots,grocery.market_products,grocery.market_matches,
 grocery.market_stores,grocery.market_history,grocery.market_current,grocery.planning_offers FROM PUBLIC;

-- Keep historical snapshots tied to the original package and branch.
CREATE FUNCTION grocery.fixed_market_identity() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 RAISE EXCEPTION 'Create a new listing for a different package or branch' USING ERRCODE='23514';
END $$;
CREATE TRIGGER fixed_offer BEFORE UPDATE OF product_id,store_id ON grocery.offers
 FOR EACH ROW WHEN ((OLD.product_id,OLD.store_id) IS DISTINCT FROM (NEW.product_id,NEW.store_id))
 EXECUTE FUNCTION grocery.fixed_market_identity();
CREATE TRIGGER fixed_pack BEFORE UPDATE OF item_type_id,package_quantity,package_count,package_unit_id,barcode,brand_id ON grocery.products
 FOR EACH ROW WHEN ((OLD.item_type_id,OLD.package_quantity,OLD.package_count,OLD.package_unit_id,OLD.barcode,OLD.brand_id)
 IS DISTINCT FROM (NEW.item_type_id,NEW.package_quantity,NEW.package_count,NEW.package_unit_id,NEW.barcode,NEW.brand_id))
 EXECUTE FUNCTION grocery.fixed_market_identity();

-- Compare one ingredient requirement. Use exact integer quotient and remainder
-- to avoid rounding a slightly larger demand down to one package.
CREATE FUNCTION grocery.compare_packs(ingredient uuid,amount numeric,requested_unit uuid)
RETURNS TABLE(store_id uuid,offer_id uuid,snapshot_id uuid,packages numeric,cost_fils numeric)
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 WITH quantities AS (
 SELECT x.store_id AS branch,x.offer_id AS listing,x.id AS snapshot,x.effective_fils AS price,
 amount*u.factor_to_base AS need,m.usable_quantity*mu.factor_to_base AS supply
 FROM grocery.planning_offers x JOIN grocery.market_matches m ON m.product_id=x.product_id
 JOIN food.units u ON u.id=requested_unit AND u.active AND u.dimension=m.dimension
 JOIN food.units mu ON mu.id=m.usable_unit_id
 WHERE m.ingredient_id=ingredient AND amount>0 AND amount<1000000000000 AND scale(amount)<=6
 ), packs AS (
 SELECT *,div(need,supply)+CASE WHEN mod(need,supply)>0 THEN 1 ELSE 0 END AS required_packs FROM quantities
 )
 SELECT branch,listing,snapshot,required_packs,required_packs*price FROM packs
 WHERE required_packs<=9007199254740991 AND required_packs*price<=9007199254740991
 ORDER BY required_packs*price,branch,listing
$$;
REVOKE ALL ON FUNCTION grocery.compare_packs(uuid,numeric,uuid),grocery.fixed_market_identity(),
 grocery.guard_observation(),grocery.check_market_pack() FROM PUBLIC;
