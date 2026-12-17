LOCK TABLE household.invitation_keys IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM household.invitation_keys
               WHERE created_at > statement_timestamp()-interval '24 hours') THEN
        RAISE EXCEPTION 'Unexpired invitation retry records exist. Refusing rollback.';
    END IF;
END $$;
DROP TABLE household.invitation_keys;
