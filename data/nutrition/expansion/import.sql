-- Call only in an explicit transaction. A profile is published as a whole.
LOCK TABLE nutrition.data_sources, nutrition.nutrition_profiles, nutrition.nutrient_values IN SHARE ROW EXCLUSIVE MODE;
LOCK TABLE food.ingredients, food.units, nutrition.nutrients IN SHARE MODE;
CREATE TEMP TABLE expansion_rows(
 food text NOT NULL, prep text NOT NULL, ref text NOT NULL CHECK(ref ~ '^FDC:[1-9][0-9]*$'),
 nutrient text NOT NULL, unit text NOT NULL,
 amount numeric CHECK(amount>=0 AND amount<1000000000000 AND scale(amount)<=6),
 PRIMARY KEY(food,nutrient), UNIQUE(ref,nutrient)
) ON COMMIT DROP;
CREATE FUNCTION pg_temp.publish_expansion(previous integer) RETURNS integer LANGUAGE plpgsql AS $$
DECLARE
 src uuid; gram uuid; f record; old nutrition.nutrition_profiles%ROWTYPE;
 current_id uuid; changed integer:=0; same boolean;
BEGIN
 IF previous IS NULL OR previous<0 OR NOT EXISTS(SELECT FROM expansion_rows) THEN
 RAISE EXCEPTION 'Invalid revision or empty input' USING ERRCODE='23514'; END IF;
 SELECT id INTO STRICT src FROM nutrition.data_sources WHERE code='USDA_FDC_SR_LEGACY'
 AND source_version='2018-04' AND storage_allowed AND reuse_allowed AND verified_at IS NOT NULL
 AND retention_days IS NULL AND terms_reference='https://fdc.nal.usda.gov/api-guide/';
 SELECT id INTO STRICT gram FROM food.units WHERE active AND code='G' AND factor_to_base=1;
 IF (SELECT count(*) FROM nutrition.nutrients WHERE active)<>34 OR EXISTS(
 SELECT FROM expansion_rows r LEFT JOIN nutrition.nutrients n ON n.code=r.nutrient AND n.active
 LEFT JOIN food.units u ON u.id=n.canonical_unit_id AND u.code=r.unit AND u.active
 WHERE u.id IS NULL OR (r.nutrient='VITAMIN_K' AND r.amount IS NOT NULL))
 OR EXISTS(SELECT FROM expansion_rows GROUP BY food HAVING count(*)<>34 OR count(DISTINCT ref)<>1
 OR count(DISTINCT prep)<>1 OR count(amount) FILTER(WHERE nutrient IN ('ENERGY_KCAL','PROTEIN','FAT','CARBOHYDRATE'))<>4)
 THEN RAISE EXCEPTION 'Incomplete or incompatible nutrient set' USING ERRCODE='23514'; END IF;
 FOR f IN SELECT DISTINCT food,prep,ref FROM expansion_rows ORDER BY food LOOP
 SELECT i.id INTO STRICT current_id FROM food.ingredients i JOIN food.v_active_ingredients a ON i.id=a.id
 WHERE i.code=f.food AND i.preparation_state=f.prep AND i.measurement_basis='EDIBLE_WEIGHT' AND i.base_unit_id=gram;
 IF EXISTS(SELECT FROM nutrition.nutrition_profiles WHERE source_id=src AND source_record_reference=f.ref
 AND ingredient_id<>current_id) THEN RAISE EXCEPTION 'Record already mapped' USING ERRCODE='23514'; END IF;
 SELECT * INTO old FROM nutrition.nutrition_profiles WHERE ingredient_id=current_id AND selected;
 IF FOUND THEN
 IF old.source_id<>src OR old.source_record_reference<>f.ref OR old.basis_quantity<>100 OR old.basis_unit_id<>gram
 THEN RAISE EXCEPTION 'Profile identity conflict' USING ERRCODE='23514'; END IF;
 SELECT count(*)=34 AND bool_and(v.amount IS NOT DISTINCT FROM r.amount AND v.unit_id=n.canonical_unit_id
 AND v.coverage=CASE WHEN r.amount IS NULL THEN 'UNKNOWN' ELSE 'COMPLETE' END) INTO same
 FROM expansion_rows r JOIN nutrition.nutrients n ON n.code=r.nutrient
 JOIN nutrition.nutrient_values v ON v.profile_id=old.id AND v.nutrient_id=n.id WHERE r.food=f.food;
 IF same AND old.revision IN (previous,previous+1) THEN CONTINUE; END IF;
 IF old.revision<>previous THEN RAISE EXCEPTION 'Stale revision' USING ERRCODE='23514'; END IF;
 UPDATE nutrition.nutrition_profiles SET selected=false WHERE id=old.id;
 ELSIF previous<>0 OR EXISTS(SELECT FROM nutrition.nutrition_profiles WHERE ingredient_id=current_id) THEN
 RAISE EXCEPTION 'Missing selected predecessor' USING ERRCODE='23514';
 END IF;
 INSERT INTO nutrition.nutrition_profiles(ingredient_id,source_id,source_record_reference,basis_quantity,
 basis_unit_id,basis_dimension,revision,selected) VALUES(current_id,src,f.ref,100,gram,'MASS',previous+1,true)
 RETURNING id INTO current_id;
 INSERT INTO nutrition.nutrient_values(profile_id,nutrient_id,unit_id,amount,coverage)
 SELECT current_id,n.id,n.canonical_unit_id,r.amount,CASE WHEN r.amount IS NULL THEN 'UNKNOWN' ELSE 'COMPLETE' END
 FROM expansion_rows r JOIN nutrition.nutrients n ON n.code=r.nutrient WHERE r.food=f.food;
 IF NOT EXISTS(SELECT FROM nutrition.v_eligible_profiles WHERE id=current_id) THEN RAISE EXCEPTION 'Ineligible import'; END IF;
 changed:=changed+1;
 END LOOP;
 RETURN changed;
END $$;
