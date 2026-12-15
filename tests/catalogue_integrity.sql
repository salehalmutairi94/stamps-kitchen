-- Tests run in one rollback-only transaction; no catalogue data is modified permanently.
BEGIN;
DO $$
DECLARE
    household_item UUID;
    gram UUID;
    food_root UUID;
    household_root UUID;
BEGIN
    IF (SELECT count(*) FROM grocery.v_active_categories WHERE parent_id IS NULL) <> 3 THEN
        RAISE EXCEPTION 'Expected three active root categories';
    END IF;
    IF (SELECT name_ar FROM grocery.item_types WHERE code='EGG') IS DISTINCT FROM 'بيض' THEN
        RAISE EXCEPTION 'Egg display label is incorrect';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM grocery.item_type_aliases WHERE normalized_alias=grocery.normalize_name('طماطم')) THEN
        RAISE EXCEPTION 'Arabic alias is missing';
    END IF;
    SELECT id INTO STRICT household_item FROM grocery.item_types WHERE code='DETERGENT';
    SELECT id INTO STRICT gram FROM food.units WHERE code='G';
    SELECT id INTO STRICT food_root FROM grocery.product_categories WHERE code='FOOD';
    SELECT id INTO STRICT household_root FROM grocery.product_categories WHERE code='HOUSEHOLD';

    -- A non-food item cannot be registered as an ingredient.
    BEGIN
        INSERT INTO food.ingredients(item_type_id,code,name_en,name_ar,preparation_state,measurement_basis,base_unit_id)
        VALUES (household_item,'TEST_NONFOOD','Invalid','اختبار','AS_SOLD','EDIBLE_WEIGHT',gram);
        RAISE EXCEPTION 'Non-food ingredient was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;

    -- A child cannot reference a different department's parent.
    BEGIN
        INSERT INTO grocery.product_categories(parent_id,code,department,name_en,name_ar,depth)
        VALUES (household_root,'TEST_CROSS','FOOD','Invalid','اختبار',1);
        RAISE EXCEPTION 'Cross-department category was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;

    -- Parent depth must be exactly one less than the child depth.
    BEGIN
        INSERT INTO grocery.product_categories(parent_id,code,department,name_en,name_ar,depth)
        VALUES (food_root,'TEST_DEPTH','FOOD','Invalid','اختبار',3);
        RAISE EXCEPTION 'Invalid depth was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;

    -- A mass unit cannot be used for an ingredient recorded on a volume basis.
    BEGIN
        INSERT INTO food.ingredients(item_type_id,code,name_en,name_ar,preparation_state,measurement_basis,base_unit_id)
        SELECT id,'TEST_UNIT','Invalid','اختبار','RAW','VOLUME',gram FROM grocery.item_types WHERE code='EGG';
        RAISE EXCEPTION 'Incompatible measurement dimension was accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL;
    END;

    -- Deactivating a parent hides the entire subtree from public views.
    UPDATE grocery.product_categories SET active=FALSE WHERE id=food_root;
    IF EXISTS (SELECT 1 FROM grocery.v_active_item_types WHERE code='EGG') THEN
        RAISE EXCEPTION 'Inactive branch leaked into catalogue';
    END IF;
END $$;
ROLLBACK;
