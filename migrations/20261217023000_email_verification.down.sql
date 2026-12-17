-- Run inside a transaction. Preserve account verification timestamps.
LOCK TABLE identity.accounts IN SHARE ROW EXCLUSIVE MODE;
LOCK TABLE identity.email_verifications IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM identity.email_verifications WHERE expires_at>clock_timestamp()) THEN
        RAISE EXCEPTION 'Outstanding email verification challenges. Refusing rollback.';
    END IF;
END $$;
DROP TRIGGER invalidate_email_verification ON identity.accounts;
DROP FUNCTION identity.invalidate_email_verification();
DROP FUNCTION identity.consume_email_verification(bytea);
DROP FUNCTION identity.issue_email_verification(uuid,text,bytea);
DROP TABLE identity.email_verifications;
