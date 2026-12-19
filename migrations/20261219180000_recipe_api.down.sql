LOCK TABLE food.recipe_requests IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM food.recipe_requests) THEN
 RAISE EXCEPTION 'Refusing to discard recipe replay history';
 END IF;
END $$;
DROP FUNCTION food.append_recipe(uuid,jsonb),food.recipe_document(uuid),food.recipe_visible(food.recipe_cards,uuid);
DROP VIEW food.v_recipe_summaries;
DROP TABLE food.recipe_requests;
