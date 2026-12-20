ALTER TABLE household.shopping_lists ADD COLUMN shared boolean NOT NULL DEFAULT false;
CREATE TABLE household.shopping_purchases(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 list_id uuid NOT NULL REFERENCES household.shopping_lists(id),
 actor_id uuid NOT NULL REFERENCES identity.accounts(id),
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 request jsonb NOT NULL,
 item_position int NOT NULL CHECK(item_position BETWEEN 1 AND 64),
 packages bigint NOT NULL CHECK(packages>0),
 store_id uuid NOT NULL REFERENCES grocery.stores(id),
 paid_fils bigint NOT NULL CHECK(paid_fils BETWEEN 0 AND 9007199254740991),
 delivery_fils bigint CHECK(delivery_fils BETWEEN 0 AND 9007199254740991),
 recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(list_id,actor_id,key_hash)
);
CREATE UNIQUE INDEX shopping_one_delivery ON household.shopping_purchases(list_id,store_id) WHERE delivery_fils IS NOT NULL;
REVOKE ALL ON household.shopping_purchases FROM PUBLIC;
CREATE TRIGGER immutable_shopping_purchase BEFORE UPDATE OR DELETE ON household.shopping_purchases
 FOR EACH ROW EXECUTE FUNCTION household.reject_plan_mutation();
