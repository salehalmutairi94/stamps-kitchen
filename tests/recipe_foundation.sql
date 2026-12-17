-- Executed inside a repeatable-read transaction rolled back by the test runner.
DO $$
DECLARE
 a uuid; h uuid; r uuid; v uuid; m uuid; powered uuid;
 fruit uuid; grams uuid; kg uuid; ml uuid; knife uuid; blender uuid;
BEGIN
 SELECT id INTO STRICT fruit FROM food.ingredients WHERE code='BANANA_RAW';
 SELECT id INTO STRICT grams FROM food.units WHERE code='G';
 SELECT id INTO STRICT kg FROM food.units WHERE code='KG';
 SELECT id INTO STRICT ml FROM food.units WHERE code='ML';
 SELECT id INTO STRICT knife FROM food.equipment WHERE code='KNIFE';
 SELECT id INTO STRICT blender FROM food.equipment WHERE code='BLENDER';
 INSERT INTO identity.accounts(kind,locale,email,display_name,terms_version,accepted_at,verified_at)
 VALUES('REGISTERED','ar-KW',uuidv7()::text||'@example.invalid','Fixture','dev-v1',now(),now()) RETURNING id INTO a;
 INSERT INTO household.households(owner_user_id,name) VALUES(a,'Fixture') RETURNING id INTO h;
 INSERT INTO household.memberships(household_id,user_id,role) VALUES(h,a,'OWNER');
 INSERT INTO food.recipe_cards(creator_id,household_id,visibility,source)
 VALUES(a,h,'FAMILY','COMMUNITY') RETURNING id INTO r;
 INSERT INTO food.recipe_versions(recipe_id,version_number,title,language)
 VALUES(r,1,'موز للتجربة','ar-KW') RETURNING id INTO v;
 BEGIN
  UPDATE food.recipe_versions SET sealed_at=now() WHERE id=v;
  RAISE EXCEPTION 'Empty recipe sealed';
 EXCEPTION WHEN check_violation THEN NULL; END;
 INSERT INTO food.recipe_tags SELECT v,id FROM food.recipe_categories WHERE code='SNACK';
 INSERT INTO food.recipe_methods(version_id,name,base_servings,preparation_minutes,cooking_minutes,no_appliance_method)
 VALUES(v,'Manual',2,3,0,true) RETURNING id INTO m;
 INSERT INTO food.recipe_methods(version_id,name,base_servings,preparation_minutes,cooking_minutes,no_appliance_method)
 VALUES(v,'Powered',2,2,0,true) RETURNING id INTO powered;
 BEGIN
  INSERT INTO food.recipe_inputs VALUES(v,m,1,fruit,grams,0.0000001);
  RAISE EXCEPTION 'Subprecision quantity accepted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 INSERT INTO food.recipe_inputs VALUES(v,m,1,fruit,kg,0.250000),(v,powered,1,fruit,ml,250);
 INSERT INTO food.recipe_tools VALUES(v,m,knife,true),(v,m,blender,false),(v,powered,blender,true);
 INSERT INTO food.recipe_steps VALUES(v,m,2,'قطّع الموز',30,knife),(v,powered,1,'اخلط الموز',20,blender);
 IF (SELECT valid_steps FROM food.v_recipe_method_checks WHERE method_id=m)
 OR (SELECT valid_inputs OR valid_tools FROM food.v_recipe_method_checks WHERE method_id=powered)
 THEN RAISE EXCEPTION 'Invalid steps, unsupported units or invalid appliance claim accepted'; END IF;
 UPDATE food.recipe_steps SET step_no=1 WHERE method_id=m;
 UPDATE food.recipe_inputs SET unit_id=grams WHERE method_id=powered;
 BEGIN
  UPDATE food.recipe_versions SET sealed_at=now() WHERE id=v;
  RAISE EXCEPTION 'Powered method accepted as manual';
 EXCEPTION WHEN check_violation THEN NULL; END;
 UPDATE food.recipe_methods SET no_appliance_method=false WHERE id=powered;
 IF food.method_equipment_compatible(h,m) THEN RAISE EXCEPTION 'Draft passed'; END IF;
 UPDATE food.recipe_versions SET sealed_at=now() WHERE id=v;
 IF NOT food.method_equipment_compatible(h,powered) THEN RAISE EXCEPTION 'Automatic rejected'; END IF;
 INSERT INTO household.equipment_settings(household_id,mode,revision) VALUES(h,'NO_APPLIANCES',1);
 IF NOT food.method_equipment_compatible(h,m) OR food.method_equipment_compatible(h,powered)
 THEN RAISE EXCEPTION 'Optional tool or required appliance evaluated incorrectly'; END IF;
 UPDATE household.equipment_settings SET mode='SELECTED_ONLY',revision=2 WHERE household_id=h;
 INSERT INTO household.equipment_items VALUES(h,blender);
 IF food.method_equipment_compatible(h,m) OR NOT food.method_equipment_compatible(h,powered)
 THEN RAISE EXCEPTION 'Wrong variant selected'; END IF;
 BEGIN
  DELETE FROM food.recipe_inputs WHERE method_id=m;
  RAISE EXCEPTION 'Sealed line deleted';
 EXCEPTION WHEN check_violation THEN NULL; END;
 BEGIN
  UPDATE food.recipe_versions SET title='Changed' WHERE id=v;
  RAISE EXCEPTION 'Sealed title edited';
 EXCEPTION WHEN check_violation THEN NULL; END;
 INSERT INTO food.recipe_versions(recipe_id,version_number,title,language) VALUES(r,2,'Test banana','en');
 PERFORM set_config('sk_test.recipe_version',v::text,true);
 PERFORM set_config('sk_test.recipe_method',m::text,true);
END $$;
SET CONSTRAINTS ALL IMMEDIATE;
