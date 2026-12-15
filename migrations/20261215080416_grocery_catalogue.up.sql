-- Normalize search text, not customer-facing labels.
CREATE FUNCTION grocery.normalize_name(value TEXT) RETURNS TEXT
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
    SELECT lower(btrim(regexp_replace(
        translate(value, 'أإآٱىـ', 'ااااي'),
        '[ًٌٍَُِّْٰ]', '', 'g'
    )));
$$;

-- Canonical quantity dimensions; no implicit mass/volume/count conversion.
CREATE TABLE food.units (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    code TEXT NOT NULL UNIQUE CHECK (code ~ '^[A-Z][A-Z0-9_]*$'),
    name_en TEXT NOT NULL CHECK (btrim(name_en) <> ''),
    name_ar TEXT NOT NULL CHECK (btrim(name_ar) <> ''),
    dimension TEXT NOT NULL CHECK (dimension IN ('MASS','VOLUME','COUNT')),
    factor_to_base NUMERIC(18,6) NOT NULL CHECK (factor_to_base > 0),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    UNIQUE (id, dimension)
);

-- Each child references a parent exactly one level higher, preventing cycles.
CREATE TABLE grocery.product_categories (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    parent_id UUID,
    code TEXT NOT NULL UNIQUE CHECK (code ~ '^[A-Z][A-Z0-9_]*$'),
    department TEXT NOT NULL CHECK (department IN ('FOOD','SNACKS_DRINKS','HOUSEHOLD')),
    name_en TEXT NOT NULL CHECK (btrim(name_en) <> ''),
    name_ar TEXT NOT NULL CHECK (btrim(name_ar) <> ''),
    depth SMALLINT NOT NULL CHECK (depth BETWEEN 0 AND 8),
    parent_depth SMALLINT GENERATED ALWAYS AS ((depth - 1)::smallint) STORED,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, department),
    UNIQUE (id, department, depth),
    CHECK ((parent_id IS NULL) = (depth = 0)),
    FOREIGN KEY (parent_id, department, parent_depth)
        REFERENCES grocery.product_categories(id, department, depth) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX uq_category_department_root ON grocery.product_categories(department) WHERE parent_id IS NULL;
CREATE INDEX ix_category_parent ON grocery.product_categories(parent_id, active, code);

-- An item type is a customer-selectable concept, not a branded product.
CREATE TABLE grocery.item_types (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    category_id UUID NOT NULL,
    department TEXT NOT NULL,
    code TEXT NOT NULL UNIQUE CHECK (code ~ '^[A-Z][A-Z0-9_]*$'),
    name_en TEXT NOT NULL CHECK (btrim(name_en) <> ''),
    name_ar TEXT NOT NULL CHECK (btrim(name_ar) <> ''),
    base_unit_id UUID NOT NULL REFERENCES food.units(id) ON DELETE RESTRICT,
    is_edible BOOLEAN NOT NULL,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, is_edible),
    CHECK (department IN ('FOOD','SNACKS_DRINKS','HOUSEHOLD')),
    CHECK (is_edible = (department <> 'HOUSEHOLD')),
    FOREIGN KEY (category_id, department) REFERENCES grocery.product_categories(id, department) ON DELETE RESTRICT
);
CREATE INDEX ix_item_category ON grocery.item_types(category_id, active, code);

-- Aliases support regional spelling and common search terms.
CREATE TABLE grocery.item_type_aliases (
    item_type_id UUID NOT NULL REFERENCES grocery.item_types(id) ON DELETE RESTRICT,
    locale TEXT NOT NULL CHECK (locale IN ('en','ar')),
    alias TEXT NOT NULL CHECK (btrim(alias) <> ''),
    normalized_alias TEXT GENERATED ALWAYS AS (grocery.normalize_name(alias)) STORED,
    PRIMARY KEY (item_type_id, locale, normalized_alias)
);

-- An edible item may have multiple technical ingredient variants.
-- The composite foreign key prevents non-food products entering recipes.
CREATE TABLE food.ingredients (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    item_type_id UUID NOT NULL,
    item_is_edible BOOLEAN NOT NULL DEFAULT TRUE CHECK (item_is_edible),
    code TEXT NOT NULL UNIQUE CHECK (code ~ '^[A-Z][A-Z0-9_]*$'),
    name_en TEXT NOT NULL CHECK (btrim(name_en) <> ''),
    name_ar TEXT NOT NULL CHECK (btrim(name_ar) <> ''),
    preparation_state TEXT NOT NULL CHECK (preparation_state IN ('RAW','DRY','COOKED','AS_SOLD')),
    measurement_basis TEXT NOT NULL CHECK (measurement_basis IN ('EDIBLE_WEIGHT','VOLUME','COUNT')),
    base_unit_id UUID NOT NULL,
    base_dimension TEXT GENERATED ALWAYS AS (CASE measurement_basis
        WHEN 'EDIBLE_WEIGHT' THEN 'MASS' WHEN 'VOLUME' THEN 'VOLUME' ELSE 'COUNT' END) STORED,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (base_unit_id, base_dimension) REFERENCES food.units(id, dimension) ON DELETE RESTRICT,
    FOREIGN KEY (item_type_id, item_is_edible) REFERENCES grocery.item_types(id, is_edible) ON DELETE RESTRICT
);
CREATE INDEX ix_ingredient_item ON food.ingredients(item_type_id, active, code);

CREATE TABLE food.ingredient_aliases (
    ingredient_id UUID NOT NULL REFERENCES food.ingredients(id) ON DELETE RESTRICT,
    locale TEXT NOT NULL CHECK (locale IN ('en','ar')),
    alias TEXT NOT NULL CHECK (btrim(alias) <> ''),
    normalized_alias TEXT GENERATED ALWAYS AS (grocery.normalize_name(alias)) STORED,
    PRIMARY KEY (ingredient_id, locale, normalized_alias)
);

-- An inactive ancestor hides its entire branch from customer queries.
CREATE VIEW grocery.v_active_categories AS
WITH RECURSIVE tree AS (
    SELECT id, parent_id, code, department, name_en, name_ar, active
    FROM grocery.product_categories WHERE parent_id IS NULL AND active
    UNION ALL
    SELECT c.id, c.parent_id, c.code, c.department, c.name_en, c.name_ar, c.active
    FROM grocery.product_categories c JOIN tree t ON c.parent_id = t.id
    WHERE c.active
)
SELECT * FROM tree;

CREATE VIEW grocery.v_active_item_types AS
SELECT i.id, i.category_id, i.code, i.name_en, i.name_ar, i.base_unit_id, i.is_edible, i.active
FROM grocery.item_types i
JOIN grocery.v_active_categories c ON c.id = i.category_id
JOIN food.units u ON u.id = i.base_unit_id AND u.active
WHERE i.active;

CREATE VIEW food.v_active_ingredients AS
SELECT i.id, i.code, i.name_en, i.name_ar, i.preparation_state, u.dimension AS base_dimension
FROM food.ingredients i
JOIN grocery.v_active_item_types t ON t.id = i.item_type_id
JOIN food.units u ON u.id = i.base_unit_id AND u.active
WHERE i.active;
