ALTER TABLE household.shopping_purchases ADD CONSTRAINT purchase_list_scope UNIQUE(list_id,id);
CREATE TABLE household.trip_events(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 list_id uuid NOT NULL REFERENCES household.shopping_lists(id),
 actor_id uuid NOT NULL REFERENCES identity.accounts(id),
 purchase_id uuid,
 kind text NOT NULL CHECK(kind IN ('CORRECTION','REFUND','COMPLETE')),
 list_version bigint NOT NULL CHECK(list_version>1),
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 request jsonb NOT NULL,
 packages bigint CHECK(packages>=0),
 paid_fils bigint CHECK(paid_fils BETWEEN 0 AND 9007199254740991),
 delivery_fils bigint CHECK(delivery_fils BETWEEN 0 AND 9007199254740991),
 summary jsonb,
 recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(list_id,list_version),
 UNIQUE(list_id,actor_id,key_hash),
 FOREIGN KEY(list_id,purchase_id) REFERENCES household.shopping_purchases(list_id,id),
 CHECK((kind='COMPLETE' AND purchase_id IS NULL AND packages IS NULL AND paid_fils IS NULL
 AND delivery_fils IS NULL AND summary IS NOT NULL AND jsonb_typeof(summary)='object')
 OR (kind<>'COMPLETE' AND purchase_id IS NOT NULL AND packages IS NOT NULL AND paid_fils IS NOT NULL
 AND delivery_fils IS NOT NULL AND summary IS NULL))
);
CREATE UNIQUE INDEX one_trip_close ON household.trip_events(list_id) WHERE kind='COMPLETE';
CREATE INDEX latest_purchase_event ON household.trip_events(purchase_id,list_version DESC);
CREATE INDEX trip_event_page ON household.trip_events(list_id,id DESC);
CREATE INDEX trip_purchase_page ON household.shopping_purchases(list_id,id DESC);
CREATE TRIGGER immutable_trip_event BEFORE UPDATE OR DELETE ON household.trip_events
 FOR EACH ROW EXECUTE FUNCTION household.reject_plan_mutation();
CREATE VIEW household.net_purchases AS
SELECT p.id,p.list_id,p.item_position,p.store_id,p.recorded_at,
 p.packages AS original_packages,p.paid_fils AS original_paid_fils,p.delivery_fils AS original_delivery_fils,
 coalesce(e.packages,p.packages) AS packages,coalesce(e.paid_fils,p.paid_fils) AS paid_fils,
 coalesce(e.delivery_fils,p.delivery_fils,0) AS delivery_fils
FROM household.shopping_purchases p LEFT JOIN LATERAL (
 SELECT packages,paid_fils,delivery_fils FROM household.trip_events
 WHERE purchase_id=p.id ORDER BY list_version DESC LIMIT 1
) e ON true;
REVOKE ALL ON household.net_purchases,household.trip_events FROM PUBLIC;
