LOCK TABLE identity.email_verifications IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT FROM identity.email_verifications WHERE delivery_nonce IS NOT NULL
               AND expires_at>clock_timestamp()) THEN
        RAISE EXCEPTION 'Live mailbox jobs exist. Refusing rollback.';
    END IF;
END $$;
DROP TRIGGER reset_local_mail ON identity.email_verifications;
DROP FUNCTION identity.reset_local_mail();
DROP INDEX identity.email_queue_due;
ALTER TABLE identity.email_verifications DROP CONSTRAINT mail_job_valid,
    DROP COLUMN mail_state, DROP COLUMN mail_attempts, DROP COLUMN mail_due,
    DROP COLUMN mail_template, DROP COLUMN mail_ready_at;
