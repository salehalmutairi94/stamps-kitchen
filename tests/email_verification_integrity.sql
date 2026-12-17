-- Synthetic fixtures only. All writes are rolled back.
BEGIN;
DO $$
DECLARE
    a uuid := uuidv7();
    b uuid := uuidv7();
    g uuid := uuidv7();
    addr text := a::text || '@example.invalid';
    other_addr text := b::text || '@example.invalid';
    k bytea := sha256(uuid_send(a));
    alt bytea := sha256(uuid_send(b));
BEGIN
    INSERT INTO identity.accounts(id,kind,locale,email,display_name,terms_version,accepted_at)
    VALUES (a,'REGISTERED','en',addr,'A','dev-v1',now()),
           (b,'REGISTERED','ar-KW',other_addr,'B','dev-v1',now());
    INSERT INTO identity.accounts(id,kind,locale) VALUES (g,'GUEST','en');
    IF identity.issue_email_verification(g,addr,k) THEN RAISE EXCEPTION 'Guest'; END IF;
    IF identity.issue_email_verification(a,other_addr,k) THEN RAISE EXCEPTION 'Wrong address'; END IF;
    BEGIN
        PERFORM identity.issue_email_verification(a,addr,decode('00','hex'));
        RAISE EXCEPTION 'Short digest';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    IF NOT identity.issue_email_verification(a,addr,k) THEN RAISE EXCEPTION 'Issue'; END IF;
    IF identity.issue_email_verification(a,addr,k) THEN RAISE EXCEPTION 'Duplicate extended'; END IF;
    BEGIN
        PERFORM identity.issue_email_verification(b,other_addr,k);
        RAISE EXCEPTION 'Digest collision';
    EXCEPTION WHEN unique_violation THEN NULL;
    END;
    IF NOT identity.issue_email_verification(a,addr,alt) THEN RAISE EXCEPTION 'Replacement'; END IF;
    IF identity.consume_email_verification(k) THEN RAISE EXCEPTION 'Old key'; END IF;
    UPDATE identity.email_verifications SET issued_at=now()-interval '31 minutes',
        expires_at=now()-interval '1 minute' WHERE account_id=a;
    IF identity.consume_email_verification(alt) THEN RAISE EXCEPTION 'Expired'; END IF;
    IF NOT identity.issue_email_verification(a,addr,k) THEN RAISE EXCEPTION 'Reissue'; END IF;
    UPDATE identity.accounts SET email='changed-'||addr WHERE id=a;
    UPDATE identity.accounts SET email=addr WHERE id=a;
    IF identity.consume_email_verification(k) THEN RAISE EXCEPTION 'Address changed'; END IF;
    IF NOT identity.issue_email_verification(a,addr,alt) THEN RAISE EXCEPTION 'Reissue'; END IF;
    UPDATE identity.accounts SET disabled_at=clock_timestamp() WHERE id=a;
    IF identity.issue_email_verification(a,addr,k) THEN RAISE EXCEPTION 'Disabled'; END IF;
    UPDATE identity.accounts SET disabled_at=NULL WHERE id=a;
    IF identity.consume_email_verification(alt) THEN RAISE EXCEPTION 'Re-enabled'; END IF;
    IF NOT identity.issue_email_verification(a,addr,k) THEN RAISE EXCEPTION 'Reissue'; END IF;
    IF NOT identity.consume_email_verification(k) THEN RAISE EXCEPTION 'Verify'; END IF;
    IF identity.consume_email_verification(k) THEN RAISE EXCEPTION 'Replay'; END IF;
    IF identity.issue_email_verification(a,addr,alt) THEN RAISE EXCEPTION 'Verified'; END IF;
    IF (SELECT verified_at IS NULL FROM identity.accounts WHERE id=a)
        OR (SELECT verified_at IS NOT NULL FROM identity.accounts WHERE id=b)
        OR EXISTS (SELECT FROM identity.email_verifications WHERE account_id IN (a,b,g))
        THEN RAISE EXCEPTION 'Account isolation'; END IF;
    RAISE NOTICE 'SK-DEV-004H1 email verification checks passed';
END $$;
ROLLBACK;
