-- Synthetic copied values exercise revision mechanics only. The transaction always rolls back.
DO $$
DECLARE before_id uuid;
BEGIN
 IF current_database()<>'stamps_kitchen_009abc' THEN RAISE EXCEPTION 'Disposable market required'; END IF;
 SELECT id INTO STRICT before_id FROM nutrition.v_eligible_profiles WHERE source_record_reference='FDC:173944';
 INSERT INTO expansion_rows
 SELECT 'GARLIC_RAW','RAW','FDC:999999999',n.code,u.code,v.amount FROM nutrition.nutrient_values v
 JOIN nutrition.nutrients n ON n.id=v.nutrient_id JOIN food.units u ON u.id=v.unit_id WHERE v.profile_id=before_id;
 IF pg_temp.publish_expansion(0)<>1 THEN RAISE EXCEPTION 'First import failed'; END IF;
 IF pg_temp.publish_expansion(0)<>0 THEN RAISE EXCEPTION 'Duplicate created'; END IF;
 BEGIN
 UPDATE expansion_rows SET unit='MG' WHERE nutrient='PROTEIN';
 PERFORM pg_temp.publish_expansion(1);
 RAISE EXCEPTION 'Invalid unit accepted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 BEGIN
 DELETE FROM expansion_rows WHERE nutrient='FAT';
 PERFORM pg_temp.publish_expansion(1);
 RAISE EXCEPTION 'Incomplete set accepted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 BEGIN
 UPDATE nutrition.data_sources SET reuse_allowed=false WHERE code='USDA_FDC_SR_LEGACY';
 PERFORM pg_temp.publish_expansion(1);
 RAISE EXCEPTION 'Withdrawn source accepted';
 EXCEPTION WHEN no_data_found THEN NULL; END;
 UPDATE expansion_rows SET amount=2 WHERE nutrient='PROTEIN';
 BEGIN
 PERFORM pg_temp.publish_expansion(0);
 RAISE EXCEPTION 'Stale write';
 EXCEPTION WHEN check_violation THEN NULL; END;
 IF pg_temp.publish_expansion(1)<>1 THEN RAISE EXCEPTION 'Revision failed'; END IF;
 IF pg_temp.publish_expansion(1)<>0 THEN RAISE EXCEPTION 'Revision replay failed'; END IF;
 IF (SELECT count(*) FROM nutrition.nutrition_profiles WHERE source_record_reference='FDC:999999999')<>2
 OR NOT EXISTS(SELECT FROM nutrition.v_eligible_profiles p JOIN nutrition.nutrient_values v ON v.profile_id=p.id
 JOIN nutrition.nutrients n ON n.id=v.nutrient_id WHERE p.source_record_reference='FDC:999999999'
 AND p.revision=2 AND n.code='PROTEIN' AND v.amount=2)
 OR NOT EXISTS(SELECT FROM nutrition.nutrition_profiles p JOIN nutrition.nutrient_values v ON v.profile_id=p.id
 JOIN nutrition.nutrients n ON n.id=v.nutrient_id WHERE p.source_record_reference='FDC:999999999'
 AND p.revision=1 AND NOT p.selected AND n.code='PROTEIN' AND v.amount=1.09)
 THEN RAISE EXCEPTION 'History mismatch'; END IF;
END $$;
ROLLBACK;
