-- Preserve retry guarantees until the retention window has elapsed.
LOCK TABLE household.creation_keys IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM household.creation_keys
               WHERE created_at > statement_timestamp() - interval '24 hours') THEN
        RAISE EXCEPTION 'Unexpired household creation keys exist. Refusing rollback.';
    END IF;
END $$;
DROP TABLE household.creation_keys;
