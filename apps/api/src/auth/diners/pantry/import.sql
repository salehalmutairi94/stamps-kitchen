WITH receipt AS (
 SELECT n.packages,l.document->'requirements'->((item->>'line')::int-1) AS demand,item
 FROM household.shopping_lists l JOIN household.net_purchases n ON n.list_id=l.id
 CROSS JOIN LATERAL jsonb_array_elements(l.document->'stores') stores(store)
 CROSS JOIN LATERAL jsonb_array_elements(store->'categories') categories(category)
 CROSS JOIN LATERAL jsonb_array_elements(category->'items') items(item)
 WHERE l.household_id=$1 AND l.author_id=$2 AND l.id=$3 AND n.id=$4 AND n.packages>0
 AND (item->>'position')::int=n.item_position AND (item->>'store_id')::uuid=n.store_id
 AND EXISTS(SELECT FROM household.trip_events WHERE list_id=l.id AND kind='COMPLETE')
), matched AS (
 SELECT p.id AS product,p.item_type_id,r.packages,m.ingredient_id,
 coalesce(f.base_unit_id,t.base_unit_id) AS unit_id,
 CASE WHEN t.is_edible THEN m.dimension ELSE pack.dimension END AS dimension,
 trim_scale(CASE WHEN t.is_edible THEN m.usable_quantity*mu.factor_to_base
 ELSE p.total_quantity*pack.factor_to_base END) AS per_pack
 FROM receipt r JOIN grocery.market_products p ON p.id=(r.item->>'product_id')::uuid
 JOIN grocery.v_active_item_types t ON t.id=p.item_type_id
 JOIN food.units pack ON pack.id=p.package_unit_id
 LEFT JOIN grocery.market_matches m ON m.product_id=p.id AND m.ingredient_id=(r.demand->>'ingredient')::uuid
 LEFT JOIN food.ingredients f ON f.id=m.ingredient_id
 LEFT JOIN food.units mu ON mu.id=m.usable_unit_id
 WHERE p.package_count=(r.item->>'package_count')::int AND p.package_quantity=(r.item->>'package_quantity')::numeric
 AND pack.code=r.item->>'unit'
 AND ((t.is_edible AND m.ingredient_id IS NOT NULL AND r.item->>'kind'='RECIPE')
 OR (NOT t.is_edible AND r.item->>'kind'='EXTRA' AND (r.demand->>'product')::uuid=p.id))
), accepted AS (
 SELECT m.* FROM matched m JOIN food.units b ON b.id=m.unit_id AND b.dimension=m.dimension
 WHERE b.factor_to_base=1 AND b.active AND m.per_pack>0 AND scale(m.per_pack)<=6
 AND m.per_pack*m.packages<1000000000000 AND (m.dimension<>'COUNT' OR m.per_pack=trunc(m.per_pack))
 AND ($5::uuid IS NULL OR EXISTS(SELECT FROM household.pantry_locations l WHERE l.id=$5 AND l.household_id=$1
 AND l.edible=(m.ingredient_id IS NOT NULL)))
), inserted AS (
 INSERT INTO household.pantry_stock(household_id,location_id,ingredient_id,item_type_id,dimension,unit_id,quantity,expires_on,created_by)
 SELECT $1,$5,ingredient_id,item_type_id,dimension,unit_id,trim_scale(packages*per_pack),$6::text::date,$2 FROM accepted
 RETURNING id
)
INSERT INTO household.pantry_imports(purchase_id,household_id,list_id,stock_id,product_id,per_pack,imported_packages,net_packages)
SELECT $4,$1,$3,inserted.id,product,per_pack,packages,packages FROM inserted CROSS JOIN accepted
RETURNING stock_id
