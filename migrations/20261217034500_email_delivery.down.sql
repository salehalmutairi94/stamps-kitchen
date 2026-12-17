LOCK TABLE identity.email_verifications IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM identity.email_verifications
               WHERE delivery_nonce IS NOT NULL AND expires_at>clock_timestamp()) THEN
        RAISE EXCEPTION 'Pending email delivery. Refusing rollback.';
    END IF;
END $$;
DROP TRIGGER clear_email_delivery ON identity.email_verifications;
DROP FUNCTION identity.clear_email_delivery();
ALTER TABLE identity.email_verifications DROP COLUMN delivery_nonce;
