-- Existing lots begin at their current physical quantity. No previous returns are reapplied.
LOCK TABLE household.pantry_stock IN SHARE ROW EXCLUSIVE MODE;
CREATE TABLE household.pantry_movements(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 household_id uuid NOT NULL,
 stock_id uuid NOT NULL,
 revision bigint NOT NULL CHECK(revision>0),
 actor_id uuid REFERENCES identity.accounts(id),
 kind text NOT NULL CHECK(kind IN ('BASELINE','OPENING','ADD','CONSUME','WASTE','SPOILAGE','CORRECT','RETURN')),
 unit_id uuid NOT NULL REFERENCES food.units(id),
 prior numeric NOT NULL CHECK(prior>=0 AND prior<1000000000000 AND scale(prior)<=6),
 balance numeric NOT NULL CHECK(balance>=0 AND balance<1000000000000 AND scale(balance)<=6),
 delta numeric GENERATED ALWAYS AS (balance-prior) STORED,
 unmatched numeric NOT NULL DEFAULT 0 CHECK(unmatched>=0 AND unmatched<1000000000000),
 return_event_id uuid UNIQUE REFERENCES household.pantry_returns(event_id),
 recorded_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(stock_id,revision),
 FOREIGN KEY(household_id,stock_id) REFERENCES household.pantry_stock(household_id,id),
 CHECK((kind='RETURN')=(return_event_id IS NOT NULL)),
 CHECK(kind='RETURN' OR unmatched=0),
 CHECK(kind='BASELINE' OR actor_id IS NOT NULL),
 CHECK(CASE WHEN kind IN ('OPENING','BASELINE') THEN prior=0
 WHEN kind='ADD' THEN balance>prior
 WHEN kind='CORRECT' THEN balance<>prior
 WHEN kind='RETURN' THEN balance<=prior
 ELSE balance<prior END)
);
INSERT INTO household.pantry_movements(household_id,stock_id,revision,kind,unit_id,prior,balance)
 SELECT household_id,id,revision,'BASELINE',unit_id,0,quantity FROM household.pantry_stock;
CREATE TRIGGER immutable_pantry_movement BEFORE UPDATE OR DELETE ON household.pantry_movements
 FOR EACH ROW EXECUTE FUNCTION household.reject_plan_mutation();

CREATE FUNCTION household.pantry_opening() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 INSERT INTO household.pantry_movements(household_id,stock_id,revision,actor_id,kind,unit_id,prior,balance)
 VALUES(NEW.household_id,NEW.id,NEW.revision,NEW.created_by,'OPENING',NEW.unit_id,0,NEW.quantity);
 RETURN NEW;
END $$;
CREATE TRIGGER pantry_opening AFTER INSERT ON household.pantry_stock
 FOR EACH ROW EXECUTE FUNCTION household.pantry_opening();

CREATE FUNCTION household.pantry_return_movement() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 INSERT INTO household.pantry_movements(household_id,stock_id,revision,actor_id,kind,unit_id,prior,balance,unmatched,return_event_id)
 SELECT s.household_id,s.id,s.revision,e.actor_id,'RETURN',s.unit_id,s.quantity+NEW.deducted,s.quantity,NEW.unmatched,NEW.event_id
 FROM household.pantry_imports i JOIN household.pantry_stock s ON s.id=i.stock_id
 JOIN household.trip_events e ON e.id=NEW.event_id WHERE i.purchase_id=NEW.purchase_id;
 IF NOT FOUND THEN RAISE EXCEPTION 'Missing return source' USING ERRCODE='23514'; END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER pantry_return_movement AFTER INSERT ON household.pantry_returns
 FOR EACH ROW EXECUTE FUNCTION household.pantry_return_movement();

-- Defer until the corresponding manual or refund entry has been written.
CREATE FUNCTION household.verify_pantry_change() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 IF NEW.revision<=OLD.revision OR NOT EXISTS(
 SELECT FROM household.pantry_movements WHERE stock_id=NEW.id AND revision=NEW.revision
 AND prior=OLD.quantity AND balance=NEW.quantity AND unit_id=NEW.unit_id AND household_id=NEW.household_id
 ) THEN RAISE EXCEPTION 'Stock change requires a matching movement' USING ERRCODE='23514'; END IF;
 RETURN NEW;
END $$;
CREATE CONSTRAINT TRIGGER require_pantry_movement AFTER UPDATE ON household.pantry_stock
 DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (OLD.quantity IS DISTINCT FROM NEW.quantity)
 EXECUTE FUNCTION household.verify_pantry_change();

CREATE VIEW household.pantry_audit AS
SELECT s.household_id,s.id AS stock_id,s.unit_id,s.quantity,
 trim_scale(sum(m.delta)) AS ledger_quantity,
 trim_scale(coalesce(sum(-m.delta) FILTER(WHERE m.kind='CONSUME'),0)) AS consumed,
 trim_scale(coalesce(sum(-m.delta) FILTER(WHERE m.kind='WASTE'),0)) AS wasted,
 trim_scale(coalesce(sum(-m.delta) FILTER(WHERE m.kind='SPOILAGE'),0)) AS spoiled,
 trim_scale(coalesce(sum(-m.delta) FILTER(WHERE m.kind='RETURN'),0)) AS returned,
 trim_scale(coalesce(sum(m.delta) FILTER(WHERE m.kind='CORRECT'),0)) AS correction_delta,
 coalesce(sum(m.delta)=s.quantity AND bool_and(m.unit_id=s.unit_id),false) AS balanced
FROM household.pantry_stock s LEFT JOIN household.pantry_movements m ON m.stock_id=s.id GROUP BY s.id;
REVOKE ALL ON household.pantry_movements,household.pantry_audit FROM PUBLIC;
REVOKE ALL ON FUNCTION household.pantry_opening(),household.pantry_return_movement(),household.verify_pantry_change() FROM PUBLIC;
