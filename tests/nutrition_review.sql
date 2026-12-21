-- Development snapshot only. Never enforce this expanded baseline on the CI pilot.
BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
DO $$
DECLARE bad text;
BEGIN
 IF current_database()<>'stamps_kitchen' THEN RAISE EXCEPTION 'Development database required'; END IF;
 WITH expected(code,ref) AS (VALUES
 ('BANANA_RAW','173944'),('CARROT_RAW','170393'),('EGG_WHOLE_RAW','171287'),
 ('LENTILS_DRY','172420'),('CUMIN','170923'),('APPLE_RAW','171688'),
 ('CHICKPEAS_DRY','173756'),('CINNAMON_GROUND','171320'),('CUCUMBER_RAW','168409'),
 ('GARLIC_RAW','169230'),('OATS_DRY','169705'),('ONION_RAW','170000'),('TOMATO_RAW','170457')),
 checked AS (
 SELECT e.code FROM expected e JOIN food.ingredients i ON i.code=e.code
 JOIN nutrition.v_eligible_profiles p ON p.ingredient_id=i.id AND p.source_record_reference='FDC:'||e.ref
 JOIN nutrition.data_sources s ON s.id=p.source_id AND s.code='USDA_FDC_SR_LEGACY' AND s.source_version='2018-04'
 JOIN food.units b ON b.id=p.basis_unit_id AND b.code='G' AND p.basis_quantity=100
 JOIN nutrition.nutrient_values v ON v.profile_id=p.id
 JOIN nutrition.nutrients n ON n.id=v.nutrient_id AND n.active AND n.canonical_unit_id=v.unit_id
 JOIN food.units u ON u.id=v.unit_id AND u.active
 GROUP BY e.code HAVING count(*)=34 AND bool_and(
 (v.coverage='COMPLETE' AND v.amount IS NOT NULL) OR (v.coverage='UNKNOWN' AND v.amount IS NULL))
 AND count(*) FILTER(WHERE n.code IN ('ENERGY_KCAL','PROTEIN','FAT','CARBOHYDRATE') AND v.coverage='COMPLETE')=4)
 SELECT string_agg(code,', ' ORDER BY code) INTO bad FROM expected WHERE code NOT IN (SELECT code FROM checked);
 IF bad IS NOT NULL THEN RAISE EXCEPTION 'Review expected profiles: %',bad; END IF;
 IF (SELECT count(*) FROM nutrition.v_eligible_profiles)<>13
 OR (SELECT count(*) FROM nutrition.v_eligible_profiles p JOIN nutrition.nutrient_values v ON v.profile_id=p.id
 WHERE v.coverage='COMPLETE')<>410
 OR (SELECT count(*) FROM nutrition.v_eligible_profiles p JOIN nutrition.nutrient_values v ON v.profile_id=p.id)<>442
 THEN RAISE EXCEPTION '014 snapshot changed. Inspect coverage before continuing.'; END IF;
END $$;
SELECT count(DISTINCT p.id) AS profiles,count(*) AS pairs,count(v.amount) AS known,
 count(*)-count(v.amount) AS unknown,(SELECT count(*) FROM nutrition.cooking_trials) AS stored_trials
FROM nutrition.v_eligible_profiles p JOIN nutrition.nutrient_values v ON v.profile_id=p.id;
ROLLBACK;
