-- All parameters are bound values. Sort history by observation time, not import order.
WITH RECURSIVE branches(id) AS (
 SELECT id FROM grocery.product_categories WHERE id=$9::uuid
 UNION ALL SELECT c.id FROM grocery.product_categories c JOIN branches b ON c.parent_id=b.id
), products AS NOT MATERIALIZED (
 SELECT p.* FROM grocery.market_products p
 WHERE strpos(p.search_text,grocery.normalize_name($5))>0
 AND ($6::uuid IS NULL OR EXISTS(SELECT FROM grocery.market_matches m WHERE m.product_id=p.id AND m.ingredient_id=$6))
 AND ($8::uuid IS NULL OR p.item_type_id=$8)
 AND ($9::uuid IS NULL OR p.category_id IN (SELECT id FROM branches))
), prices AS NOT MATERIALIZED (
 SELECT x.*,x.offer_id AS row_id,NULL::timestamptz AS sort_time,x.effective_fils AS shown_price,x.current_stock AS shown_stock
 FROM grocery.market_current x WHERE $1='offers' AND ($3::uuid IS NULL OR x.offer_id=$3)
 UNION ALL
 SELECT x.*,x.id,x.observed_at,x.historical_fils,x.stock_status FROM grocery.market_history x
 WHERE $1='history' AND x.offer_id=$3
), items AS (
 SELECT r.id AS row_id,NULL::timestamptz AS sort_time,
 jsonb_build_object('id',r.id,'name',CASE WHEN $2::boolean THEN r.name_ar ELSE r.name_en END) AS item
 FROM grocery.retailers r WHERE $1::text='retailers' AND r.active
 AND strpos(grocery.normalize_name(r.name_ar||' '||r.name_en||' '||r.code),grocery.normalize_name($5))>0
 UNION ALL
 SELECT s.id,NULL,jsonb_build_object('id',s.id,'retailer_id',s.retailer_id,
 'name',CASE WHEN $2 THEN s.name_ar ELSE s.name_en END,'area',CASE WHEN $2 THEN s.area_ar ELSE s.area_en END)
 FROM grocery.market_stores s WHERE $1='stores' AND ($3 IS NULL OR s.id=$3)
 AND ($10::uuid IS NULL OR s.retailer_id=$10)
 AND strpos(grocery.normalize_name(s.name_ar||' '||s.name_en||' '||s.external_code),grocery.normalize_name($5))>0
 AND strpos(grocery.normalize_name(s.area_ar||' '||s.area_en),grocery.normalize_name($11))>0
 UNION ALL
 SELECT p.id,NULL,jsonb_build_object('id',p.id,'item_type_id',p.item_type_id,'name',CASE WHEN $2 THEN p.name_ar ELSE p.name_en END,
 'package_quantity',p.total_quantity::text,'package_unit_id',p.package_unit_id)
 FROM products p WHERE $1='products' AND ($3 IS NULL OR p.id=$3)
 AND ($7::uuid IS NULL OR EXISTS(SELECT FROM grocery.market_current mc WHERE mc.store_id=$7 AND mc.product_id=p.id))
 UNION ALL
 SELECT x.row_id,x.sort_time,jsonb_strip_nulls(jsonb_build_object('id',x.offer_id,'store_id',x.store_id,
 'product_id',x.product_id,'currency',x.currency,'price_snapshot_id',x.id,'price_fils',x.shown_price,
 'stock_status',x.shown_stock,'freshness',x.freshness,
 'observed_at',to_char(x.observed_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"'),
 'stock_observed_at',to_char(x.stock_observed_at AT TIME ZONE 'UTC','YYYY-MM-DD"T"HH24:MI:SS.US"Z"')))
 FROM prices x JOIN products p ON p.id=x.product_id WHERE ($7 IS NULL OR x.store_id=$7)
)
SELECT row_id,item::text,encode(sha256(convert_to(item::text,'UTF8')),'hex')
FROM items WHERE $4::uuid IS NULL OR
 CASE WHEN $1='history' THEN (sort_time,row_id)<(SELECT observed_at,id FROM grocery.market_history WHERE offer_id=$3 AND id=$4)
 ELSE row_id<$4 END
ORDER BY sort_time DESC,row_id DESC LIMIT $12
