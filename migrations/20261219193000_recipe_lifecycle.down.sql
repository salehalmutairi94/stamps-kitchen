LOCK TABLE food.recipe_cards,food.recipe_reviews,food.recipe_visibility_log IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM food.recipe_reviews) OR EXISTS(SELECT FROM food.recipe_visibility_log)
 OR EXISTS(SELECT FROM food.recipe_cards WHERE visibility='PRIVATE' AND source='COMMUNITY')
 THEN RAISE EXCEPTION 'Preserve private recipes and review history'; END IF;
END $$;
DROP TRIGGER lifecycle_seal ON food.recipe_versions;
DROP FUNCTION food.check_recipe_seal(),food.review_recipe(uuid,text,text),
 food.recipe_version_visible(food.recipe_cards,food.recipe_versions,uuid);
CREATE OR REPLACE FUNCTION food.recipe_visible(c food.recipe_cards, actor uuid) RETURNS boolean
LANGUAGE sql STABLE SET search_path=pg_catalog AS $$
 SELECT ((c).visibility='PUBLIC' AND (c).source='SK_EDITORIAL') OR
 ((c).visibility='FAMILY' AND EXISTS(SELECT FROM household.memberships m
 WHERE m.household_id=(c).household_id AND m.user_id=actor AND m.role IN ('OWNER','EDITOR')))
$$;

CREATE OR REPLACE VIEW food.v_recipe_summaries AS
SELECT c.id,c.source,c.visibility,c.creator_id,c.household_id,v.id AS version_id,v.title,v.language,
 jsonb_build_object('id',c.id,'source',c.source,'title',v.title,'visibility',c.visibility,
 'version_id',v.id,'lifecycle_status','SEALED') AS summary
FROM food.recipe_cards c CROSS JOIN LATERAL (
 SELECT id,title,language FROM food.recipe_versions
 WHERE recipe_id=c.id AND sealed_at IS NOT NULL ORDER BY version_number DESC LIMIT 1
) v;

ALTER TABLE food.recipe_cards DROP COLUMN review_id, DROP COLUMN shared_from, DROP COLUMN access_tag;
DROP TABLE food.recipe_reviews,food.recipe_visibility_log;
