BEGIN;
DO $$
DECLARE src uuid; pid uuid; trial uuid; a record; bad jsonb;
BEGIN
 INSERT INTO nutrition.data_sources(code,name,source_version,terms_reference,storage_allowed,reuse_allowed,verified_at)
 VALUES('TEST_COOKING','Synthetic fixture','1','test-only',true,true,now()) RETURNING id INTO src;
 SELECT p.id INTO STRICT pid FROM nutrition.v_eligible_profiles p JOIN food.ingredients i ON i.id=p.ingredient_id WHERE i.code='LENTILS_DRY';
 INSERT INTO nutrition.cooking_trials(profile_id,method_code,revision,raw_g,cooked_g,cooked_water_per_100g,retention,source_id,source_ref,reviewed_by)
 VALUES(pid,'BOIL',1,100,250,65,'{"PROTEIN":0.8,"FAT":0,"VITAMIN_K":1}',src,'test-1','ci') RETURNING id INTO trial;
 SELECT * INTO STRICT a FROM nutrition.cooking_estimate(trial,100,'UNCOOKED') WHERE nutrient='PROTEIN';
 IF ROW(a.cooked_g,a.mass_delta_g,a.water_delta_g,a.total,a.per_100g,a.coverage)
 IS DISTINCT FROM ROW(250::numeric,150::numeric,154.24::numeric,19.704::numeric,7.8816::numeric,'ESTIMATED'::text)
 THEN RAISE EXCEPTION 'Gain or retention mismatch %',a; END IF;
 IF (SELECT count(*) FROM nutrition.cooking_estimate(trial,125,'COOKED')
 WHERE raw_g=50 AND ((nutrient='PROTEIN' AND total=9.852) OR (nutrient='FAT' AND total=0)
 OR (nutrient IN ('VITAMIN_K','ENERGY_KCAL') AND total IS NULL AND coverage='UNKNOWN')
 OR (nutrient='WATER' AND total=81.25)))<>5 THEN RAISE EXCEPTION 'Inverse or unknown mismatch'; END IF;
 SELECT p.id INTO STRICT pid FROM nutrition.v_eligible_profiles p JOIN food.ingredients i ON i.id=p.ingredient_id WHERE i.code='BANANA_RAW';
 INSERT INTO nutrition.cooking_trials(profile_id,method_code,revision,raw_g,cooked_g,retention,source_id,source_ref,reviewed_by)
 VALUES(pid,'BAKE',1,100,80,'{"ENERGY_KCAL":1}',src,'test-2','ci') RETURNING id INTO trial;
 IF NOT EXISTS(SELECT FROM nutrition.cooking_estimate(trial,160,'COOKED')
 WHERE nutrient='ENERGY_KCAL' AND total=178 AND per_100g=111.25 AND mass_delta_g=-40 AND water_delta_g IS NULL)
 THEN RAISE EXCEPTION 'Loss mismatch'; END IF;
 FOREACH bad IN ARRAY ARRAY['{"FAT":1.01}'::jsonb,'{"FAT":-1}','{"WATER":1}','{"NO_SUCH":1}','{"FAT":"1"}'] LOOP
 BEGIN
 INSERT INTO nutrition.cooking_trials(profile_id,method_code,revision,raw_g,cooked_g,retention,source_id,source_ref,reviewed_by)
 VALUES(pid,'BAKE',2,100,80,bad,src,'bad','ci');
 RAISE EXCEPTION 'Accepted invalid factor %',bad;
 EXCEPTION WHEN check_violation THEN NULL; END;
 END LOOP;
 BEGIN
 PERFORM nutrition.cooking_estimate(trial,0,'COOKED');
 RAISE EXCEPTION 'Accepted zero';
 EXCEPTION WHEN invalid_parameter_value THEN NULL; END;
 BEGIN
 UPDATE nutrition.cooking_trials SET cooked_g=120 WHERE id=trial;
 RAISE EXCEPTION USING ERRCODE='XX000',MESSAGE='Mutable trial';
 EXCEPTION WHEN raise_exception THEN NULL; END;
 UPDATE nutrition.data_sources SET reuse_allowed=false WHERE id=src;
 BEGIN
 PERFORM nutrition.cooking_estimate(trial,100,'COOKED');
 RAISE EXCEPTION 'Accepted revoked source';
 EXCEPTION WHEN invalid_parameter_value THEN NULL; END;
END $$;
ROLLBACK;
