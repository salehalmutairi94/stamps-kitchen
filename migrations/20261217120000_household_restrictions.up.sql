-- Lookup labels only. No ingredient or product compatibility is inferred.
CREATE TABLE food.restriction_targets (
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 kind text NOT NULL CHECK(kind IN ('ALLERGEN','DIETARY_RULE')),
 code text NOT NULL UNIQUE,
 name_en text NOT NULL,
 name_ar text NOT NULL,
 UNIQUE(kind,id)
);
INSERT INTO food.restriction_targets(kind,code,name_en,name_ar) VALUES
('ALLERGEN','MILK','Milk','الحليب'),
('ALLERGEN','EGG','Egg','البيض'),
('ALLERGEN','PEANUT','Peanut','الفول السوداني'),
('ALLERGEN','TREE_NUTS','Tree nuts','المكسرات الشجرية'),
('ALLERGEN','WHEAT','Wheat','القمح'),
('ALLERGEN','SOY','Soy','الصويا'),
('ALLERGEN','FISH','Fish','السمك'),
('ALLERGEN','CRUSTACEANS','Crustaceans','القشريات'),
('ALLERGEN','MOLLUSCS','Molluscs','الرخويات'),
('ALLERGEN','SESAME','Sesame','السمسم'),
('ALLERGEN','CELERY','Celery','الكرفس'),
('ALLERGEN','MUSTARD','Mustard','الخردل'),
('ALLERGEN','LUPIN','Lupin','الترمس'),
('DIETARY_RULE','VEGETARIAN','Vegetarian','نباتي'),
('DIETARY_RULE','VEGAN','Vegan','نباتي صرف'),
('DIETARY_RULE','HALAL','Halal','حلال'),
('DIETARY_RULE','GLUTEN_FREE','Gluten-free','خالٍ من الغلوتين');

CREATE TABLE household.restriction_versions(
 household_id uuid PRIMARY KEY REFERENCES household.households(id),
 revision bigint NOT NULL CHECK(revision>0)
);
CREATE TABLE household.diet_entries(
 household_id uuid NOT NULL REFERENCES household.restriction_versions(household_id),
 ordinal_no integer NOT NULL CHECK(ordinal_no>=0),
 diner_id uuid,
 kind text NOT NULL CHECK(kind IN ('LIKE','AVOID','INGREDIENT','ALLERGEN','DIETARY_RULE','CUSTOM')),
 ingredient_id uuid REFERENCES food.ingredients(id),
 target_id uuid,
 custom_text text,
 PRIMARY KEY(household_id,ordinal_no),
 FOREIGN KEY(household_id,diner_id) REFERENCES household.diners(household_id,id) ON DELETE RESTRICT,
 FOREIGN KEY(kind,target_id) REFERENCES food.restriction_targets(kind,id),
 CHECK((kind IN ('LIKE','AVOID','INGREDIENT'))=(ingredient_id IS NOT NULL)),
 CHECK((kind IN ('ALLERGEN','DIETARY_RULE'))=(target_id IS NOT NULL)),
 CHECK((kind='CUSTOM')=(custom_text IS NOT NULL)),
 CHECK(custom_text IS NULL OR (char_length(custom_text) BETWEEN 1 AND 200 AND custom_text ~ '[^[:space:]]' AND custom_text !~ '[[:cntrl:]]'))
);
CREATE UNIQUE INDEX diet_preference_once ON household.diet_entries(household_id,diner_id,ingredient_id)
 NULLS NOT DISTINCT WHERE kind IN ('LIKE','AVOID');
CREATE UNIQUE INDEX diet_restriction_once ON household.diet_entries(household_id,diner_id,kind,ingredient_id,target_id,custom_text)
 NULLS NOT DISTINCT WHERE kind NOT IN ('LIKE','AVOID');
CREATE INDEX diet_by_diner ON household.diet_entries(household_id,diner_id);

-- Only reviewed decisions may be inserted. No seed guesses.
CREATE TABLE food.ingredient_rule_reviews(
 ingredient_id uuid NOT NULL REFERENCES food.ingredients(id),
 target_id uuid NOT NULL REFERENCES food.restriction_targets(id),
 decision text NOT NULL CHECK(decision IN ('EXCLUDE','CLEAR')),
 evidence text NOT NULL CHECK(btrim(evidence)<>''),
 reviewed_at timestamptz NOT NULL DEFAULT now(),
 PRIMARY KEY(ingredient_id,target_id)
);
-- Evaluate one diner. NULL means the whole household, including every diner.
CREATE FUNCTION household.ingredient_policy(h uuid,d uuid,i uuid) RETURNS text
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT CASE
 WHEN NOT EXISTS(SELECT FROM household.households WHERE id=h)
 OR (d IS NOT NULL AND NOT EXISTS(SELECT FROM household.diners WHERE household_id=h AND id=d))
 OR NOT EXISTS(SELECT FROM food.v_active_ingredients WHERE id=i) THEN 'UNRESOLVED'
 WHEN bool_or((e.kind='INGREDIENT' AND e.ingredient_id=i) OR r.decision='EXCLUDE') THEN 'EXCLUDE'
 WHEN bool_or(e.kind='CUSTOM' OR (e.target_id IS NOT NULL AND r.decision IS NULL)) THEN 'UNRESOLVED'
 WHEN bool_or(e.kind='AVOID' AND e.ingredient_id=i) THEN 'AVOID'
 WHEN bool_or(e.kind='LIKE' AND e.ingredient_id=i) THEN 'LIKE'
 ELSE 'NEUTRAL' END
 FROM household.diet_entries e LEFT JOIN food.ingredient_rule_reviews r
 ON r.target_id=e.target_id AND r.ingredient_id=i
 WHERE e.household_id=h AND (d IS NULL OR e.diner_id IS NULL OR e.diner_id=d)
$$;
REVOKE ALL ON FUNCTION household.ingredient_policy(uuid,uuid,uuid) FROM PUBLIC;
REVOKE ALL ON food.restriction_targets,food.ingredient_rule_reviews,household.restriction_versions,household.diet_entries FROM PUBLIC;
