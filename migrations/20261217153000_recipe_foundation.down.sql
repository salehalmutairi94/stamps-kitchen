LOCK TABLE food.recipe_cards,food.recipe_categories IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM food.recipe_cards) OR (SELECT count(*) FROM food.recipe_categories)<>14 THEN
 RAISE EXCEPTION 'Refusing to discard recipes or a changed category count';
 END IF;
END $$;
DROP FUNCTION food.method_equipment_compatible(uuid,uuid);
DROP VIEW food.v_recipe_method_checks;
DROP TABLE food.recipe_steps,food.recipe_tools,food.recipe_inputs,food.recipe_methods,food.recipe_tags,
 food.recipe_versions,food.recipe_cards,food.recipe_categories;
DROP FUNCTION food.guard_recipe_version(),food.touch_recipe_version();
