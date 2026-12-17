-- A non-null nonce marks pending local delivery. It is not a bearer credential.
ALTER TABLE identity.email_verifications ADD COLUMN delivery_nonce uuid;
CREATE UNIQUE INDEX email_delivery_nonce ON identity.email_verifications(delivery_nonce)
    WHERE delivery_nonce IS NOT NULL;

-- Replacing a digest through H1 must invalidate the previous delivery marker.
CREATE FUNCTION identity.clear_email_delivery() RETURNS trigger
LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
    NEW.delivery_nonce := NULL;
    RETURN NEW;
END $$;
CREATE TRIGGER clear_email_delivery BEFORE UPDATE OF token_digest ON identity.email_verifications
FOR EACH ROW WHEN (OLD.token_digest IS DISTINCT FROM NEW.token_digest)
EXECUTE FUNCTION identity.clear_email_delivery();
REVOKE ALL ON FUNCTION identity.clear_email_delivery() FROM PUBLIC;
