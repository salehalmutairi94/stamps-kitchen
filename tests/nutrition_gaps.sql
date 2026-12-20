-- Read-only review queue. Show missing coverage without publishing ineligible values.
WITH eligible AS (
 SELECT p.ingredient_id,count(*) AS profiles,
 bool_and(p.basis_quantity=100 AND p.basis_dimension='MASS' AND u.code='G'
 AND u.factor_to_base=1 AND u.active) AS supported
 FROM nutrition.v_eligible_profiles p JOIN food.units u ON u.id=p.basis_unit_id
 GROUP BY p.ingredient_id
), catalogue AS (
 SELECT i.id,i.code,i.preparation_state,CASE
 WHEN e.profiles IS NULL THEN 'NO_ELIGIBLE_PROFILE'
 WHEN e.profiles>1 THEN 'AMBIGUOUS_PROFILE'
 WHEN e.supported IS NOT TRUE OR i.measurement_basis IS DISTINCT FROM 'EDIBLE_WEIGHT'
 THEN 'UNSUPPORTED_BASIS' ELSE 'ELIGIBLE' END AS status
 FROM food.ingredients i JOIN food.v_active_ingredients a ON a.id=i.id
 LEFT JOIN eligible e ON e.ingredient_id=i.id
), targets AS (
 SELECT n.id,n.code,n.canonical_unit_id FROM nutrition.nutrients n
 JOIN food.units u ON u.id=n.canonical_unit_id AND u.active WHERE n.active
)
SELECT c.code,c.preparation_state,c.status,count(*) AS missing_count,
 string_agg(n.code,', ' ORDER BY n.code) AS needs_review
FROM catalogue c CROSS JOIN targets n
LEFT JOIN nutrition.v_eligible_profiles p ON p.ingredient_id=c.id AND c.status='ELIGIBLE'
LEFT JOIN nutrition.nutrient_values v ON v.profile_id=p.id AND v.nutrient_id=n.id
 AND v.unit_id=n.canonical_unit_id
WHERE v.coverage IS DISTINCT FROM 'COMPLETE' OR v.amount IS NULL
GROUP BY c.code,c.preparation_state,c.status ORDER BY missing_count DESC,c.code;
