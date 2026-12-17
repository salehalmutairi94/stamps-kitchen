-- One durable local job per outstanding H1 challenge. No plaintext credential.
ALTER TABLE identity.email_verifications
    ADD COLUMN mail_state text NOT NULL DEFAULT 'INACTIVE',
    ADD COLUMN mail_attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN mail_due timestamptz,
    ADD COLUMN mail_template text,
    ADD COLUMN mail_ready_at timestamptz;
UPDATE identity.email_verifications
SET mail_state='QUEUED', mail_due=issued_at WHERE delivery_nonce IS NOT NULL;
ALTER TABLE identity.email_verifications ADD CONSTRAINT mail_job_valid CHECK (
    mail_state IN ('INACTIVE','QUEUED','READY','FAILED','EXPIRED')
    AND (mail_state='INACTIVE')=(delivery_nonce IS NULL)
    AND (mail_state='QUEUED')=(mail_due IS NOT NULL)
    AND (mail_state='READY')=(mail_template IS NOT NULL)
    AND (mail_state='READY')=(mail_ready_at IS NOT NULL)
    AND mail_attempts BETWEEN 0 AND 5
    AND (mail_state<>'QUEUED' OR mail_attempts<5)
    AND (mail_state<>'READY' OR (mail_attempts>0 AND mail_ready_at<expires_at))
    AND (mail_template IS NULL OR (length(mail_template)<=512
         AND strpos(mail_template,'{token}')>0 AND strpos(mail_template,'ske1_')=0))
);
CREATE INDEX email_queue_due ON identity.email_verifications(mail_due,account_id)
    WHERE mail_state='QUEUED';

-- PostgreSQL runs this after H2's clear_email_delivery by trigger name.
CREATE FUNCTION identity.reset_local_mail() RETURNS trigger
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
    IF TG_OP='UPDATE' AND NEW.delivery_nonce IS NOT DISTINCT FROM OLD.delivery_nonce
       AND NEW.token_digest IS NOT DISTINCT FROM OLD.token_digest THEN
        RETURN NEW;
    END IF;
    NEW.mail_state := CASE WHEN NEW.delivery_nonce IS NULL THEN 'INACTIVE' ELSE 'QUEUED' END;
    NEW.mail_due := CASE WHEN NEW.delivery_nonce IS NOT NULL THEN NEW.issued_at END;
    NEW.mail_attempts := 0;
    NEW.mail_template := NULL;
    NEW.mail_ready_at := NULL;
    RETURN NEW;
END $$;
REVOKE ALL ON FUNCTION identity.reset_local_mail() FROM PUBLIC;
CREATE TRIGGER reset_local_mail BEFORE INSERT OR UPDATE OF token_digest,delivery_nonce
ON identity.email_verifications FOR EACH ROW EXECUTE FUNCTION identity.reset_local_mail();
