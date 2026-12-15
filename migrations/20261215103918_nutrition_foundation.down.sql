-- Development rollback. Back up populated nutrition tables before reverting.
-- Do not cascade into other modules or drop a potentially pre-existing schema.
DROP VIEW nutrition.v_eligible_profiles;
DROP VIEW food.v_eligible_ingredient_conversions;
DROP TABLE nutrition.nutrient_values;
DROP TABLE nutrition.nutrition_profiles;
DROP TABLE food.ingredient_conversions;
DROP TABLE nutrition.nutrients;
DROP TABLE nutrition.data_sources;

-- The existing foreign keys reject deletion if another module uses a new unit.
DELETE FROM food.units WHERE code IN ('MG','UG','KJ','KCAL');
ALTER TABLE grocery.item_types DROP CONSTRAINT fk_item_quantity_compatible;
ALTER TABLE grocery.item_types DROP COLUMN quantity_compatible;
ALTER TABLE food.units DROP CONSTRAINT uq_units_quantity_compatible;
ALTER TABLE food.units DROP COLUMN quantity_compatible;
ALTER TABLE food.units DROP CONSTRAINT units_factor_to_base_check;
ALTER TABLE food.units ADD CONSTRAINT units_factor_to_base_check CHECK (factor_to_base > 0);
ALTER TABLE food.units DROP CONSTRAINT units_dimension_check;
ALTER TABLE food.units ADD CONSTRAINT units_dimension_check CHECK (dimension IN ('MASS','VOLUME','COUNT'));
-- Leave the nutrition namespace intact, even if it was empty before this migration.
