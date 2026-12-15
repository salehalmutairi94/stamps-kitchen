-- Run immediately after installation on the development database.
-- Synthetic fixtures are transaction-local and never become real nutrition records.
BEGIN;
DO $$
DECLARE
    apple UUID;
    gram UUID;
    millilitre UUID;
    kcal UUID;
    mg UUID;
    protein UUID;
    iron UUID;
    source_ok UUID;
    source_blocked UUID;
    profile UUID;
    conversion UUID;
BEGIN
    -- Verify the seed definitions and absence of real source data.
    IF (SELECT count(*) FROM food.units) <> 9 THEN
        RAISE EXCEPTION 'Expected 9 units';
    END IF;
    IF (SELECT count(*) FROM nutrition.nutrients) <> 34 THEN
        RAISE EXCEPTION 'Expected 34 nutrient definitions';
    END IF;
    IF (SELECT count(*) FROM nutrition.data_sources) <> 0
       OR (SELECT count(*) FROM nutrition.nutrition_profiles) <> 0
       OR (SELECT count(*) FROM nutrition.nutrient_values) <> 0
       OR (SELECT count(*) FROM food.ingredient_conversions) <> 0 THEN
        RAISE EXCEPTION 'Unexpected external data at initial install';
    END IF;
    IF (SELECT factor_to_base FROM food.units WHERE code='UG') IS DISTINCT FROM 0.000001::numeric
       OR (SELECT factor_to_base FROM food.units WHERE code='MG') IS DISTINCT FROM 0.001::numeric
       OR (SELECT factor_to_base FROM food.units WHERE code='KCAL') IS DISTINCT FROM 4.184::numeric THEN
        RAISE EXCEPTION 'Incorrect new unit factors';
    END IF;
    SELECT id INTO STRICT apple FROM food.ingredients WHERE code='APPLE_RAW';
    SELECT id INTO STRICT gram FROM food.units WHERE code='G';
    SELECT id INTO STRICT millilitre FROM food.units WHERE code='ML';
    SELECT id INTO STRICT kcal FROM food.units WHERE code='KCAL';
    SELECT id INTO STRICT mg FROM food.units WHERE code='MG';
    SELECT id INTO STRICT protein FROM nutrition.nutrients WHERE code='PROTEIN';
    SELECT id INTO STRICT iron FROM nutrition.nutrients WHERE code='IRON';

    -- Calories must not be accepted as a grocery or ingredient quantity.
    BEGIN
        UPDATE grocery.item_types SET base_unit_id=kcal WHERE code='APPLE';
        RAISE EXCEPTION 'Energy grocery unit was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;
    BEGIN
        UPDATE food.ingredients SET base_unit_id=kcal WHERE id=apple;
        RAISE EXCEPTION 'Energy ingredient unit was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;
    BEGIN
        UPDATE food.units SET factor_to_base='NaN'::numeric WHERE id=gram;
        RAISE EXCEPTION 'NaN factor was accepted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;

    -- Sources are not reusable or verified by default.
    INSERT INTO nutrition.data_sources(code,name,source_version,storage_allowed,reuse_allowed)
        VALUES ('TEST_ALLOWED','Synthetic fixture','1',TRUE,FALSE) RETURNING id INTO source_ok;
    INSERT INTO nutrition.data_sources(code,name,source_version)
        VALUES ('TEST_BLOCKED','Synthetic fixture','1') RETURNING id INTO source_blocked;
    BEGIN
        INSERT INTO nutrition.nutrition_profiles(ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension)
        VALUES (apple,source_blocked,'test',100,gram,'MASS');
        RAISE EXCEPTION 'Unlicensed storage was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;
    BEGIN
        INSERT INTO nutrition.nutrition_profiles(ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension)
        VALUES (apple,source_ok,'zero',0,gram,'MASS');
        RAISE EXCEPTION 'Zero basis was accepted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        INSERT INTO nutrition.nutrition_profiles(ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension)
        VALUES (apple,source_ok,'energy',100,kcal,'MASS');
        RAISE EXCEPTION 'Mismatched profile basis was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;
    INSERT INTO nutrition.nutrition_profiles(ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension,selected)
        VALUES (apple,source_ok,'synthetic-apple',100,gram,'MASS',TRUE) RETURNING id INTO profile;
    INSERT INTO nutrition.nutrient_values(profile_id,nutrient_id,unit_id,amount,coverage)
        VALUES (profile,protein,gram,0,'COMPLETE'),(profile,iron,mg,NULL,'UNKNOWN');
    BEGIN
        UPDATE nutrition.nutrient_values SET amount=0 WHERE profile_id=profile AND nutrient_id=iron;
        RAISE EXCEPTION 'Unknown nutrient accepted a numeric amount';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        UPDATE nutrition.nutrient_values SET unit_id=mg WHERE profile_id=profile AND nutrient_id=protein;
        RAISE EXCEPTION 'Noncanonical nutrient unit was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;
    BEGIN
        UPDATE nutrition.nutrient_values SET amount='NaN'::numeric WHERE profile_id=profile AND nutrient_id=protein;
        RAISE EXCEPTION 'NaN nutrient value was accepted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        INSERT INTO nutrition.nutrition_profiles(ingredient_id,source_id,source_record_reference,basis_quantity,basis_unit_id,basis_dimension,selected)
        VALUES (apple,source_ok,'duplicate',100,gram,'MASS',TRUE);
        RAISE EXCEPTION 'Multiple selected profiles were accepted';
    EXCEPTION WHEN unique_violation THEN NULL;
    END;
    BEGIN
        INSERT INTO food.ingredient_conversions(ingredient_id,from_unit_id,from_dimension,to_unit_id,to_dimension,factor,source_id,source_record_reference)
        VALUES (apple,millilitre,'VOLUME',gram,'MASS',0,source_ok,'zero');
        RAISE EXCEPTION 'Zero conversion factor was accepted';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    INSERT INTO food.ingredient_conversions(ingredient_id,from_unit_id,from_dimension,to_unit_id,to_dimension,factor,source_id,source_record_reference,selected)
        VALUES (apple,millilitre,'VOLUME',gram,'MASS',1.25,source_ok,'synthetic-factor',TRUE) RETURNING id INTO conversion;
    IF EXISTS (SELECT 1 FROM nutrition.v_eligible_profiles WHERE id=profile)
       OR EXISTS (SELECT 1 FROM food.v_eligible_ingredient_conversions WHERE id=conversion) THEN
        RAISE EXCEPTION 'Unverified source became eligible';
    END IF;
    UPDATE nutrition.data_sources SET reuse_allowed=TRUE,terms_reference='synthetic test only',verified_at=now(),retention_days=1 WHERE id=source_ok;
    IF NOT EXISTS (SELECT 1 FROM nutrition.v_eligible_profiles WHERE id=profile)
       OR NOT EXISTS (SELECT 1 FROM food.v_eligible_ingredient_conversions WHERE id=conversion) THEN
        RAISE EXCEPTION 'Verified synthetic fixtures should be eligible';
    END IF;
    UPDATE nutrition.nutrition_profiles SET created_at=now()-INTERVAL '2 days' WHERE id=profile;
    UPDATE food.ingredient_conversions SET created_at=now()-INTERVAL '2 days' WHERE id=conversion;
    IF EXISTS (SELECT 1 FROM nutrition.v_eligible_profiles WHERE id=profile)
       OR EXISTS (SELECT 1 FROM food.v_eligible_ingredient_conversions WHERE id=conversion) THEN
        RAISE EXCEPTION 'Expired source records became eligible';
    END IF;
    RAISE NOTICE 'SK-DEV-003B integrity checks passed';
END $$;
ROLLBACK;
