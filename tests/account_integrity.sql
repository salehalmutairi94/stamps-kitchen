-- Disposable integration database only. No fixture survives.
BEGIN;
DO $$
DECLARE
    a uuid;
    g uuid;
    s uuid;
    gs uuid;
    d bytea := decode(repeat('01',32),'hex');
    r bytea := decode(repeat('02',32),'hex');
    other bytea := decode(repeat('03',32),'hex');
    later timestamptz := now() + interval '1 hour';
BEGIN
    INSERT INTO identity.accounts(kind,locale) VALUES ('GUEST','ar-KW') RETURNING id INTO g;
    INSERT INTO identity.accounts(kind,locale,email,display_name,terms_version,accepted_at)
        VALUES ('REGISTERED','en','Case@example.invalid','Saleh','test',now()) RETURNING id INTO a;
    BEGIN
        INSERT INTO identity.accounts(kind,locale,email,display_name,terms_version,accepted_at)
            VALUES ('REGISTERED','en','case@example.invalid','Other','test',now());
        RAISE EXCEPTION 'Duplicate normalized email accepted';
    EXCEPTION WHEN unique_violation THEN NULL; END;
    BEGIN
        INSERT INTO identity.passwords(account_id,password_phc) VALUES (a,'plaintext');
        RAISE EXCEPTION 'Unencoded password accepted';
    EXCEPTION WHEN check_violation THEN NULL; END;
    BEGIN
        INSERT INTO identity.passwords(account_id,password_phc) VALUES (g,'$argon2id$v=19$fixture');
        RAISE EXCEPTION 'Guest password accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL; END;
    INSERT INTO identity.sessions(account_id,kind,expires_at) VALUES (a,'REGISTERED',later) RETURNING id INTO s;
    INSERT INTO identity.sessions(account_id,kind,expires_at) VALUES (g,'GUEST',later) RETURNING id INTO gs;
    BEGIN
        INSERT INTO identity.tokens(digest,session_id,kind,purpose,expires_at) VALUES (other,gs,'GUEST','REFRESH',later);
        RAISE EXCEPTION 'Guest refresh accepted';
    EXCEPTION WHEN check_violation THEN NULL; END;
    INSERT INTO identity.tokens(digest,session_id,kind,purpose,expires_at)
        VALUES (d,s,'REGISTERED','ACCESS',later),(r,s,'REGISTERED','REFRESH',later);
    IF EXISTS (SELECT FROM identity.v_valid_access WHERE session_id=s) THEN
        RAISE EXCEPTION 'Unverified access accepted';
    END IF;
    UPDATE identity.accounts SET verified_at=now() WHERE id=a;
    IF NOT EXISTS (SELECT FROM identity.v_valid_access WHERE digest=d AND account_id=a)
       OR EXISTS (SELECT FROM identity.v_valid_access WHERE digest=r) THEN
        RAISE EXCEPTION 'Access and refresh isolation failed';
    END IF;
    BEGIN
        INSERT INTO identity.tokens(digest,session_id,kind,purpose,expires_at) VALUES (other,s,'REGISTERED','REFRESH',later);
        RAISE EXCEPTION 'Second live refresh accepted';
    EXCEPTION WHEN unique_violation THEN NULL; END;
    UPDATE identity.tokens SET consumed_at=now() WHERE digest=r;
    INSERT INTO identity.tokens(digest,session_id,kind,purpose,expires_at) VALUES (other,s,'REGISTERED','REFRESH',later);
    UPDATE identity.accounts SET disabled_at=now() WHERE id=a;
    IF EXISTS (SELECT FROM identity.v_valid_access WHERE digest=d) THEN RAISE EXCEPTION 'Disabled account accepted'; END IF;
    UPDATE identity.accounts SET disabled_at=NULL WHERE id=a;
    UPDATE identity.sessions SET revoked_at=now() WHERE id=s;
    IF EXISTS (SELECT FROM identity.v_valid_access WHERE digest=d) THEN RAISE EXCEPTION 'Revoked session accepted'; END IF;
    INSERT INTO identity.tokens(digest,session_id,kind,purpose,expires_at)
        VALUES (decode(repeat('04',32),'hex'),gs,'GUEST','ACCESS',later);
    IF NOT EXISTS (SELECT FROM identity.v_valid_access WHERE session_id=gs) THEN RAISE EXCEPTION 'Valid guest rejected'; END IF;
    UPDATE identity.tokens SET issued_at=now()-interval '2 hours', expires_at=now()-interval '1 hour' WHERE session_id=gs;
    IF EXISTS (SELECT FROM identity.v_valid_access WHERE session_id=gs) THEN RAISE EXCEPTION 'Expired token accepted'; END IF;
END $$;
ROLLBACK;
