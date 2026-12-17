-- SK-DEV-004G1. The foundation migration owns the household schema.
CREATE TABLE household.households (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    name text NOT NULL CHECK (name ~ '[^[:space:]]' AND name !~ '[[:cntrl:]]'),
    currency text NOT NULL DEFAULT 'KWD' CHECK (currency = 'KWD'),
    timezone text NOT NULL DEFAULT 'Asia/Kuwait' CHECK (timezone = 'Asia/Kuwait'),
    owner_user_id uuid NOT NULL,
    owner_role text GENERATED ALWAYS AS ('OWNER'::text) STORED,
    revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0),
    created_at timestamptz NOT NULL DEFAULT now()
);

-- These are login accounts. Diners without accounts are a separate domain.
CREATE TABLE household.memberships (
    household_id uuid NOT NULL REFERENCES household.households(id),
    user_id uuid NOT NULL,
    account_kind text GENERATED ALWAYS AS ('REGISTERED'::text) STORED,
    role text NOT NULL CHECK (role IN ('OWNER','EDITOR','SHOPPER','COOK','VIEWER')),
    revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0),
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (household_id,user_id),
    FOREIGN KEY (user_id,account_kind) REFERENCES identity.accounts(id,kind),
    UNIQUE (household_id,user_id,role)
);
CREATE UNIQUE INDEX household_one_owner ON household.memberships(household_id) WHERE role='OWNER';
CREATE INDEX memberships_by_user ON household.memberships(user_id,household_id);

-- At commit the owner must be the OWNER member of this exact household.
ALTER TABLE household.households ADD CONSTRAINT household_owner_membership
    FOREIGN KEY (id,owner_user_id,owner_role)
    REFERENCES household.memberships(household_id,user_id,role)
    DEFERRABLE INITIALLY DEFERRED;

CREATE TABLE household.invitations (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    household_id uuid NOT NULL REFERENCES household.households(id),
    invited_by uuid NOT NULL REFERENCES identity.accounts(id),
    email_key text NOT NULL CHECK (email_key = lower(btrim(email_key))
        AND email_key ~ '^[^[:space:]@]+@[^[:space:]@]+$'),
    role text NOT NULL CHECK (role IN ('EDITOR','SHOPPER','COOK','VIEWER')),
    token_digest bytea NOT NULL UNIQUE CHECK (octet_length(token_digest)=32),
    created_at timestamptz NOT NULL DEFAULT statement_timestamp(),
    expires_at timestamptz NOT NULL,
    accepted_at timestamptz,
    accepted_by uuid REFERENCES identity.accounts(id),
    revoked_at timestamptz,
    CHECK (isfinite(created_at) AND isfinite(expires_at) AND expires_at>created_at),
    CHECK ((accepted_at IS NULL)=(accepted_by IS NULL)),
    CHECK (accepted_at IS NULL OR (accepted_at>=created_at AND accepted_at<expires_at)),
    CHECK (revoked_at IS NULL OR (isfinite(revoked_at) AND revoked_at>=created_at AND accepted_at IS NULL))
);
-- Reissue closes any outstanding row first, including an expired invitation.
CREATE UNIQUE INDEX invitation_open ON household.invitations(household_id,email_key)
    WHERE accepted_at IS NULL AND revoked_at IS NULL;

CREATE FUNCTION household.guard_membership() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP='UPDATE' THEN
        IF (OLD.household_id,OLD.user_id,OLD.joined_at) IS DISTINCT FROM
           (NEW.household_id,NEW.user_id,NEW.joined_at) THEN
            RAISE EXCEPTION 'Membership identity is immutable' USING ERRCODE='23514';
        END IF;
        NEW.revision := OLD.revision+1;
    ELSE
        NEW.revision := 1;
    END IF;
    -- Allow an unavailable former owner to be demoted during recovery.
    IF TG_OP='INSERT' OR NEW.role='OWNER' THEN
        PERFORM 1 FROM identity.accounts WHERE id=NEW.user_id AND kind='REGISTERED'
          AND verified_at<=statement_timestamp() AND disabled_at IS NULL FOR SHARE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'Ineligible household member' USING ERRCODE='23514';
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_member BEFORE INSERT OR UPDATE ON household.memberships
    FOR EACH ROW EXECUTE FUNCTION household.guard_membership();

CREATE FUNCTION household.guard_invitation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP='UPDATE' THEN
        IF OLD.accepted_at IS NOT NULL OR OLD.revoked_at IS NOT NULL OR
           (OLD.id,OLD.household_id,OLD.invited_by,OLD.email_key,OLD.role,OLD.token_digest,OLD.created_at,OLD.expires_at)
           IS DISTINCT FROM
           (NEW.id,NEW.household_id,NEW.invited_by,NEW.email_key,NEW.role,NEW.token_digest,NEW.created_at,NEW.expires_at) THEN
            RAISE EXCEPTION 'Invitation cannot be rewritten' USING ERRCODE='23514';
        END IF;
        IF NEW.revoked_at IS NOT NULL AND NEW.accepted_at IS NULL AND NEW.accepted_by IS NULL THEN
            NEW.revoked_at:=statement_timestamp();
            RETURN NEW;
        END IF;
        IF NEW.accepted_by IS NULL OR NEW.expires_at<=statement_timestamp() THEN
            RAISE EXCEPTION 'Invalid invitation transition' USING ERRCODE='23514';
        END IF;
        NEW.accepted_at:=statement_timestamp();
        PERFORM 1 FROM identity.accounts WHERE id=NEW.accepted_by AND kind='REGISTERED'
          AND email_key=NEW.email_key AND disabled_at IS NULL AND verified_at<=statement_timestamp() FOR SHARE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'Invitation recipient mismatch' USING ERRCODE='23514';
        END IF;
        INSERT INTO household.memberships(household_id,user_id,role)
            VALUES (NEW.household_id,NEW.accepted_by,NEW.role);
    ELSE
        NEW.created_at:=statement_timestamp();
        IF NEW.accepted_at IS NOT NULL OR NEW.accepted_by IS NOT NULL OR NEW.revoked_at IS NOT NULL THEN
            RAISE EXCEPTION 'New invitations must be pending' USING ERRCODE='23514';
        END IF;
    END IF;
    PERFORM 1 FROM household.households h JOIN identity.accounts a ON a.id=h.owner_user_id
      WHERE h.id=NEW.household_id AND h.owner_user_id=NEW.invited_by
      AND a.disabled_at IS NULL AND a.verified_at<=statement_timestamp() FOR SHARE OF h,a;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'Invitation issuer must be current owner' USING ERRCODE='23514';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_invite BEFORE INSERT OR UPDATE ON household.invitations
    FOR EACH ROW EXECUTE FUNCTION household.guard_invitation();

CREATE FUNCTION household.update_household() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.id<>OLD.id OR NEW.created_at<>OLD.created_at THEN
        RAISE EXCEPTION 'Household identity is immutable' USING ERRCODE='23514';
    END IF;
    NEW.revision:=OLD.revision+1;
    IF NEW.owner_user_id<>OLD.owner_user_id THEN
        UPDATE household.invitations SET revoked_at=statement_timestamp()
        WHERE household_id=OLD.id AND accepted_at IS NULL AND revoked_at IS NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER household_update BEFORE UPDATE ON household.households
    FOR EACH ROW EXECUTE FUNCTION household.update_household();

-- The repository must filter by authenticated user_id AND requested household_id.
CREATE VIEW household.v_active_memberships AS
SELECT m.household_id,m.user_id,m.role,m.revision,m.joined_at
FROM household.memberships m JOIN identity.accounts a ON a.id=m.user_id
WHERE a.disabled_at IS NULL AND a.verified_at<=statement_timestamp() AND a.kind='REGISTERED';

REVOKE ALL ON TABLE household.households,household.memberships,household.invitations,
    household.v_active_memberships FROM PUBLIC;
REVOKE ALL ON FUNCTION household.guard_membership(),household.guard_invitation(),
    household.update_household() FROM PUBLIC;
