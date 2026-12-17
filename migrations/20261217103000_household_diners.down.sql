LOCK TABLE household.diners,household.diner_keys IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
 IF EXISTS(SELECT FROM household.diners) OR EXISTS(SELECT FROM household.diner_keys) THEN
  RAISE EXCEPTION 'Refusing to discard diner profiles or request history';
 END IF;
END $$;
DROP TABLE household.diner_keys;
DROP TABLE household.diners;
