CREATE TABLE household.pantry_locations(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 household_id uuid NOT NULL REFERENCES household.households(id),
 kind text NOT NULL CHECK(kind IN ('CUPBOARD','FRIDGE','FREEZER','SUPPLIES')),
 name text NOT NULL CHECK(char_length(name) BETWEEN 1 AND 80 AND btrim(name)<>'' AND name !~ '[[:cntrl:]]'),
 edible boolean GENERATED ALWAYS AS (kind<>'SUPPLIES') STORED,
 UNIQUE(household_id,id,edible)
);
CREATE UNIQUE INDEX pantry_location_name ON household.pantry_locations(household_id,grocery.normalize_name(name));

CREATE TABLE household.pantry_stock(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 household_id uuid NOT NULL REFERENCES household.households(id),
 location_id uuid,
 ingredient_id uuid,
 item_type_id uuid NOT NULL,
 edible boolean GENERATED ALWAYS AS (ingredient_id IS NOT NULL) STORED,
 dimension text NOT NULL,
 unit_id uuid NOT NULL,
 quantity numeric NOT NULL CHECK(quantity>=0 AND quantity<1000000000000 AND scale(quantity)<=6),
 expires_on date CHECK(expires_on BETWEEN date '0001-01-01' AND date '9999-12-31'),
 revision bigint NOT NULL DEFAULT 1 CHECK(revision>=1),
 created_by uuid NOT NULL REFERENCES identity.accounts(id),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(household_id,id),
 FOREIGN KEY(household_id,location_id,edible) REFERENCES household.pantry_locations(household_id,id,edible),
 FOREIGN KEY(item_type_id,edible) REFERENCES grocery.item_types(id,is_edible),
 FOREIGN KEY(ingredient_id,item_type_id,dimension) REFERENCES food.ingredients(id,item_type_id,base_dimension),
 FOREIGN KEY(unit_id,dimension) REFERENCES food.units(id,dimension),
 CHECK(dimension<>'COUNT' OR quantity=trunc(quantity))
);
CREATE INDEX pantry_stock_location ON household.pantry_stock(household_id,location_id,id);
CREATE INDEX pantry_stock_expiry ON household.pantry_stock(household_id,ingredient_id,expires_on,id);
CREATE TABLE household.pantry_requests(
 household_id uuid NOT NULL REFERENCES household.households(id),
 actor_id uuid NOT NULL REFERENCES identity.accounts(id),
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 request jsonb NOT NULL,
 response jsonb NOT NULL,
 PRIMARY KEY(household_id,actor_id,key_hash)
);
CREATE TRIGGER pantry_receipt_history BEFORE UPDATE OR DELETE ON household.pantry_requests
 FOR EACH ROW EXECUTE FUNCTION household.reject_plan_mutation();

-- Aggregate only within a household, location, technical variant and base unit.
CREATE VIEW household.pantry_balances AS
SELECT min(s.id::text)::uuid AS cursor_id,s.household_id,s.location_id,s.ingredient_id,s.item_type_id,s.unit_id,
 trim_scale(sum(s.quantity)) AS on_hand,
 trim_scale(coalesce(sum(s.quantity) FILTER(WHERE s.expires_on IS NULL OR
 s.expires_on >= (statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date),0)) AS in_date
FROM household.pantry_stock s
GROUP BY s.household_id,s.location_id,s.ingredient_id,s.item_type_id,s.unit_id;
REVOKE ALL ON household.pantry_locations,household.pantry_stock,household.pantry_requests,household.pantry_balances FROM PUBLIC;

CREATE VIEW household.pantry_entries AS
SELECT s.id,s.household_id,s.location_id,s.edible,
 jsonb_strip_nulls(jsonb_build_object(
 'id',s.id,'location_id',s.location_id,'ingredient_id',s.ingredient_id,
 'item_type_id',CASE WHEN NOT s.edible THEN s.item_type_id END,
 'available_quantity',trim_scale(s.quantity)::text,'unit_id',s.unit_id,
 'expires_on',to_char(s.expires_on,'YYYY-MM-DD'),
 'etag',format('"pantry1.%s.%s"',s.id,s.revision))) AS doc
FROM household.pantry_stock s;
REVOKE ALL ON household.pantry_entries FROM PUBLIC;
