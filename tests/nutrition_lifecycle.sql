-- All added profiles and trial measurements are disposable test fixtures.
DO $$
DECLARE
 food_id uuid; first_profile uuid; next_profile uuid; evidence uuid;
 first_trial uuid; second_trial uuid; fresh uuid; report jsonb; original jsonb;
BEGIN
 SELECT i.id INTO STRICT food_id FROM food.ingredients i WHERE i.code='GARLIC_RAW';
 INSERT INTO expansion_rows
 SELECT 'GARLIC_RAW','RAW','FDC:999999998',n.code,u.code,
 CASE WHEN n.code='PROTEIN' THEN 4 ELSE v.amount END
 FROM nutrition.v_eligible_profiles p JOIN nutrition.nutrient_values v ON v.profile_id=p.id
 JOIN nutrition.nutrients n ON n.id=v.nutrient_id JOIN food.units u ON u.id=v.unit_id
 WHERE p.source_record_reference='FDC:173944';
 IF pg_temp.publish_expansion(0)<>1 THEN RAISE EXCEPTION 'Missing test profile'; END IF;
 SELECT id INTO STRICT first_profile FROM nutrition.v_eligible_profiles WHERE ingredient_id=food_id;
 INSERT INTO nutrition.data_sources(code,name,source_version,terms_reference,storage_allowed,reuse_allowed,verified_at)
 VALUES('TEST_LIFECYCLE','Synthetic','1','fixture',true,true,now()) RETURNING id INTO evidence;
 INSERT INTO nutrition.cooking_trials(profile_id,method_code,revision,raw_g,cooked_g,retention,source_id,source_ref,reviewed_by)
 VALUES(first_profile,'BAKE',1,100,80,'{"PROTEIN":0.5}',evidence,'test1','private-reviewer') RETURNING id INTO first_trial;
 original:=pg_temp.preview(food_id,first_trial,'80','COOKED')::jsonb;
 IF original->>'raw_g' IS DISTINCT FROM '100' OR
 (original->'nutrients' @> '[{"code":"PROTEIN","total":"2","per_100g":"2.5"},{"code":"VITAMIN_K","total":null,"coverage":"UNKNOWN"}]') IS NOT TRUE
 THEN RAISE EXCEPTION 'Initial estimate incorrect'; END IF;
 INSERT INTO nutrition.cooking_trials(profile_id,method_code,revision,raw_g,cooked_g,retention,source_id,source_ref,reviewed_by)
 VALUES(first_profile,'BAKE',2,100,75,'{"PROTEIN":0}',evidence,'test2','private-reviewer') RETURNING id INTO second_trial;
 report:=pg_temp.preview(food_id,NULL,NULL,NULL)::jsonb;
 IF report#>>'{trials,0,trial_id}' IS DISTINCT FROM second_trial::text
 OR report#>>'{trials,1,trial_id}' IS DISTINCT FROM first_trial::text
 OR report::text LIKE '%private-reviewer%'
 OR pg_temp.preview(food_id,first_trial,'80','COOKED')::jsonb IS DISTINCT FROM original
 OR (pg_temp.preview(food_id,second_trial,'100','UNCOOKED')::jsonb->'nutrients'
 @> '[{"code":"PROTEIN","total":"0","coverage":"ESTIMATED"}]') IS NOT TRUE
 THEN RAISE EXCEPTION 'Revision pinning or zero handling failed'; END IF;
 UPDATE nutrition.data_sources SET reuse_allowed=false WHERE id=evidence;
 IF pg_temp.preview(food_id,NULL,NULL,NULL)::jsonb->'trials' IS DISTINCT FROM '[]'::jsonb
 OR pg_temp.preview(food_id,first_trial,'80','COOKED') IS NOT NULL
 OR pg_temp.coverage(ARRAY[food_id],ARRAY['PROTEIN'])::jsonb->>'complete_pairs' IS DISTINCT FROM '1'
 THEN RAISE EXCEPTION 'Cooking revocation leaked or hid unrelated data'; END IF;
 UPDATE nutrition.data_sources SET reuse_allowed=true WHERE id=evidence;
 UPDATE expansion_rows SET amount=6 WHERE nutrient='PROTEIN';
 IF pg_temp.publish_expansion(1)<>1 THEN RAISE EXCEPTION 'Profile revision failed'; END IF;
 SELECT id INTO STRICT next_profile FROM nutrition.v_eligible_profiles WHERE ingredient_id=food_id;
 report:=pg_temp.coverage(ARRAY[food_id],ARRAY['PROTEIN'])::jsonb;
 IF first_profile=next_profile OR report#>>'{items,0,profile,id}' IS DISTINCT FROM next_profile::text
 OR report#>>'{items,0,nutrients,0,amount}' IS DISTINCT FROM '6'
 OR pg_temp.preview(food_id,NULL,NULL,NULL)::jsonb->'trials' IS DISTINCT FROM '[]'::jsonb
 OR pg_temp.preview(food_id,first_trial,'80','COOKED') IS NOT NULL
 OR pg_temp.preview(food_id,second_trial,'100','UNCOOKED') IS NOT NULL
 THEN RAISE EXCEPTION 'Obsolete trial carried into new profile'; END IF;
 INSERT INTO nutrition.cooking_trials(profile_id,method_code,revision,raw_g,cooked_g,retention,source_id,source_ref,reviewed_by)
 VALUES(next_profile,'BAKE',1,100,80,'{"PROTEIN":0.5}',evidence,'test3','fixture') RETURNING id INTO fresh;
 IF pg_temp.publish_expansion(1)<>0 THEN RAISE EXCEPTION 'Repeat created new profile'; END IF;
 report:=pg_temp.preview(food_id,fresh,'100','UNCOOKED')::jsonb;
 IF report#>>'{trial,profile_id}' IS DISTINCT FROM next_profile::text
 OR (report->'nutrients' @> '[{"code":"PROTEIN","total":"3"}]') IS NOT TRUE
 THEN RAISE EXCEPTION 'New trial did not use current profile'; END IF;
 UPDATE nutrition.data_sources SET reuse_allowed=false WHERE code='USDA_FDC_SR_LEGACY';
 report:=pg_temp.coverage(ARRAY[food_id],ARRAY['PROTEIN'])::jsonb;
 IF report->>'complete_pairs' IS DISTINCT FROM '0' OR report#>'{items,0,profile}' IS DISTINCT FROM 'null'::jsonb
 OR pg_temp.preview(food_id,NULL,NULL,NULL)::jsonb->'trials' IS DISTINCT FROM '[]'::jsonb
 OR pg_temp.preview(food_id,fresh,'100','UNCOOKED') IS NOT NULL
 THEN RAISE EXCEPTION 'Nutrition source revocation failed'; END IF;
 RAISE NOTICE '014MNO lifecycle passed';
END $$;
