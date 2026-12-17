-- One current challenge per registered account. Pickup removes the nonce.
CREATE TABLE identity.password_resets (
 account_id uuid PRIMARY KEY REFERENCES identity.passwords(account_id) ON DELETE CASCADE,
 email_key text NOT NULL,
 token_digest bytea UNIQUE NOT NULL CHECK(octet_length(token_digest)=32),
 delivery_nonce uuid UNIQUE,
 issued_at timestamptz NOT NULL,
 expires_at timestamptz NOT NULL,
 mail_state text NOT NULL DEFAULT 'QUEUED',
 mail_attempts integer NOT NULL DEFAULT 0 CHECK(mail_attempts BETWEEN 0 AND 5),
 mail_due timestamptz,
 mail_template text,
 mail_ready_at timestamptz,
 CHECK(isfinite(issued_at) AND expires_at=issued_at+interval '15 minutes'),
 CHECK(mail_state IN ('QUEUED','READY','FAILED','EXPIRED','PICKED')),
 CHECK((mail_state='PICKED')=(delivery_nonce IS NULL)),
 CHECK((mail_state='QUEUED')=(mail_due IS NOT NULL)),
 CHECK(mail_state<>'QUEUED' OR mail_attempts<5),
 CHECK((mail_state='READY')=(mail_ready_at IS NOT NULL)),
 CHECK((mail_state='READY')=(mail_template IS NOT NULL)),
 CHECK(mail_template IS NULL OR (strpos(mail_template,'{token}')>0 AND strpos(mail_template,'skp1_')=0))
);
REVOKE ALL ON identity.password_resets FROM PUBLIC;
CREATE INDEX reset_due ON identity.password_resets(mail_due) WHERE mail_state='QUEUED';
-- Invalidate pending credentials on changes outside the reset flow too.
CREATE FUNCTION identity.invalidate_reset() RETURNS trigger LANGUAGE plpgsql
SET search_path=pg_catalog AS $$
BEGIN
 IF TG_TABLE_NAME='accounts' THEN
   DELETE FROM identity.password_resets WHERE account_id=NEW.id;
 ELSE
   DELETE FROM identity.password_resets WHERE account_id=NEW.account_id;
 END IF;
 RETURN NEW;
END $$;
REVOKE ALL ON FUNCTION identity.invalidate_reset() FROM PUBLIC;
CREATE TRIGGER invalidate_reset_account AFTER UPDATE OF email,disabled_at,verified_at
ON identity.accounts FOR EACH ROW EXECUTE FUNCTION identity.invalidate_reset();
CREATE TRIGGER invalidate_reset_password AFTER UPDATE OF password_phc
ON identity.passwords FOR EACH ROW EXECUTE FUNCTION identity.invalidate_reset();
