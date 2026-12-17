-- SQLx runs this in a transaction. Refuse to roll back a populated installation.
LOCK TABLE identity.accounts IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM identity.accounts) THEN
        RAISE EXCEPTION 'Account data exists. Refusing destructive rollback.';
    END IF;
END $$;
DROP VIEW identity.v_valid_access;
DROP TABLE identity.tokens;
DROP TABLE identity.sessions;
DROP TABLE identity.passwords;
DROP TABLE identity.accounts;
