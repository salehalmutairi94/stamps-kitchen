-- A recipe has a stable identity. Each version is authored in one API language.
CREATE TABLE food.recipe_categories(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 kind text NOT NULL CHECK(kind IN ('MEAL_TYPE','CUISINE')),
 code text NOT NULL UNIQUE,
 name_ar text NOT NULL CHECK(btrim(name_ar)<>''),
 name_en text NOT NULL CHECK(btrim(name_en)<>'')
);
INSERT INTO food.recipe_categories(kind,code,name_ar,name_en) VALUES
('MEAL_TYPE','BREAKFAST','ريوق','Breakfast'),
('MEAL_TYPE','LUNCH','غدا','Lunch'),
('MEAL_TYPE','DINNER','عشا','Dinner'),
('MEAL_TYPE','SNACK','وجبة خفيفة','Snack'),
('CUISINE','KUWAITI','كويتي','Kuwaiti'),
('CUISINE','GULF','خليجي','Gulf'),
('CUISINE','LEVANTINE','شامي','Levantine'),
('CUISINE','EGYPTIAN','مصري','Egyptian'),
('CUISINE','INDIAN','هندي','Indian'),
('CUISINE','PERSIAN','إيراني','Persian'),
('CUISINE','TURKISH','تركي','Turkish'),
('CUISINE','ITALIAN','إيطالي','Italian'),
('CUISINE','EAST_ASIAN','شرق آسيوي','East Asian'),
('CUISINE','INTERNATIONAL','عالمي','International');

CREATE TABLE food.recipe_cards(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 creator_id uuid REFERENCES identity.accounts(id),
 household_id uuid REFERENCES household.households(id),
 visibility text NOT NULL DEFAULT 'PRIVATE' CHECK(visibility IN ('PRIVATE','FAMILY','PUBLIC')),
 source text NOT NULL CHECK(source IN ('SK_EDITORIAL','COMMUNITY','AI_GENERATED','ADAPTED')),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 CHECK(source='SK_EDITORIAL' OR creator_id IS NOT NULL),
 CHECK(visibility<>'FAMILY' OR household_id IS NOT NULL)
);
CREATE TABLE food.recipe_versions(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 recipe_id uuid NOT NULL REFERENCES food.recipe_cards(id),
 version_number integer NOT NULL CHECK(version_number>0),
 title text NOT NULL CHECK(title ~ '[^[:space:]]'),
 language text NOT NULL CHECK(language IN ('ar-KW','en')),
 description text,
 revision bigint NOT NULL DEFAULT 1 CHECK(revision>0),
 sealed_at timestamptz,
 UNIQUE(recipe_id,version_number)
);
CREATE TABLE food.recipe_tags(
 version_id uuid NOT NULL REFERENCES food.recipe_versions(id),
 category_id uuid NOT NULL REFERENCES food.recipe_categories(id),
 PRIMARY KEY(version_id,category_id)
);
CREATE TABLE food.recipe_methods(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 version_id uuid NOT NULL REFERENCES food.recipe_versions(id),
 name text NOT NULL CHECK(name ~ '[^[:space:]]'),
 base_servings numeric NOT NULL CHECK(base_servings>0 AND base_servings<1000000 AND scale(base_servings)<=6),
 preparation_minutes integer NOT NULL CHECK(preparation_minutes BETWEEN 0 AND 1440),
 cooking_minutes integer NOT NULL CHECK(cooking_minutes BETWEEN 0 AND 1440),
 no_appliance_method boolean NOT NULL,
 UNIQUE(version_id,id)
);
CREATE TABLE food.recipe_inputs(
 version_id uuid NOT NULL,
 method_id uuid NOT NULL,
 line_no integer NOT NULL CHECK(line_no>0),
 ingredient_id uuid NOT NULL REFERENCES food.ingredients(id),
 unit_id uuid NOT NULL REFERENCES food.units(id),
 quantity numeric NOT NULL CHECK(quantity>0 AND quantity<1000000000 AND scale(quantity)<=6),
 PRIMARY KEY(method_id,line_no),
 FOREIGN KEY(version_id,method_id) REFERENCES food.recipe_methods(version_id,id)
);
CREATE TABLE food.recipe_tools(
 version_id uuid NOT NULL,
 method_id uuid NOT NULL,
 equipment_id uuid NOT NULL REFERENCES food.equipment(id),
 required boolean NOT NULL,
 PRIMARY KEY(method_id,equipment_id),
 FOREIGN KEY(version_id,method_id) REFERENCES food.recipe_methods(version_id,id)
);
CREATE TABLE food.recipe_steps(
 version_id uuid NOT NULL,
 method_id uuid NOT NULL,
 step_no integer NOT NULL CHECK(step_no BETWEEN 1 AND 200),
 instruction text NOT NULL CHECK(instruction ~ '[^[:space:]]'),
 duration_seconds integer CHECK(duration_seconds>=0),
 equipment_id uuid,
 PRIMARY KEY(method_id,step_no),
 FOREIGN KEY(version_id,method_id) REFERENCES food.recipe_methods(version_id,id),
 FOREIGN KEY(method_id,equipment_id) REFERENCES food.recipe_tools(method_id,equipment_id)
);

-- Structural eligibility only. No assumption of food safety or publication rights.
CREATE VIEW food.v_recipe_method_checks AS
SELECT m.id AS method_id,m.version_id,
 ARRAY(SELECT t.equipment_id FROM food.recipe_tools t WHERE t.method_id=m.id AND t.required ORDER BY t.equipment_id) AS required_ids,
 ARRAY(SELECT t.equipment_id FROM food.recipe_tools t WHERE t.method_id=m.id AND NOT t.required ORDER BY t.equipment_id) AS optional_ids,
 EXISTS(SELECT FROM food.recipe_inputs x WHERE x.method_id=m.id)
 AND NOT EXISTS(
 SELECT FROM food.recipe_inputs x JOIN food.ingredients i ON i.id=x.ingredient_id
 JOIN food.units u ON u.id=x.unit_id
 LEFT JOIN food.v_active_ingredients a ON a.id=i.id
 WHERE x.method_id=m.id AND (a.id IS NULL OR NOT u.active OR
 (u.dimension<>i.base_dimension AND NOT EXISTS(
 SELECT FROM food.v_eligible_ingredient_conversions c WHERE c.ingredient_id=i.id
 AND c.from_unit_id=u.id AND c.to_unit_id=i.base_unit_id)))) AS valid_inputs,
 (SELECT count(*)>0 AND min(step_no)=1 AND count(*)=max(step_no)
  FROM food.recipe_steps s WHERE s.method_id=m.id)
 AND NOT EXISTS(SELECT FROM food.recipe_steps s JOIN food.recipe_tools t
 ON t.method_id=s.method_id AND t.equipment_id=s.equipment_id
 WHERE s.method_id=m.id AND NOT t.required) AS valid_steps,
 NOT EXISTS(SELECT FROM food.recipe_tools t JOIN food.equipment e ON e.id=t.equipment_id
 WHERE t.method_id=m.id AND (NOT e.active OR (m.no_appliance_method AND t.required AND e.is_powered))) AS valid_tools
FROM food.recipe_methods m;

-- Every child mutation touches the parent. A seal and an edit cannot both
-- succeed against the same revision. Moving children across versions is forbidden.
CREATE FUNCTION food.touch_recipe_version() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE v uuid;
BEGIN
 IF TG_OP='UPDATE' AND OLD.version_id<>NEW.version_id THEN
  RAISE EXCEPTION 'Version identity cannot change' USING ERRCODE='23514';
 END IF;
 IF TG_OP='DELETE' THEN v:=OLD.version_id; ELSE v:=NEW.version_id; END IF;
 UPDATE food.recipe_versions SET revision=revision+1 WHERE id=v AND sealed_at IS NULL;
 IF NOT FOUND THEN RAISE EXCEPTION 'Missing or sealed recipe version' USING ERRCODE='23514'; END IF;
 IF TG_OP='DELETE' THEN RETURN OLD; END IF;
 RETURN NEW;
END $$;
CREATE FUNCTION food.guard_recipe_version() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 IF TG_OP='INSERT' THEN
  IF NEW.sealed_at IS NOT NULL THEN RAISE EXCEPTION 'Start with a draft' USING ERRCODE='23514'; END IF;
  NEW.revision:=1;
  RETURN NEW;
 END IF;
 IF OLD.sealed_at IS NOT NULL THEN RAISE EXCEPTION 'Sealed version is immutable' USING ERRCODE='23514'; END IF;
 IF TG_OP='DELETE' THEN RETURN OLD; END IF;
 IF (NEW.id,NEW.recipe_id,NEW.version_number) IS DISTINCT FROM (OLD.id,OLD.recipe_id,OLD.version_number)
 THEN RAISE EXCEPTION 'Immutable recipe identity' USING ERRCODE='23514'; END IF;
 NEW.revision:=OLD.revision+1;
 IF NEW.sealed_at IS NOT NULL THEN
  IF NOT EXISTS(SELECT FROM food.recipe_tags t JOIN food.recipe_categories c ON t.category_id=c.id
    WHERE t.version_id=OLD.id AND c.kind='MEAL_TYPE')
    OR NOT EXISTS(SELECT FROM food.recipe_methods WHERE version_id=OLD.id)
    OR EXISTS(SELECT FROM food.v_recipe_method_checks WHERE version_id=OLD.id
    AND NOT(valid_inputs AND valid_steps AND valid_tools))
  THEN RAISE EXCEPTION 'Incomplete or inconsistent recipe' USING ERRCODE='23514'; END IF;
  NEW.sealed_at:=clock_timestamp();
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER recipe_version_guard BEFORE INSERT OR UPDATE OR DELETE ON food.recipe_versions
 FOR EACH ROW EXECUTE FUNCTION food.guard_recipe_version();
DO $$
DECLARE rel text;
BEGIN
 FOREACH rel IN ARRAY ARRAY['recipe_tags','recipe_methods','recipe_inputs','recipe_tools','recipe_steps'] LOOP
  EXECUTE format('CREATE TRIGGER touch_version BEFORE INSERT OR UPDATE OR DELETE ON food.%I FOR EACH ROW EXECUTE FUNCTION food.touch_recipe_version()',rel);
 END LOOP;
END $$;

-- Recheck live source and equipment eligibility even after a structural seal.
CREATE FUNCTION food.method_equipment_compatible(h uuid,m uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT EXISTS(SELECT FROM food.v_recipe_method_checks c JOIN food.recipe_versions v ON v.id=c.version_id
 WHERE c.method_id=m AND v.sealed_at IS NOT NULL AND c.valid_inputs AND c.valid_steps AND c.valid_tools
 AND household.equipment_compatible(h,c.required_ids))
$$;
REVOKE ALL ON food.recipe_cards,food.recipe_versions,food.recipe_categories,food.recipe_tags,
 food.recipe_methods,food.recipe_inputs,food.recipe_tools,food.recipe_steps,food.v_recipe_method_checks FROM PUBLIC;
REVOKE ALL ON FUNCTION food.method_equipment_compatible(uuid,uuid),food.guard_recipe_version(),food.touch_recipe_version() FROM PUBLIC;
