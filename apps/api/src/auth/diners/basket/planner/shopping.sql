WITH input AS (
 SELECT $1::text::jsonb AS doc, $2::uuid AS optional_id
), lines AS (
 SELECT n::int AS position, item, doc->'requirements'->((item->>'line')::int-1) AS demand, optional_id
 FROM input CROSS JOIN LATERAL jsonb_array_elements(doc#>'{basket,items}') WITH ORDINALITY AS x(item,n)
), categories AS (
 SELECT s.id AS branch, c.id AS category, c.name_ar,c.name_en,c.department,
 sum((item->>'cost_fils')::bigint) AS amount,
 jsonb_agg(item||jsonb_build_object(
 'position',position,'name_ar',p.name_ar,'name_en',p.name_en,
 'package_quantity',p.package_quantity::text,'package_count',p.package_count,'unit',u.code,
 'kind',CASE WHEN demand ? 'ingredient' THEN 'RECIPE' ELSE 'EXTRA' END,
 'essential',CASE WHEN demand ? 'product' THEN (demand->>'product')::uuid IS DISTINCT FROM optional_id ELSE true END
 ) ORDER BY position) AS items
 FROM lines JOIN grocery.products p ON p.id=(item->>'product_id')::uuid
 JOIN food.units u ON u.id=p.package_unit_id
 JOIN grocery.stores s ON s.id=(item->>'store_id')::uuid
 JOIN grocery.item_types t ON t.id=p.item_type_id
 JOIN grocery.product_categories c ON c.id=t.category_id
 WHERE demand IS NOT NULL
 GROUP BY s.id,c.id
), branches AS (
 SELECT branch,sum(amount) AS subtotal,
 sum(jsonb_array_length(items)) AS num,
 jsonb_agg(jsonb_build_object('category_id',category,'name_ar',name_ar,'name_en',name_en,
 'department',department,'items',items) ORDER BY department,category) AS groups_json
 FROM categories GROUP BY branch
)
SELECT jsonb_agg(fee||jsonb_build_object('name_ar',s.name_ar,'name_en',s.name_en,'categories',groups_json)
 ORDER BY branch)::text
 FROM input CROSS JOIN LATERAL jsonb_array_elements(doc#>'{basket,stores}') AS f(fee)
 JOIN branches ON branch=(fee->>'store_id')::uuid
 JOIN grocery.stores s ON s.id=branch
 HAVING bool_and(subtotal=(fee->>'subtotal_fils')::bigint)
 AND sum(num)=(SELECT jsonb_array_length(doc#>'{basket,items}') FROM input)
 AND sum(subtotal+(fee->>'delivery_fils')::bigint)=(SELECT (doc#>>'{basket,total_fils}')::bigint FROM input)
