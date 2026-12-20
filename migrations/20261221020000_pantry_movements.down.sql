DO $$
BEGIN
 IF EXISTS(SELECT FROM household.pantry_movements WHERE kind<>'BASELINE') THEN
 RAISE EXCEPTION 'Preserve stock history before rolling back movements';
 END IF;
END $$;
DROP VIEW household.pantry_audit;
DROP TRIGGER require_pantry_movement ON household.pantry_stock;
DROP TRIGGER pantry_return_movement ON household.pantry_returns;
DROP TRIGGER pantry_opening ON household.pantry_stock;
DROP FUNCTION household.verify_pantry_change();
DROP FUNCTION household.pantry_return_movement();
DROP FUNCTION household.pantry_opening();
DROP TABLE household.pantry_movements;
