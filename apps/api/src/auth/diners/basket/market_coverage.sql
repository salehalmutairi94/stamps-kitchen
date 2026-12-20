-- Only approved views supply product mappings, prices, stock and terms.
WITH branches AS (
 SELECT s.id, b.pos, s.name_ar, s.name_en, t.id IS NOT NULL AS has_terms
 FROM unnest($1::uuid[]) WITH ORDINALITY b(id,pos)
 JOIN grocery.market_stores s ON s.id=b.id
 LEFT JOIN grocery.current_terms t ON t.store_id=s.id
), requested AS (
 SELECT 'INGREDIENT'::text AS kind, i.id, r.pos, 1 AS grp
 FROM unnest($2::uuid[]) WITH ORDINALITY r(id,pos)
 JOIN food.v_active_ingredients i ON i.id=r.id
 UNION ALL
 SELECT 'PRODUCT', p.id, r.pos, 2
 FROM unnest($3::uuid[]) WITH ORDINALITY r(id,pos)
 JOIN grocery.market_products p ON p.id=r.id
), targets AS (
 SELECT r.kind,r.id,m.product_id FROM requested r
 JOIN grocery.market_matches m ON r.kind='INGREDIENT' AND r.id=m.ingredient_id
 UNION ALL
 SELECT kind,id,id FROM requested WHERE kind='PRODUCT'
), stats AS (
 SELECT c.store_id,t.kind,t.id,
 count(*) AS observations,
 count(*) FILTER(WHERE c.freshness<>'STALE') AS current_prices,
 count(*) FILTER(WHERE c.freshness<>'STALE' AND c.current_stock='UNKNOWN') AS unknowns,
 count(*) FILTER(WHERE c.freshness<>'STALE' AND c.current_stock='IN_STOCK') AS usable,
 count(*) FILTER(WHERE c.freshness='RECENT' AND c.current_stock='IN_STOCK') AS recent
 FROM targets t JOIN grocery.market_current c ON c.product_id=t.product_id
 WHERE c.store_id=ANY($1::uuid[])
 GROUP BY c.store_id,t.kind,t.id
), coverage AS (
 SELECT b.id AS store_id,r.kind,r.id,r.pos,r.grp,
 CASE WHEN s.observations IS NULL THEN 'NO_ELIGIBLE_DATA'
 WHEN s.current_prices=0 THEN 'STALE_PRICE'
 WHEN s.usable=0 AND s.unknowns>0 THEN 'STOCK_UNKNOWN'
 WHEN s.usable=0 THEN 'OUT_OF_STOCK'
 WHEN NOT b.has_terms THEN 'MISSING_TERMS'
 ELSE 'COVERED' END AS status,
 coalesce(s.usable,0) AS in_stock_offers,coalesce(s.recent,0) AS recent_offers
 FROM branches b CROSS JOIN requested r
 LEFT JOIN stats s ON s.store_id=b.id AND s.id=r.id AND s.kind=r.kind
), summaries AS (
 SELECT store_id,count(*) FILTER(WHERE status='COVERED') AS covered,
 jsonb_agg(jsonb_build_object('kind',kind,'id',id,'status',status,
 'in_stock_offers',in_stock_offers,'recent_in_stock_offers',recent_offers) ORDER BY grp,pos) AS lines
 FROM coverage GROUP BY store_id
)
SELECT jsonb_build_object('as_of',statement_timestamp(),'quote_required',true,
 'requested_lines',cardinality($2::uuid[])+cardinality($3::uuid[]),
 'stores',jsonb_agg(jsonb_build_object('store_id',b.id,'name_ar',b.name_ar,'name_en',b.name_en,
 'has_current_terms',b.has_terms,'covered_lines',s.covered,'lines',s.lines) ORDER BY b.pos))::text
FROM branches b JOIN summaries s ON s.store_id=b.id
HAVING count(*)=cardinality($1::uuid[])
 AND (SELECT count(*) FROM requested)=cardinality($2::uuid[])+cardinality($3::uuid[])
