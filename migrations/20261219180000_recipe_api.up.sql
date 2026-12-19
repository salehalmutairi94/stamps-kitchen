-- Store only digests of client keys and request bodies. Replay the original version.
CREATE TABLE food.recipe_requests(
 actor_id uuid NOT NULL REFERENCES identity.accounts(id),
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 input_hash bytea NOT NULL CHECK(octet_length(input_hash)=32),
 version_id uuid NOT NULL REFERENCES food.recipe_versions(id),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(actor_id,key_hash)
);
REVOKE ALL ON food.recipe_requests FROM PUBLIC;

-- Community publication is a separate workflow. Only curated editorial cards
-- are readable outside their household in this increment.
CREATE FUNCTION food.recipe_visible(c food.recipe_cards, actor uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT ((c).visibility='PUBLIC' AND (c).source='SK_EDITORIAL') OR
 ((c).visibility='FAMILY' AND EXISTS(SELECT FROM household.memberships m
 WHERE m.household_id=(c).household_id AND m.user_id=actor AND m.role IN ('OWNER','EDITOR')))
$$;

CREATE VIEW food.v_recipe_summaries AS
SELECT c.id,c.source,c.visibility,c.creator_id,c.household_id,v.id AS version_id,v.title,v.language,
 jsonb_build_object('id',c.id,'source',c.source,'title',v.title,'visibility',c.visibility,
 'version_id',v.id,'lifecycle_status','SEALED') AS summary
FROM food.recipe_cards c CROSS JOIN LATERAL (
 SELECT id,title,language FROM food.recipe_versions
 WHERE recipe_id=c.id AND sealed_at IS NOT NULL ORDER BY version_number DESC LIMIT 1
) v;

CREATE FUNCTION food.recipe_document(vid uuid) RETURNS jsonb
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT jsonb_build_object('id',v.id,'recipe_id',v.recipe_id,'version_number',v.version_number,
 'title',v.title,'language',v.language,'validation_status','SEALED','methods',(
 SELECT jsonb_agg(jsonb_build_object('id',m.id,'name',m.name,'base_servings',m.base_servings::text,
 'required_equipment_ids',k.required_ids,'optional_equipment_ids',k.optional_ids,
 'no_appliance_method',m.no_appliance_method,'preparation_minutes',m.preparation_minutes,
 'cooking_minutes',m.cooking_minutes,'validation_status',CASE WHEN k.valid_inputs AND k.valid_steps
 AND k.valid_tools THEN 'STRUCTURALLY_VALID' ELSE 'REVIEW_REQUIRED' END,
 'ingredients',(SELECT jsonb_agg(jsonb_build_object('ingredient_id',x.ingredient_id,
 'quantity',x.quantity::text,'unit_id',x.unit_id) ORDER BY x.line_no)
 FROM food.recipe_inputs x WHERE x.method_id=m.id),
 'steps',(SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object('order',s.step_no,
 'instruction',s.instruction,'duration_seconds',s.duration_seconds,'equipment_id',s.equipment_id))
 ORDER BY s.step_no) FROM food.recipe_steps s WHERE s.method_id=m.id)) ORDER BY m.id)
 FROM food.recipe_methods m JOIN food.v_recipe_method_checks k ON k.method_id=m.id
 WHERE m.version_id=v.id))
 FROM food.recipe_versions v WHERE v.id=vid AND v.sealed_at IS NOT NULL
$$;

-- The caller holds the household lock. The foundation trigger validates all methods at seal.
CREATE FUNCTION food.append_recipe(rid uuid, payload jsonb) RETURNS uuid
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE vid uuid; mid uuid; item jsonb; n integer;
BEGIN
 PERFORM 1 FROM food.recipe_cards WHERE id=rid FOR UPDATE;
 SELECT coalesce(max(version_number),0)+1 INTO n FROM food.recipe_versions WHERE recipe_id=rid;
 INSERT INTO food.recipe_versions(recipe_id,version_number,title,language,description)
 VALUES(rid,n,payload->>'title',payload->>'language',payload->>'description') RETURNING id INTO vid;
 INSERT INTO food.recipe_tags
 SELECT vid,c.id FROM (SELECT 'MEAL_TYPE' AS kind,value::uuid AS id FROM jsonb_array_elements_text(payload->'meal_type_ids')
 UNION ALL SELECT 'CUISINE',value::uuid FROM jsonb_array_elements_text(payload->'cuisine_ids')) t
 JOIN food.recipe_categories c ON c.id=t.id AND c.kind=t.kind;
 IF (SELECT count(*) FROM food.recipe_tags WHERE version_id=vid) <>
 jsonb_array_length(payload->'meal_type_ids')+coalesce(jsonb_array_length(payload->'cuisine_ids'),0)
 THEN RAISE EXCEPTION 'Invalid category' USING ERRCODE='23514'; END IF;
 FOR item IN SELECT value FROM jsonb_array_elements(payload->'methods') LOOP
  INSERT INTO food.recipe_methods(version_id,name,base_servings,preparation_minutes,cooking_minutes,no_appliance_method)
  VALUES(vid,item->>'name',(item->>'base_servings')::numeric,(item->>'preparation_minutes')::int,
  (item->>'cooking_minutes')::int,(item->>'no_appliance_method')::boolean) RETURNING id INTO mid;
  INSERT INTO food.recipe_inputs(version_id,method_id,line_no,ingredient_id,unit_id,quantity)
  SELECT vid,mid,ord::int,(x->>'ingredient_id')::uuid,(x->>'unit_id')::uuid,(x->>'quantity')::numeric
  FROM jsonb_array_elements(item->'ingredients') WITH ORDINALITY a(x,ord);
  INSERT INTO food.recipe_tools SELECT vid,mid,value::uuid,true FROM jsonb_array_elements_text(item->'required_equipment_ids')
  UNION ALL SELECT vid,mid,value::uuid,false FROM jsonb_array_elements_text(item->'optional_equipment_ids');
  INSERT INTO food.recipe_steps(version_id,method_id,step_no,instruction,duration_seconds,equipment_id)
  SELECT vid,mid,(x->>'order')::int,x->>'instruction',(x->>'duration_seconds')::int,(x->>'equipment_id')::uuid
  FROM jsonb_array_elements(item->'steps') a(x);
 END LOOP;
 UPDATE food.recipe_versions SET sealed_at=clock_timestamp() WHERE id=vid;
 RETURN vid;
END $$;
REVOKE ALL ON FUNCTION food.append_recipe(uuid,jsonb),food.recipe_document(uuid),food.recipe_visible(food.recipe_cards,uuid) FROM PUBLIC;
REVOKE ALL ON food.v_recipe_summaries FROM PUBLIC;
