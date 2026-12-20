-- Keep a row for every requested pair, even when the source is unavailable.
WITH foods AS (
 SELECT i.id,i.code,i.preparation_state,i.measurement_basis,r.pos
 FROM unnest($1::uuid[]) WITH ORDINALITY r(id,pos)
 JOIN food.v_active_ingredients a ON a.id=r.id JOIN food.ingredients i ON i.id=a.id
), nutrients AS (
 SELECT n.id,n.code,u.id AS unit_id,u.code AS unit,r.pos
 FROM unnest($2::text[]) WITH ORDINALITY r(code,pos)
 JOIN nutrition.nutrients n ON n.code=r.code AND n.active
 JOIN food.units u ON u.id=n.canonical_unit_id AND u.active
), candidates AS (
 SELECT f.id AS food_id,p.id AS profile_id,p.revision,p.source_record_reference,
 s.code AS source_code,s.source_version,count(*) OVER (PARTITION BY f.id) AS matches,
 (f.measurement_basis='EDIBLE_WEIGHT' AND p.basis_dimension='MASS' AND p.basis_quantity=100
 AND u.code='G' AND u.factor_to_base=1 AND u.active) AS supported
 FROM foods f JOIN nutrition.v_eligible_profiles p ON p.ingredient_id=f.id
 JOIN nutrition.data_sources s ON s.id=p.source_id JOIN food.units u ON u.id=p.basis_unit_id
), resolved AS (
 SELECT f.*,p.profile_id,p.source_code,p.source_version,p.source_record_reference,p.revision,
 CASE WHEN p.profile_id IS NULL THEN 'NO_ELIGIBLE_PROFILE'
 WHEN p.matches>1 THEN 'AMBIGUOUS_PROFILE'
 WHEN p.supported IS NOT TRUE THEN 'UNSUPPORTED_BASIS' ELSE 'ELIGIBLE' END AS status
 FROM foods f LEFT JOIN (SELECT DISTINCT ON (food_id) * FROM candidates ORDER BY food_id,profile_id) p ON p.food_id=f.id
), pairs AS (
 SELECT f.id,n.pos,n.code,n.unit,
 CASE WHEN v.coverage='COMPLETE' AND v.amount IS NOT NULL THEN trim_scale(v.amount::numeric)::text END AS amount,
 CASE WHEN f.status<>'ELIGIBLE' THEN f.status WHEN v.profile_id IS NULL THEN 'MISSING_VALUE'
 WHEN v.coverage='COMPLETE' AND v.amount IS NOT NULL THEN 'COMPLETE' ELSE 'UNKNOWN' END AS reason
 FROM resolved f CROSS JOIN nutrients n LEFT JOIN nutrition.nutrient_values v
 ON f.status='ELIGIBLE' AND v.profile_id=f.profile_id AND v.nutrient_id=n.id AND v.unit_id=n.unit_id
), details AS (
 SELECT id,count(*) FILTER(WHERE reason='COMPLETE') AS known,
 jsonb_agg(jsonb_build_object('code',code,'unit',unit,'amount',amount,'reason',reason) ORDER BY pos) AS values_list
 FROM pairs GROUP BY id
)
SELECT jsonb_build_object('requested_pairs',cardinality($1::uuid[])*cardinality($2::text[]),
 'complete_pairs',sum(d.known),'items',jsonb_agg(jsonb_build_object(
 'ingredient_id',f.id,'code',f.code,'preparation_state',f.preparation_state,'status',f.status,
 'profile',CASE WHEN f.status='ELIGIBLE' THEN jsonb_build_object('id',f.profile_id,'revision',f.revision,
 'source',f.source_code,'version',f.source_version,'record',f.source_record_reference,'basis_grams',100) END,
 'nutrients',d.values_list) ORDER BY f.pos))::text
FROM resolved f JOIN details d ON d.id=f.id
HAVING count(*)=cardinality($1::uuid[]) AND (SELECT count(*) FROM nutrients)=cardinality($2::text[])
