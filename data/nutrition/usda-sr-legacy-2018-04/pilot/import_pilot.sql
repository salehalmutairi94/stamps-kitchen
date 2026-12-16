\set ON_ERROR_STOP on
\if :{?apply}
\else
  \set apply false
\endif
BEGIN;
-- Restrict to the known local development database and login.
DO $$ BEGIN
  IF current_database() <> 'stamps_kitchen' OR current_user <> 'sk_dev' THEN
    RAISE EXCEPTION 'Local Stamps Kitchen development database required';
  END IF;
END $$;
-- Serialize writes and prevent changes to the definitions during this import.
LOCK TABLE nutrition.data_sources, nutrition.nutrition_profiles,
  nutrition.nutrient_values, food.ingredient_conversions IN SHARE ROW EXCLUSIVE MODE;
LOCK TABLE food.ingredients, food.units, nutrition.nutrients IN SHARE MODE;
CREATE TEMP TABLE pilot_food (ingredient_code text PRIMARY KEY,
  source_ref text NOT NULL, prep text NOT NULL) ON COMMIT DROP;
INSERT INTO pilot_food VALUES
    ('BANANA_RAW', 'FDC:173944', 'RAW'),
    ('CARROT_RAW', 'FDC:170393', 'RAW'),
    ('EGG_WHOLE_RAW', 'FDC:171287', 'RAW'),
    ('LENTILS_DRY', 'FDC:172420', 'DRY'),
    ('CUMIN', 'FDC:170923', 'AS_SOLD');
CREATE TEMP TABLE pilot_value (ingredient_code text REFERENCES pilot_food,
  nutrient_code text, unit_code text NOT NULL, amount numeric(18,6),
  coverage text NOT NULL, PRIMARY KEY (ingredient_code,nutrient_code),
  CHECK ((amount IS NULL) = (coverage = 'UNKNOWN'))) ON COMMIT DROP;
INSERT INTO pilot_value VALUES
    ('BANANA_RAW', 'ENERGY_KCAL', 'KCAL', 89, 'COMPLETE'),
    ('BANANA_RAW', 'ENERGY_KJ', 'KJ', 371, 'COMPLETE'),
    ('BANANA_RAW', 'PROTEIN', 'G', 1.09, 'COMPLETE'),
    ('BANANA_RAW', 'CARBOHYDRATE', 'G', 22.84, 'COMPLETE'),
    ('BANANA_RAW', 'FAT', 'G', 0.33, 'COMPLETE'),
    ('BANANA_RAW', 'SATURATED_FAT', 'G', 0.112, 'COMPLETE'),
    ('BANANA_RAW', 'MONOUNSATURATED_FAT', 'G', 0.032, 'COMPLETE'),
    ('BANANA_RAW', 'POLYUNSATURATED_FAT', 'G', 0.073, 'COMPLETE'),
    ('BANANA_RAW', 'TRANS_FAT', 'G', 0, 'COMPLETE'),
    ('BANANA_RAW', 'FIBRE', 'G', 2.6, 'COMPLETE'),
    ('BANANA_RAW', 'TOTAL_SUGAR', 'G', 12.23, 'COMPLETE'),
    ('BANANA_RAW', 'SODIUM', 'MG', 1, 'COMPLETE'),
    ('BANANA_RAW', 'POTASSIUM', 'MG', 358, 'COMPLETE'),
    ('BANANA_RAW', 'CALCIUM', 'MG', 5, 'COMPLETE'),
    ('BANANA_RAW', 'IRON', 'MG', 0.26, 'COMPLETE'),
    ('BANANA_RAW', 'MAGNESIUM', 'MG', 27, 'COMPLETE'),
    ('BANANA_RAW', 'PHOSPHORUS', 'MG', 22, 'COMPLETE'),
    ('BANANA_RAW', 'ZINC', 'MG', 0.15, 'COMPLETE'),
    ('BANANA_RAW', 'SELENIUM', 'UG', 1, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_A_RAE', 'UG', 3, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_C', 'MG', 8.7, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_D', 'UG', 0, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_E_ALPHA', 'MG', 0.1, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_K', 'UG', NULL, 'UNKNOWN'),
    ('BANANA_RAW', 'VITAMIN_B1', 'MG', 0.031, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_B2', 'MG', 0.073, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_B3', 'MG', 0.665, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_B5', 'MG', 0.334, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_B6', 'MG', 0.367, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_B7', 'UG', NULL, 'UNKNOWN'),
    ('BANANA_RAW', 'FOLATE_DFE', 'UG', 20, 'COMPLETE'),
    ('BANANA_RAW', 'VITAMIN_B12', 'UG', 0, 'COMPLETE'),
    ('BANANA_RAW', 'CHOLESTEROL', 'MG', 0, 'COMPLETE'),
    ('BANANA_RAW', 'WATER', 'G', 74.91, 'COMPLETE'),
    ('CARROT_RAW', 'ENERGY_KCAL', 'KCAL', 41, 'COMPLETE'),
    ('CARROT_RAW', 'ENERGY_KJ', 'KJ', 173, 'COMPLETE'),
    ('CARROT_RAW', 'PROTEIN', 'G', 0.93, 'COMPLETE'),
    ('CARROT_RAW', 'CARBOHYDRATE', 'G', 9.58, 'COMPLETE'),
    ('CARROT_RAW', 'FAT', 'G', 0.24, 'COMPLETE'),
    ('CARROT_RAW', 'SATURATED_FAT', 'G', 0.032, 'COMPLETE'),
    ('CARROT_RAW', 'MONOUNSATURATED_FAT', 'G', 0.012, 'COMPLETE'),
    ('CARROT_RAW', 'POLYUNSATURATED_FAT', 'G', 0.102, 'COMPLETE'),
    ('CARROT_RAW', 'TRANS_FAT', 'G', 0, 'COMPLETE'),
    ('CARROT_RAW', 'FIBRE', 'G', 2.8, 'COMPLETE'),
    ('CARROT_RAW', 'TOTAL_SUGAR', 'G', 4.74, 'COMPLETE'),
    ('CARROT_RAW', 'SODIUM', 'MG', 69, 'COMPLETE'),
    ('CARROT_RAW', 'POTASSIUM', 'MG', 320, 'COMPLETE'),
    ('CARROT_RAW', 'CALCIUM', 'MG', 33, 'COMPLETE'),
    ('CARROT_RAW', 'IRON', 'MG', 0.3, 'COMPLETE'),
    ('CARROT_RAW', 'MAGNESIUM', 'MG', 12, 'COMPLETE'),
    ('CARROT_RAW', 'PHOSPHORUS', 'MG', 35, 'COMPLETE'),
    ('CARROT_RAW', 'ZINC', 'MG', 0.24, 'COMPLETE'),
    ('CARROT_RAW', 'SELENIUM', 'UG', 0.1, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_A_RAE', 'UG', 835, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_C', 'MG', 5.9, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_D', 'UG', 0, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_E_ALPHA', 'MG', 0.66, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_K', 'UG', NULL, 'UNKNOWN'),
    ('CARROT_RAW', 'VITAMIN_B1', 'MG', 0.066, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_B2', 'MG', 0.058, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_B3', 'MG', 0.983, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_B5', 'MG', 0.273, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_B6', 'MG', 0.138, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_B7', 'UG', NULL, 'UNKNOWN'),
    ('CARROT_RAW', 'FOLATE_DFE', 'UG', 19, 'COMPLETE'),
    ('CARROT_RAW', 'VITAMIN_B12', 'UG', 0, 'COMPLETE'),
    ('CARROT_RAW', 'CHOLESTEROL', 'MG', 0, 'COMPLETE'),
    ('CARROT_RAW', 'WATER', 'G', 88.29, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'ENERGY_KCAL', 'KCAL', 143, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'ENERGY_KJ', 'KJ', 599, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'PROTEIN', 'G', 12.56, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'CARBOHYDRATE', 'G', 0.72, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'FAT', 'G', 9.51, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'SATURATED_FAT', 'G', 3.126, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'MONOUNSATURATED_FAT', 'G', 3.658, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'POLYUNSATURATED_FAT', 'G', 1.911, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'TRANS_FAT', 'G', 0.038, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'FIBRE', 'G', 0, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'TOTAL_SUGAR', 'G', 0.37, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'SODIUM', 'MG', 142, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'POTASSIUM', 'MG', 138, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'CALCIUM', 'MG', 56, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'IRON', 'MG', 1.75, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'MAGNESIUM', 'MG', 12, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'PHOSPHORUS', 'MG', 198, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'ZINC', 'MG', 1.29, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'SELENIUM', 'UG', 30.7, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_A_RAE', 'UG', 160, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_C', 'MG', 0, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_D', 'UG', 2, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_E_ALPHA', 'MG', 1.05, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_K', 'UG', NULL, 'UNKNOWN'),
    ('EGG_WHOLE_RAW', 'VITAMIN_B1', 'MG', 0.04, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_B2', 'MG', 0.457, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_B3', 'MG', 0.075, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_B5', 'MG', 1.533, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_B6', 'MG', 0.17, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_B7', 'UG', NULL, 'UNKNOWN'),
    ('EGG_WHOLE_RAW', 'FOLATE_DFE', 'UG', 47, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'VITAMIN_B12', 'UG', 0.89, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'CHOLESTEROL', 'MG', 372, 'COMPLETE'),
    ('EGG_WHOLE_RAW', 'WATER', 'G', 76.15, 'COMPLETE'),
    ('LENTILS_DRY', 'ENERGY_KCAL', 'KCAL', 352, 'COMPLETE'),
    ('LENTILS_DRY', 'ENERGY_KJ', 'KJ', 1473, 'COMPLETE'),
    ('LENTILS_DRY', 'PROTEIN', 'G', 24.63, 'COMPLETE'),
    ('LENTILS_DRY', 'CARBOHYDRATE', 'G', 63.35, 'COMPLETE'),
    ('LENTILS_DRY', 'FAT', 'G', 1.06, 'COMPLETE'),
    ('LENTILS_DRY', 'SATURATED_FAT', 'G', 0.154, 'COMPLETE'),
    ('LENTILS_DRY', 'MONOUNSATURATED_FAT', 'G', 0.193, 'COMPLETE'),
    ('LENTILS_DRY', 'POLYUNSATURATED_FAT', 'G', 0.526, 'COMPLETE'),
    ('LENTILS_DRY', 'TRANS_FAT', 'G', 0, 'COMPLETE'),
    ('LENTILS_DRY', 'FIBRE', 'G', 10.7, 'COMPLETE'),
    ('LENTILS_DRY', 'TOTAL_SUGAR', 'G', 2.03, 'COMPLETE'),
    ('LENTILS_DRY', 'SODIUM', 'MG', 6, 'COMPLETE'),
    ('LENTILS_DRY', 'POTASSIUM', 'MG', 677, 'COMPLETE'),
    ('LENTILS_DRY', 'CALCIUM', 'MG', 35, 'COMPLETE'),
    ('LENTILS_DRY', 'IRON', 'MG', 6.51, 'COMPLETE'),
    ('LENTILS_DRY', 'MAGNESIUM', 'MG', 47, 'COMPLETE'),
    ('LENTILS_DRY', 'PHOSPHORUS', 'MG', 281, 'COMPLETE'),
    ('LENTILS_DRY', 'ZINC', 'MG', 3.27, 'COMPLETE'),
    ('LENTILS_DRY', 'SELENIUM', 'UG', 0.1, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_A_RAE', 'UG', 2, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_C', 'MG', 4.5, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_D', 'UG', 0, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_E_ALPHA', 'MG', 0.49, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_K', 'UG', NULL, 'UNKNOWN'),
    ('LENTILS_DRY', 'VITAMIN_B1', 'MG', 0.873, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_B2', 'MG', 0.211, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_B3', 'MG', 2.605, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_B5', 'MG', 2.14, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_B6', 'MG', 0.54, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_B7', 'UG', NULL, 'UNKNOWN'),
    ('LENTILS_DRY', 'FOLATE_DFE', 'UG', 479, 'COMPLETE'),
    ('LENTILS_DRY', 'VITAMIN_B12', 'UG', 0, 'COMPLETE'),
    ('LENTILS_DRY', 'CHOLESTEROL', 'MG', 0, 'COMPLETE'),
    ('LENTILS_DRY', 'WATER', 'G', 8.26, 'COMPLETE'),
    ('CUMIN', 'ENERGY_KCAL', 'KCAL', 375, 'COMPLETE'),
    ('CUMIN', 'ENERGY_KJ', 'KJ', 1567, 'COMPLETE'),
    ('CUMIN', 'PROTEIN', 'G', 17.81, 'COMPLETE'),
    ('CUMIN', 'CARBOHYDRATE', 'G', 44.24, 'COMPLETE'),
    ('CUMIN', 'FAT', 'G', 22.27, 'COMPLETE'),
    ('CUMIN', 'SATURATED_FAT', 'G', 1.535, 'COMPLETE'),
    ('CUMIN', 'MONOUNSATURATED_FAT', 'G', 14.04, 'COMPLETE'),
    ('CUMIN', 'POLYUNSATURATED_FAT', 'G', 3.279, 'COMPLETE'),
    ('CUMIN', 'TRANS_FAT', 'G', NULL, 'UNKNOWN'),
    ('CUMIN', 'FIBRE', 'G', 10.5, 'COMPLETE'),
    ('CUMIN', 'TOTAL_SUGAR', 'G', 2.25, 'COMPLETE'),
    ('CUMIN', 'SODIUM', 'MG', 168, 'COMPLETE'),
    ('CUMIN', 'POTASSIUM', 'MG', 1788, 'COMPLETE'),
    ('CUMIN', 'CALCIUM', 'MG', 931, 'COMPLETE'),
    ('CUMIN', 'IRON', 'MG', 66.36, 'COMPLETE'),
    ('CUMIN', 'MAGNESIUM', 'MG', 366, 'COMPLETE'),
    ('CUMIN', 'PHOSPHORUS', 'MG', 499, 'COMPLETE'),
    ('CUMIN', 'ZINC', 'MG', 4.8, 'COMPLETE'),
    ('CUMIN', 'SELENIUM', 'UG', 5.2, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_A_RAE', 'UG', 64, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_C', 'MG', 7.7, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_D', 'UG', 0, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_E_ALPHA', 'MG', 3.33, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_K', 'UG', NULL, 'UNKNOWN'),
    ('CUMIN', 'VITAMIN_B1', 'MG', 0.628, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_B2', 'MG', 0.327, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_B3', 'MG', 4.579, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_B5', 'MG', NULL, 'UNKNOWN'),
    ('CUMIN', 'VITAMIN_B6', 'MG', 0.435, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_B7', 'UG', NULL, 'UNKNOWN'),
    ('CUMIN', 'FOLATE_DFE', 'UG', 10, 'COMPLETE'),
    ('CUMIN', 'VITAMIN_B12', 'UG', 0, 'COMPLETE'),
    ('CUMIN', 'CHOLESTEROL', 'MG', 0, 'COMPLETE'),
    ('CUMIN', 'WATER', 'G', 8.06, 'COMPLETE');
-- Resolve stable codes to local UUIDs, never reuse IDs from another database.
CREATE TEMP TABLE pilot_ingredient ON COMMIT DROP AS
SELECT f.*, i.id AS ingredient_id FROM pilot_food f
JOIN food.ingredients i ON i.code=f.ingredient_code
JOIN food.v_active_ingredients a ON a.id=i.id
WHERE i.preparation_state=f.prep AND i.measurement_basis='EDIBLE_WEIGHT';
CREATE TEMP TABLE pilot_nutrient ON COMMIT DROP AS
SELECT v.*, n.id AS nutrient_id, u.id AS unit_id
FROM pilot_value v JOIN nutrition.nutrients n ON n.code=v.nutrient_code AND n.active
JOIN food.units u ON u.id=n.canonical_unit_id AND u.code=v.unit_code AND u.active;
DO $$ BEGIN
  IF (SELECT count(*) FROM pilot_ingredient) <> 5 OR
     (SELECT count(*) FROM pilot_nutrient) <> 170 OR
     (SELECT count(*) FROM food.units WHERE code='G' AND active AND dimension='MASS' AND factor_to_base=1) <> 1 THEN
    RAISE EXCEPTION 'Ingredient state, nutrient or unit mismatch';
  END IF;
  IF EXISTS (SELECT 1 FROM food.ingredient_conversions) THEN
    RAISE EXCEPTION 'Expected empty conversion table for this pilot';
  END IF;
  IF EXISTS (SELECT 1 FROM nutrition.data_sources WHERE (code,source_version) <> ('USDA_FDC_SR_LEGACY','2018-04')) THEN
    RAISE EXCEPTION 'Unexpected data source: this package is only for the empty/exact pilot database';
  END IF;
END $$;
-- USDA FoodData Central CC0 terms; apply only after local developer review.
INSERT INTO nutrition.data_sources(code,name,source_version,terms_reference,storage_allowed,reuse_allowed,retention_days,verified_at)
VALUES ('USDA_FDC_SR_LEGACY','USDA FoodData Central SR Legacy','2018-04',
'https://fdc.nal.usda.gov/api-guide/',TRUE,TRUE,NULL,now())
ON CONFLICT (code,source_version) DO NOTHING;
DO $$ BEGIN
  IF NOT EXISTS (SELECT 1 FROM nutrition.data_sources WHERE code='USDA_FDC_SR_LEGACY' AND source_version='2018-04'
      AND name='USDA FoodData Central SR Legacy' AND terms_reference='https://fdc.nal.usda.gov/api-guide/'
      AND storage_allowed AND reuse_allowed AND retention_days IS NULL AND verified_at IS NOT NULL) THEN
    RAISE EXCEPTION 'Existing source differs or is ineligible; refusing to overwrite';
  END IF;
END $$;
CREATE TEMP TABLE pilot_expected_profile ON COMMIT DROP AS
SELECT i.ingredient_id, s.id AS source_id, i.source_ref AS source_record_reference,
       100::numeric AS basis_quantity, u.id AS basis_unit_id, 'MASS'::text AS basis_dimension,
       1::integer AS revision, TRUE AS selected
FROM pilot_ingredient i CROSS JOIN nutrition.data_sources s CROSS JOIN food.units u
WHERE s.code='USDA_FDC_SR_LEGACY' AND s.source_version='2018-04' AND u.code='G' AND u.active;
INSERT INTO nutrition.nutrition_profiles(ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension,revision,selected)
SELECT * FROM pilot_expected_profile WHERE TRUE
ON CONFLICT (ingredient_id,source_id,source_record_reference,revision) DO NOTHING;
-- Refuse divergent existing profiles, including unselected or alternate revisions.
DO $$ BEGIN
  IF (SELECT count(*) FROM nutrition.nutrition_profiles) <> 5 OR
     EXISTS (SELECT * FROM pilot_expected_profile EXCEPT
       SELECT ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension,revision,selected FROM nutrition.nutrition_profiles) THEN
    RAISE EXCEPTION 'Profile mismatch; refusing to overwrite';
  END IF;
END $$;
CREATE TEMP TABLE pilot_expected_value ON COMMIT DROP AS
SELECT p.id AS profile_id, v.nutrient_id, v.unit_id, v.amount, v.coverage
FROM pilot_nutrient v JOIN pilot_ingredient i USING (ingredient_code)
JOIN nutrition.nutrition_profiles p ON p.ingredient_id=i.ingredient_id;
INSERT INTO nutrition.nutrient_values(profile_id,nutrient_id,unit_id,amount,coverage)
SELECT * FROM pilot_expected_value WHERE TRUE ON CONFLICT (profile_id,nutrient_id) DO NOTHING;
-- All 34 nutrient definitions per profile; absent and withheld values stay NULL.
DO $$ BEGIN
  IF (SELECT count(*) FROM nutrition.nutrient_values) <> 170 OR
     EXISTS (SELECT * FROM pilot_expected_value EXCEPT SELECT profile_id,nutrient_id,unit_id,amount,coverage FROM nutrition.nutrient_values) OR
     (SELECT count(*) FROM nutrition.v_eligible_profiles) <> 5 OR
     (SELECT count(*) FROM nutrition.nutrient_values WHERE amount>0 AND coverage='COMPLETE') <> 141 OR
     (SELECT count(*) FROM nutrition.nutrient_values WHERE amount=0 AND coverage='COMPLETE') <> 17 OR
     (SELECT count(*) FROM nutrition.nutrient_values WHERE amount IS NULL AND coverage='UNKNOWN') <> 12 THEN
    RAISE EXCEPTION 'Pilot integrity mismatch; transaction must roll back';
  END IF;
END $$;
SELECT i.code, count(*) AS nutrient_rows, count(v.amount) AS known,
       count(*) FILTER (WHERE v.amount IS NULL) AS unknown
FROM nutrition.v_eligible_profiles p JOIN food.ingredients i ON i.id=p.ingredient_id
JOIN nutrition.nutrient_values v ON v.profile_id=p.id GROUP BY i.code ORDER BY i.code;
SELECT coverage, count(*) FROM nutrition.nutrient_values GROUP BY coverage ORDER BY coverage;
\if :apply
  COMMIT;
  \echo 'PILOT COMMITTED (local development only)'
\else
  ROLLBACK;
  \echo 'DRY RUN PASSED; all changes rolled back'
\endif
