DO $$
BEGIN
 IF EXISTS(SELECT FROM household.pantry_imports) THEN
 RAISE EXCEPTION 'Reconcile imported lots before removing pantry linkage';
 END IF;
END $$;
DROP VIEW household.pantry_lots;
DROP TRIGGER reconcile_pantry_return ON household.trip_events;
DROP FUNCTION household.reconcile_pantry_return();
DROP TABLE household.pantry_returns;
DROP TABLE household.pantry_imports;
ALTER TABLE household.shopping_lists DROP CONSTRAINT pantry_list_scope;
