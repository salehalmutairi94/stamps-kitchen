-- Development catalogue only. Each translation is its own stable card.
BEGIN;
DO $$
DECLARE a record; rid uuid; vid uuid; grams uuid; meal uuid; tools jsonb; lines jsonb; steps jsonb; doc jsonb;
BEGIN
 PERFORM pg_advisory_xact_lock(81920261219);
 SELECT id INTO STRICT grams FROM food.units WHERE code='G' AND active;
 FOR a IN SELECT * FROM (VALUES
 (1,'en','Apple and banana fruit bowl','SNACK',ARRAY['APPLE_RAW','BANANA_RAW'],ARRAY[160,180],
 ARRAY['KNIFE','CUTTING_BOARD','BOWL'],ARRAY['Wash and core the apple. Cut the flesh into small cubes.','Peel and slice the banana. Toss with the apple in a bowl and serve.']),
 (2,'ar-KW','سلطة تفاح وموز','SNACK',ARRAY['APPLE_RAW','BANANA_RAW'],ARRAY[160,180],
 ARRAY['KNIFE','CUTTING_BOARD','BOWL'],ARRAY['اغسل التفاح وشيل البذور وقطّعه مكعبات صغيرة.','قشّر الموز وقطّعه شرايح، واخلطه مع التفاح وقدّمه.']),
 (3,'en','Grated carrot with cumin','LUNCH',ARRAY['CARROT_RAW','CUMIN'],ARRAY[240,1],
 ARRAY['GRATER','BOWL'],ARRAY['Wash and trim the carrots. Grate into a bowl.','Sprinkle with ground cumin and toss to coat. Serve as a side.']),
 (4,'ar-KW','سلطة جزر بالكمون','LUNCH',ARRAY['CARROT_RAW','CUMIN'],ARRAY[240,1],
 ARRAY['GRATER','BOWL'],ARRAY['اغسل الجزر ونظّفه وابشره في وعاء.','رشّ الكمون المطحون وقلّب الجزر وقدّمه كطبق جانبي.']),
 (5,'en','Banana and carrot blend','SNACK',ARRAY['BANANA_RAW','CARROT_RAW'],ARRAY[240,80],
 ARRAY['BLENDER','GRATER'],ARRAY['Wash, trim and finely grate the carrots.','Peel the ripe bananas. Blend with the grated carrots until smooth. Divide between two cups.']),
 (6,'ar-KW','خليط موز وجزر','SNACK',ARRAY['BANANA_RAW','CARROT_RAW'],ARRAY[240,80],
 ARRAY['BLENDER','GRATER'],ARRAY['اغسل الجزر ونظّفه وابشره ناعم.','قشّر الموز الناضج واخلطه بالخلاط مع الجزر لين يصير ناعم. وزّعه على كوبين.'])
 ) s(idx,lang,title,occasion,foods,amounts,devices,instructions) LOOP
 rid:=('00800000-0000-4000-8000-'||lpad(a.idx::text,12,'0'))::uuid;
 SELECT id INTO STRICT meal FROM food.recipe_categories WHERE code=a.occasion AND kind='MEAL_TYPE';
 SELECT jsonb_agg(e.id ORDER BY e.id) INTO tools FROM food.equipment e WHERE e.active AND e.code=ANY(a.devices);
 SELECT jsonb_agg(jsonb_build_object('ingredient_id',i.id,'quantity',q.amount::text,'unit_id',grams) ORDER BY q.ord)
 INTO lines FROM unnest(a.foods,a.amounts) WITH ORDINALITY q(code,amount,ord) JOIN food.v_active_ingredients i ON i.code=q.code;
 IF jsonb_array_length(tools) IS DISTINCT FROM cardinality(a.devices) OR jsonb_array_length(lines) IS DISTINCT FROM cardinality(a.foods)
 THEN RAISE EXCEPTION 'Missing starter dependencies'; END IF;
 SELECT jsonb_agg(jsonb_build_object('order',ord,'instruction',instruction) ORDER BY ord) INTO steps
 FROM unnest(a.instructions) WITH ORDINALITY q(instruction,ord);
 doc:=jsonb_build_object('title',a.title,'language',a.lang,'meal_type_ids',jsonb_build_array(meal),
 'methods',jsonb_build_array(jsonb_build_object('name',a.title,'base_servings','2','preparation_minutes',5,
 'cooking_minutes',0,'no_appliance_method',a.idx<5,'required_equipment_ids',tools,'optional_equipment_ids','[]'::jsonb,
 'ingredients',lines,'steps',steps)));
 IF EXISTS(SELECT FROM food.recipe_cards WHERE id=rid) THEN
  SELECT v.id INTO STRICT vid FROM food.recipe_cards c JOIN food.recipe_versions v ON v.recipe_id=c.id
  WHERE c.id=rid AND c.source='SK_EDITORIAL' AND c.visibility='PUBLIC' AND c.household_id IS NULL AND c.creator_id IS NULL
  AND v.version_number=1 AND v.sealed_at IS NOT NULL AND v.language=a.lang AND v.title=a.title;
  IF (food.recipe_document(vid)->'methods'->0)-'id'-'validation_status' IS DISTINCT FROM doc->'methods'->0
  OR (SELECT count(*) FROM food.recipe_methods WHERE version_id=vid)<>1
  OR NOT EXISTS(SELECT FROM food.recipe_tags WHERE version_id=vid AND category_id=meal)
  THEN RAISE EXCEPTION 'Starter recipe differs from fixture'; END IF;
 ELSE
  INSERT INTO food.recipe_cards(id,visibility,source) VALUES(rid,'PUBLIC','SK_EDITORIAL');
  PERFORM food.append_recipe(rid,doc);
 END IF;
 END LOOP;
END $$;
COMMIT;
