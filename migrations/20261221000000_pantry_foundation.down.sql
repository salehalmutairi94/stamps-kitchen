DO $$
BEGIN
 IF EXISTS(SELECT FROM household.pantry_stock) OR EXISTS(SELECT FROM household.pantry_locations)
 OR EXISTS(SELECT FROM household.pantry_requests) THEN
 RAISE EXCEPTION 'Refusing to remove existing pantry data';
 END IF;
END $$;
DROP VIEW household.pantry_entries;
DROP VIEW household.pantry_balances;
DROP TABLE household.pantry_requests;
DROP TABLE household.pantry_stock;
DROP TABLE household.pantry_locations;
