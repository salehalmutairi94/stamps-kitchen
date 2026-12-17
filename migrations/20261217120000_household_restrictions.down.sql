LOCK TABLE household.restriction_versions,household.diet_entries,food.ingredient_rule_reviews,food.restriction_targets IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM household.restriction_versions) OR EXISTS(SELECT FROM food.ingredient_rule_reviews)
 OR (SELECT count(*) FROM food.restriction_targets)<>17 THEN
 RAISE EXCEPTION 'Refusing to drop saved dietary data';
 END IF;
END $$;
DROP FUNCTION household.ingredient_policy(uuid,uuid,uuid);
DROP TABLE household.diet_entries,household.restriction_versions,food.ingredient_rule_reviews,food.restriction_targets;
