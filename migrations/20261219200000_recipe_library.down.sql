LOCK TABLE food.saved_recipes,food.recipe_collections,food.collection_recipes,food.recipe_origins,food.recipe_links IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM food.saved_recipes) OR EXISTS(SELECT FROM food.recipe_collections)
 OR EXISTS(SELECT FROM food.recipe_origins) OR EXISTS(SELECT FROM food.recipe_links)
 THEN RAISE EXCEPTION 'Preserve existing recipe library and link history'; END IF;
END $$;
DROP TRIGGER expire_member_links ON household.memberships;
DROP TRIGGER expire_recipe_links ON food.recipe_cards;
DROP FUNCTION food.expire_recipe_links(),food.expire_member_links(),
 food.collection_visible(food.recipe_collections,uuid),food.collection_json(food.recipe_collections),
 food.copy_recipe(uuid,uuid,uuid,text);
DROP TABLE food.collection_recipes,food.recipe_collections,food.saved_recipes,food.recipe_origins,food.recipe_links;
