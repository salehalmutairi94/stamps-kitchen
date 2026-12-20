ALTER TABLE household.shopping_lists ADD CONSTRAINT pantry_list_scope UNIQUE(household_id,id);
CREATE TABLE household.pantry_imports(
 purchase_id uuid PRIMARY KEY,
 household_id uuid NOT NULL,
 list_id uuid NOT NULL,
 stock_id uuid NOT NULL UNIQUE,
 product_id uuid NOT NULL REFERENCES grocery.products(id),
 per_pack numeric NOT NULL CHECK(per_pack>0 AND per_pack<1000000000000 AND scale(per_pack)<=6),
 imported_packages bigint NOT NULL CHECK(imported_packages>0),
 net_packages bigint NOT NULL CHECK(net_packages BETWEEN 0 AND imported_packages),
 shortfall numeric NOT NULL DEFAULT 0 CHECK(shortfall>=0 AND shortfall<1000000000000),
 imported_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 FOREIGN KEY(household_id,list_id) REFERENCES household.shopping_lists(household_id,id),
 FOREIGN KEY(list_id,purchase_id) REFERENCES household.shopping_purchases(list_id,id),
 FOREIGN KEY(household_id,stock_id) REFERENCES household.pantry_stock(household_id,id)
);
CREATE INDEX pantry_import_scope ON household.pantry_imports(household_id,list_id);
CREATE TABLE household.pantry_returns(
 event_id uuid PRIMARY KEY REFERENCES household.trip_events(id),
 purchase_id uuid NOT NULL REFERENCES household.pantry_imports(purchase_id),
 packages bigint NOT NULL CHECK(packages>0),
 deducted numeric NOT NULL CHECK(deducted>=0),
 unmatched numeric NOT NULL CHECK(unmatched>=0)
);
CREATE TRIGGER immutable_pantry_return BEFORE UPDATE OR DELETE ON household.pantry_returns
 FOR EACH ROW EXECUTE FUNCTION household.reject_plan_mutation();

-- A refund contains the resulting package balance, not a second delta.
CREATE FUNCTION household.reconcile_pantry_return() RETURNS trigger
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE
 src household.pantry_imports%ROWTYPE;
 remaining numeric;
 amount numeric;
 taken numeric;
BEGIN
 SELECT * INTO src FROM household.pantry_imports
 WHERE purchase_id=NEW.purchase_id AND list_id=NEW.list_id FOR UPDATE;
 IF NOT FOUND OR NEW.packages=src.net_packages THEN RETURN NEW; END IF;
 IF NEW.packages>src.net_packages THEN
 RAISE EXCEPTION 'Refund increased imported stock' USING ERRCODE='23514';
 END IF;
 SELECT quantity INTO STRICT remaining FROM household.pantry_stock WHERE id=src.stock_id FOR UPDATE;
 amount:=(src.net_packages-NEW.packages)*src.per_pack;
 taken:=least(remaining,amount);
 UPDATE household.pantry_stock SET quantity=quantity-taken,revision=revision+1 WHERE id=src.stock_id;
 UPDATE household.pantry_imports SET net_packages=NEW.packages,shortfall=shortfall+(amount-taken)
 WHERE purchase_id=src.purchase_id;
 INSERT INTO household.pantry_returns(event_id,purchase_id,packages,deducted,unmatched)
 VALUES(NEW.id,src.purchase_id,src.net_packages-NEW.packages,taken,amount-taken);
 RETURN NEW;
END $$;
CREATE TRIGGER reconcile_pantry_return AFTER INSERT ON household.trip_events
 FOR EACH ROW WHEN (NEW.kind='REFUND') EXECUTE FUNCTION household.reconcile_pantry_return();

CREATE VIEW household.pantry_lots AS
SELECT e.household_id,e.id,e.location_id,
 CASE WHEN s.quantity=0 THEN 'EMPTY'
 WHEN s.expires_on IS NULL THEN 'UNDATED'
 WHEN s.expires_on<k.today THEN 'EXPIRED'
 WHEN s.expires_on=k.today THEN 'TODAY'
 WHEN s.expires_on<=k.today+7 THEN 'SOON' ELSE 'LATER' END AS expiry_status,
 e.doc||jsonb_build_object('source',CASE WHEN i.stock_id IS NULL THEN 'MANUAL' ELSE 'PURCHASE' END,
 'location_id',s.location_id,'expires_on',to_char(s.expires_on,'YYYY-MM-DD'),
 'days_to_expiry',s.expires_on-k.today,'unit',u.code,
 'name_ar',coalesce(f.name_ar,t.name_ar),'name_en',coalesce(f.name_en,t.name_en),
 'unmatched_return_quantity',trim_scale(coalesce(i.shortfall,0))::text) AS doc
FROM household.pantry_entries e JOIN household.pantry_stock s ON s.id=e.id
JOIN food.units u ON u.id=s.unit_id JOIN grocery.item_types t ON t.id=s.item_type_id
LEFT JOIN food.ingredients f ON f.id=s.ingredient_id
LEFT JOIN household.pantry_imports i ON i.stock_id=s.id
CROSS JOIN (SELECT (statement_timestamp() AT TIME ZONE 'Asia/Kuwait')::date AS today) k;
REVOKE ALL ON household.pantry_imports,household.pantry_returns,household.pantry_lots FROM PUBLIC;
REVOKE ALL ON FUNCTION household.reconcile_pantry_return() FROM PUBLIC;
