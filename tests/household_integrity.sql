-- Run only in the disposable integration database.
BEGIN;
DO $$
DECLARE
    a uuid; b uuid; c uuid; g uuid; h uuid; h2 uuid; pending uuid;
    candidate uuid;
    expiry timestamptz:=statement_timestamp()+interval '1 hour';
BEGIN
    INSERT INTO identity.accounts(kind,locale,email,display_name,terms_version,accepted_at,verified_at)
    VALUES ('REGISTERED','ar-KW','owner@example.invalid','صالح','test',now(),now()) RETURNING id INTO a;
    INSERT INTO identity.accounts(kind,locale,email,display_name,terms_version,accepted_at,verified_at)
    VALUES ('REGISTERED','en','editor@example.invalid','Second','test',now(),now()) RETURNING id INTO b;
    INSERT INTO identity.accounts(kind,locale,email,display_name,terms_version,accepted_at)
    VALUES ('REGISTERED','en','third@example.invalid','Third','test',now()) RETURNING id INTO c;
    INSERT INTO identity.accounts(kind,locale) VALUES ('GUEST','ar-KW') RETURNING id INTO g;

    BEGIN
        INSERT INTO household.households(name,owner_user_id) VALUES ('Missing owner',a);
        SET CONSTRAINTS ALL IMMEDIATE;
        RAISE EXCEPTION 'Missing owner accepted';
    EXCEPTION WHEN foreign_key_violation THEN NULL; END;
    INSERT INTO household.households(name,owner_user_id) VALUES ('بيت العائلة',a) RETURNING id INTO h;
    INSERT INTO household.memberships(household_id,user_id,role) VALUES(h,a,'OWNER');
    INSERT INTO household.households(name,owner_user_id) VALUES ('Second home',b) RETURNING id INTO h2;
    INSERT INTO household.memberships(household_id,user_id,role) VALUES(h2,b,'OWNER');
    SET CONSTRAINTS ALL IMMEDIATE;
    IF NOT EXISTS(SELECT FROM household.households WHERE id=h AND currency='KWD' AND timezone='Asia/Kuwait') THEN
        RAISE EXCEPTION 'Unexpected defaults';
    END IF;
    BEGIN
        DELETE FROM household.memberships WHERE household_id=h AND user_id=a;
        RAISE EXCEPTION 'Owner removed';
    EXCEPTION WHEN foreign_key_violation THEN NULL; END;
    BEGIN
        UPDATE household.households SET owner_user_id=b WHERE id=h;
        RAISE EXCEPTION 'Owner borrowed from another household';
    EXCEPTION WHEN foreign_key_violation THEN NULL; END;
    BEGIN
        INSERT INTO household.memberships(household_id,user_id,role) VALUES(h,b,'OWNER');
        RAISE EXCEPTION 'Second owner accepted';
    EXCEPTION WHEN unique_violation THEN NULL; END;
    FOREACH candidate IN ARRAY ARRAY[g,c] LOOP
        BEGIN
            INSERT INTO household.memberships(household_id,user_id,role) VALUES(h,candidate,'VIEWER');
            RAISE EXCEPTION 'Ineligible member accepted';
        EXCEPTION WHEN check_violation THEN NULL; END;
    END LOOP;
    UPDATE identity.accounts SET verified_at=now() WHERE id=c;
    BEGIN
        INSERT INTO household.invitations(household_id,invited_by,email_key,role,token_digest,expires_at)
        VALUES(h,b,'third@example.invalid','EDITOR',decode(repeat('11',32),'hex'),expiry);
        RAISE EXCEPTION 'Owner from other household issued an invitation';
    EXCEPTION WHEN check_violation THEN NULL; END;
    INSERT INTO household.invitations(household_id,invited_by,email_key,role,token_digest,expires_at)
    VALUES(h,a,'editor@example.invalid','EDITOR',decode(repeat('12',32),'hex'),expiry) RETURNING id INTO pending;
    BEGIN
        UPDATE household.invitations SET accepted_by=c WHERE id=pending;
        RAISE EXCEPTION 'Recipient mismatch accepted';
    EXCEPTION WHEN check_violation THEN NULL; END;
    BEGIN
        INSERT INTO household.invitations(household_id,invited_by,email_key,role,token_digest,expires_at)
        VALUES(h,a,'editor@example.invalid','VIEWER',decode(repeat('13',32),'hex'),expiry);
        RAISE EXCEPTION 'Duplicate open invitation';
    EXCEPTION WHEN unique_violation THEN NULL; END;
    UPDATE household.invitations SET accepted_by=b WHERE id=pending;
    IF NOT EXISTS(SELECT FROM household.v_active_memberships WHERE household_id=h AND user_id=b AND role='EDITOR') THEN
        RAISE EXCEPTION 'Acceptance did not create membership';
    END IF;
    BEGIN
        UPDATE household.invitations SET accepted_by=b WHERE id=pending;
        RAISE EXCEPTION 'Replay accepted';
    EXCEPTION WHEN check_violation THEN NULL; END;
    INSERT INTO household.invitations(household_id,invited_by,email_key,role,token_digest,expires_at)
    VALUES(h,a,'third@example.invalid','COOK',decode(repeat('14',32),'hex'),expiry) RETURNING id INTO pending;
    SET CONSTRAINTS ALL DEFERRED;
    UPDATE household.memberships SET role='EDITOR' WHERE household_id=h AND user_id=a;
    UPDATE household.memberships SET role='OWNER' WHERE household_id=h AND user_id=b;
    UPDATE household.households SET owner_user_id=b WHERE id=h;
    SET CONSTRAINTS ALL IMMEDIATE;
    IF NOT EXISTS(SELECT FROM household.households WHERE id=h AND revision=2 AND owner_user_id=b)
        OR NOT EXISTS(SELECT FROM household.invitations WHERE id=pending AND revoked_at IS NOT NULL)
        OR EXISTS(SELECT FROM household.memberships WHERE household_id=h2 AND user_id=a) THEN
        RAISE EXCEPTION 'Transfer or isolation failed';
    END IF;
    BEGIN
        UPDATE household.invitations SET accepted_by=c WHERE id=pending;
        RAISE EXCEPTION 'Revoked invitation accepted';
    EXCEPTION WHEN check_violation THEN NULL; END;
    UPDATE identity.accounts SET disabled_at=now() WHERE id=a;
    IF EXISTS(SELECT FROM household.v_active_memberships WHERE user_id=a) THEN
        RAISE EXCEPTION 'Disabled account remains visible';
    END IF;
    RAISE NOTICE 'SK-DEV-004G1 household integrity checks passed';
END $$;
ROLLBACK;
