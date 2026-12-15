-- Reverse dependency order; never use CASCADE to remove unrelated modules.
DROP VIEW food.v_active_ingredients;
DROP VIEW grocery.v_active_item_types;
DROP VIEW grocery.v_active_categories;
DROP TABLE food.ingredient_aliases;
DROP TABLE food.ingredients;
DROP TABLE grocery.item_type_aliases;
DROP TABLE grocery.item_types;
DROP TABLE grocery.product_categories;
DROP TABLE food.units;
DROP FUNCTION grocery.normalize_name(TEXT);
