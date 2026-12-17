LOCK TABLE household.transfer_keys IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM household.transfer_keys
               WHERE created_at > statement_timestamp()-interval '24 hours') THEN
        RAISE EXCEPTION 'Live ownership transfer keys exist. Refusing rollback.';
    END IF;
END $$;
DROP TABLE household.transfer_keys;
