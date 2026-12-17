LOCK TABLE household.equipment_settings,household.equipment_items,food.equipment IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM household.equipment_settings) OR (SELECT count(*) FROM food.equipment)<>28 THEN
 RAISE EXCEPTION 'Refusing to discard household settings or a changed catalogue count';
 END IF;
END $$;
DROP FUNCTION household.equipment_compatible(uuid,uuid[]);
DROP TABLE household.equipment_items,household.equipment_settings,food.equipment;
DROP FUNCTION household.check_equipment();
