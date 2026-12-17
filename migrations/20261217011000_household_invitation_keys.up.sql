-- Separate successful issuance and acceptance retries for each registered caller.
CREATE TABLE household.invitation_keys (
    account_id uuid NOT NULL REFERENCES identity.accounts(id),
    operation text NOT NULL CHECK (operation IN ('ISSUE','ACCEPT')),
    key_hash bytea NOT NULL CHECK (octet_length(key_hash)=32),
    invitation_id uuid NOT NULL REFERENCES household.invitations(id),
    member_since timestamptz,
    created_at timestamptz NOT NULL DEFAULT statement_timestamp(),
    PRIMARY KEY (account_id,operation,key_hash),
    UNIQUE (invitation_id,operation),
    CHECK ((operation='ACCEPT')=(member_since IS NOT NULL))
);
CREATE INDEX invitation_keys_age ON household.invitation_keys(account_id,created_at);
REVOKE ALL ON household.invitation_keys FROM PUBLIC;
