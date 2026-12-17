-- One outstanding challenge per account. Only purpose-specific digests enter SQL.
CREATE TABLE identity.email_verifications (
    account_id uuid PRIMARY KEY REFERENCES identity.accounts(id) ON DELETE CASCADE,
    token_digest bytea NOT NULL UNIQUE CHECK (octet_length(token_digest)=32),
    issued_at timestamptz NOT NULL CHECK (isfinite(issued_at)),
    expires_at timestamptz NOT NULL CHECK (isfinite(expires_at)),
    CHECK (expires_at > issued_at AND expires_at <= issued_at + interval '30 minutes')
);
CREATE INDEX email_verifications_expiry ON identity.email_verifications(expires_at);
REVOKE ALL ON identity.email_verifications FROM PUBLIC;

-- Changing the address back cannot restore a previous challenge.
CREATE FUNCTION identity.invalidate_email_verification() RETURNS trigger
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
    DELETE FROM identity.email_verifications WHERE account_id=OLD.id;
    RETURN NULL;
END $$;
CREATE TRIGGER invalidate_email_verification AFTER UPDATE ON identity.accounts
FOR EACH ROW WHEN (OLD.email_key IS DISTINCT FROM NEW.email_key
    OR OLD.kind IS DISTINCT FROM NEW.kind
    OR OLD.disabled_at IS DISTINCT FROM NEW.disabled_at
    OR OLD.verified_at IS DISTINCT FROM NEW.verified_at)
EXECUTE FUNCTION identity.invalidate_email_verification();

-- Caller supplies the canonical address to which the message will be delivered.
CREATE FUNCTION identity.issue_email_verification(p_id uuid,p_email_key text,p_digest bytea)
RETURNS boolean LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE
    issued timestamptz;
BEGIN
    PERFORM 1 FROM identity.accounts
    WHERE id=p_id AND kind='REGISTERED' AND email_key=p_email_key
      AND disabled_at IS NULL AND verified_at IS NULL FOR UPDATE;
    IF NOT FOUND THEN RETURN false; END IF;
    issued := clock_timestamp();
    INSERT INTO identity.email_verifications AS v(account_id,token_digest,issued_at,expires_at)
    VALUES(p_id,p_digest,issued,issued+interval '30 minutes')
    ON CONFLICT(account_id) DO UPDATE SET token_digest=excluded.token_digest,
        issued_at=excluded.issued_at, expires_at=excluded.expires_at
    WHERE v.token_digest<>excluded.token_digest;
    RETURN FOUND;
END $$;

-- Both writers lock the account first and check the digest after any wait.
CREATE FUNCTION identity.consume_email_verification(p_digest bytea)
RETURNS boolean LANGUAGE plpgsql SET search_path=pg_catalog AS $$
DECLARE
    subject uuid;
    checked_at timestamptz;
BEGIN
    SELECT account_id INTO subject FROM identity.email_verifications WHERE token_digest=p_digest;
    IF NOT FOUND THEN RETURN false; END IF;
    PERFORM 1 FROM identity.accounts WHERE id=subject AND kind='REGISTERED'
        AND disabled_at IS NULL AND verified_at IS NULL FOR UPDATE;
    IF NOT FOUND THEN RETURN false; END IF;
    checked_at := clock_timestamp();
    DELETE FROM identity.email_verifications
    WHERE account_id=subject AND token_digest=p_digest
      AND issued_at<=checked_at AND expires_at>checked_at;
    IF NOT FOUND THEN RETURN false; END IF;
    UPDATE identity.accounts SET verified_at=checked_at WHERE id=subject;
    IF NOT FOUND THEN RAISE EXCEPTION 'Verification update failed'; END IF;
    RETURN true;
END $$;
REVOKE ALL ON FUNCTION identity.issue_email_verification(uuid,text,bytea),
    identity.consume_email_verification(bytea),identity.invalidate_email_verification() FROM PUBLIC;
