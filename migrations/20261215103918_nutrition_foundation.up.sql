-- SK-DEV-003B: extend shared units and create the nutrition storage foundation.
-- No external nutrition values or estimated ingredient factors are seeded.
CREATE SCHEMA IF NOT EXISTS nutrition;

-- Preserve the existing ingredient dimension constraint; extend only shared units.
ALTER TABLE food.units DROP CONSTRAINT units_dimension_check;
ALTER TABLE food.units ADD CONSTRAINT units_dimension_check
    CHECK (dimension IN ('MASS','VOLUME','COUNT','ENERGY'));
ALTER TABLE food.units DROP CONSTRAINT units_factor_to_base_check;
ALTER TABLE food.units ADD CONSTRAINT units_factor_to_base_check
    CHECK (factor_to_base > 0 AND factor_to_base <> 'NaN'::numeric);

-- Restrict grocery quantities to physical dimensions, including on later unit edits.
ALTER TABLE food.units ADD COLUMN quantity_compatible BOOLEAN
    GENERATED ALWAYS AS (dimension IN ('MASS','VOLUME','COUNT')) STORED;
ALTER TABLE food.units ADD CONSTRAINT uq_units_quantity_compatible UNIQUE (id, quantity_compatible);
ALTER TABLE grocery.item_types ADD COLUMN quantity_compatible BOOLEAN
    GENERATED ALWAYS AS (TRUE) STORED;
ALTER TABLE grocery.item_types ADD CONSTRAINT fk_item_quantity_compatible
    FOREIGN KEY (base_unit_id, quantity_compatible)
    REFERENCES food.units(id, quantity_compatible) ON DELETE RESTRICT;

-- Grams are the mass base; kilojoules are the energy base.
INSERT INTO food.units (code, name_en, name_ar, dimension, factor_to_base) VALUES
    ('MG','Milligram','مليغرام','MASS',0.001000),
    ('UG','Microgram','ميكروغرام','MASS',0.000001),
    ('KJ','Kilojoule','كيلوجول','ENERGY',1.000000),
    ('KCAL','Kilocalorie','سعرة حرارية','ENERGY',4.184000);

-- Versioned source metadata records storage and reuse permissions separately.
CREATE TABLE nutrition.data_sources (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    code TEXT NOT NULL CHECK (code ~ '^[A-Z][A-Z0-9_]*$'),
    name TEXT NOT NULL CHECK (btrim(name) <> ''),
    source_version TEXT NOT NULL CHECK (btrim(source_version) <> ''),
    terms_reference TEXT CHECK (terms_reference IS NULL OR btrim(terms_reference) <> ''),
    storage_allowed BOOLEAN NOT NULL DEFAULT FALSE,
    reuse_allowed BOOLEAN NOT NULL DEFAULT FALSE,
    retention_days INTEGER CHECK (retention_days > 0),
    verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (code, source_version),
    UNIQUE (id, storage_allowed),
    CHECK (verified_at IS NULL OR terms_reference IS NOT NULL)
);

-- Each nutrient has one canonical mass or energy unit; the dimension is checked by FK.
CREATE TABLE nutrition.nutrients (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    code TEXT NOT NULL UNIQUE CHECK (code ~ '^[A-Z][A-Z0-9_]*$'),
    name_en TEXT NOT NULL CHECK (btrim(name_en) <> ''),
    name_ar TEXT NOT NULL CHECK (btrim(name_ar) <> ''),
    canonical_unit_id UUID NOT NULL,
    canonical_dimension TEXT NOT NULL CHECK (canonical_dimension IN ('MASS','ENERGY')),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    UNIQUE (id, canonical_unit_id),
    FOREIGN KEY (canonical_unit_id, canonical_dimension)
        REFERENCES food.units(id, dimension) ON DELETE RESTRICT
);

-- Directed ingredient-specific rules use explicit unit pairs, never implicit reciprocals.
-- Preparation yields between distinct ingredient identities are intentionally deferred.
CREATE TABLE food.ingredient_conversions (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    ingredient_id UUID NOT NULL REFERENCES food.ingredients(id) ON DELETE RESTRICT,
    from_unit_id UUID NOT NULL,
    from_dimension TEXT NOT NULL CHECK (from_dimension IN ('MASS','VOLUME','COUNT')),
    to_unit_id UUID NOT NULL,
    to_dimension TEXT NOT NULL CHECK (to_dimension IN ('MASS','VOLUME','COUNT')),
    factor NUMERIC(18,6) NOT NULL CHECK (factor > 0 AND factor <> 'NaN'::numeric),
    source_id UUID NOT NULL,
    source_storage_allowed BOOLEAN GENERATED ALWAYS AS (TRUE) STORED,
    source_record_reference TEXT NOT NULL CHECK (btrim(source_record_reference) <> ''),
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision > 0),
    estimated BOOLEAN NOT NULL DEFAULT TRUE,
    selected BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (from_dimension <> to_dimension),
    UNIQUE (ingredient_id, from_unit_id, to_unit_id, source_id, source_record_reference, revision),
    FOREIGN KEY (from_unit_id, from_dimension) REFERENCES food.units(id, dimension) ON DELETE RESTRICT,
    FOREIGN KEY (to_unit_id, to_dimension) REFERENCES food.units(id, dimension) ON DELETE RESTRICT,
    FOREIGN KEY (source_id, source_storage_allowed)
        REFERENCES nutrition.data_sources(id, storage_allowed) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX uq_selected_ingredient_conversion
    ON food.ingredient_conversions(ingredient_id, from_unit_id, to_unit_id) WHERE selected;

-- A source profile describes a particular technical ingredient and explicit basis.
CREATE TABLE nutrition.nutrition_profiles (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    ingredient_id UUID NOT NULL REFERENCES food.ingredients(id) ON DELETE RESTRICT,
    source_id UUID NOT NULL,
    source_storage_allowed BOOLEAN GENERATED ALWAYS AS (TRUE) STORED,
    source_record_reference TEXT NOT NULL CHECK (btrim(source_record_reference) <> ''),
    basis_quantity NUMERIC(18,6) NOT NULL CHECK (basis_quantity > 0 AND basis_quantity <> 'NaN'::numeric),
    basis_unit_id UUID NOT NULL,
    basis_dimension TEXT NOT NULL CHECK (basis_dimension IN ('MASS','VOLUME','COUNT')),
    revision INTEGER NOT NULL DEFAULT 1 CHECK (revision > 0),
    selected BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (ingredient_id, source_id, source_record_reference, revision),
    FOREIGN KEY (basis_unit_id, basis_dimension) REFERENCES food.units(id, dimension) ON DELETE RESTRICT,
    FOREIGN KEY (source_id, source_storage_allowed)
        REFERENCES nutrition.data_sources(id, storage_allowed) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX uq_selected_nutrition_profile
    ON nutrition.nutrition_profiles(ingredient_id) WHERE selected;

-- Null means unknown; zero is a recorded amount, not an absence of information.
CREATE TABLE nutrition.nutrient_values (
    profile_id UUID NOT NULL REFERENCES nutrition.nutrition_profiles(id) ON DELETE RESTRICT,
    nutrient_id UUID NOT NULL,
    unit_id UUID NOT NULL,
    amount NUMERIC(18,6) CHECK (amount >= 0 AND amount <> 'NaN'::numeric),
    coverage TEXT NOT NULL CHECK (coverage IN ('COMPLETE','PARTIAL','UNKNOWN')),
    PRIMARY KEY (profile_id, nutrient_id),
    CHECK ((coverage = 'UNKNOWN') = (amount IS NULL)),
    FOREIGN KEY (nutrient_id, unit_id)
        REFERENCES nutrition.nutrients(id, canonical_unit_id) ON DELETE RESTRICT
);

-- Read candidates only when a selected source has verified terms, reuse permission,
-- active ingredient/unit references, and an unexpired storage period.
CREATE VIEW food.v_eligible_ingredient_conversions AS
SELECT c.* FROM food.ingredient_conversions c
JOIN nutrition.data_sources s ON s.id = c.source_id
JOIN food.v_active_ingredients i ON i.id = c.ingredient_id
JOIN food.units f ON f.id = c.from_unit_id AND f.active
JOIN food.units t ON t.id = c.to_unit_id AND t.active
WHERE c.selected AND s.storage_allowed AND s.reuse_allowed AND s.verified_at IS NOT NULL
  AND (s.retention_days IS NULL OR c.created_at + s.retention_days * INTERVAL '1 day' > now());

CREATE VIEW nutrition.v_eligible_profiles AS
SELECT p.* FROM nutrition.nutrition_profiles p
JOIN nutrition.data_sources s ON s.id = p.source_id
JOIN food.v_active_ingredients i ON i.id = p.ingredient_id
JOIN food.units u ON u.id = p.basis_unit_id AND u.active
WHERE p.selected AND s.storage_allowed AND s.reuse_allowed AND s.verified_at IS NOT NULL
  AND (s.retention_days IS NULL OR p.created_at + s.retention_days * INTERVAL '1 day' > now());

-- Seed definitions only; source measurements remain empty.
INSERT INTO nutrition.nutrients (code,name_en,name_ar,canonical_unit_id,canonical_dimension)
SELECT v.code,v.en,v.ar,u.id,u.dimension
FROM (VALUES
    ('ENERGY_KCAL','Energy (kilocalories)','الطاقة (سعرات حرارية)','KCAL'),
    ('ENERGY_KJ','Energy (kilojoules)','الطاقة (كيلوجول)','KJ'),
    ('PROTEIN','Protein','بروتين','G'),
    ('CARBOHYDRATE','Total carbohydrate','الكربوهيدرات الكلية','G'),
    ('FAT','Total fat','الدهون الكلية','G'),
    ('SATURATED_FAT','Saturated fat','الدهون المشبعة','G'),
    ('MONOUNSATURATED_FAT','Monounsaturated fat','الدهون الأحادية غير المشبعة','G'),
    ('POLYUNSATURATED_FAT','Polyunsaturated fat','الدهون المتعددة غير المشبعة','G'),
    ('TRANS_FAT','Trans fat','الدهون المتحولة','G'),
    ('FIBRE','Dietary fibre','الألياف الغذائية','G'),
    ('TOTAL_SUGAR','Total sugars','السكريات الكلية','G'),
    ('SODIUM','Sodium','صوديوم','MG'),
    ('POTASSIUM','Potassium','بوتاسيوم','MG'),
    ('CALCIUM','Calcium','كالسيوم','MG'),
    ('IRON','Iron','حديد','MG'),
    ('MAGNESIUM','Magnesium','مغنيسيوم','MG'),
    ('PHOSPHORUS','Phosphorus','فوسفور','MG'),
    ('ZINC','Zinc','زنك','MG'),
    ('SELENIUM','Selenium','سيلينيوم','UG'),
    ('VITAMIN_A_RAE','Vitamin A (RAE)','فيتامين أ (مكافئ نشاط الريتينول)','UG'),
    ('VITAMIN_C','Vitamin C','فيتامين ج','MG'),
    ('VITAMIN_D','Vitamin D','فيتامين د','UG'),
    ('VITAMIN_E_ALPHA','Vitamin E (alpha-tocopherol)','فيتامين هـ (ألفا توكوفيرول)','MG'),
    ('VITAMIN_K','Vitamin K','فيتامين ك','UG'),
    ('VITAMIN_B1','Thiamin (B1)','فيتامين ب١','MG'),
    ('VITAMIN_B2','Riboflavin (B2)','فيتامين ب٢','MG'),
    ('VITAMIN_B3','Niacin (B3)','نياسين (ب٣)','MG'),
    ('VITAMIN_B5','Pantothenic acid (B5)','حمض البانتوثينيك (ب٥)','MG'),
    ('VITAMIN_B6','Vitamin B6','فيتامين ب٦','MG'),
    ('VITAMIN_B7','Biotin (B7)','بيوتين (ب٧)','UG'),
    ('FOLATE_DFE','Folate (DFE)','الفولات (مكافئ الفولات الغذائي)','UG'),
    ('VITAMIN_B12','Vitamin B12','فيتامين ب١٢','UG'),
    ('CHOLESTEROL','Cholesterol','كوليسترول','MG'),
    ('WATER','Water','ماء','G')
) AS v(code,en,ar,unit_code) JOIN food.units u ON u.code = v.unit_code;
