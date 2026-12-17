-- Keep successful requests independent of subsequent role changes or removal.
CREATE TABLE household.transfer_keys (
    account_id uuid NOT NULL REFERENCES identity.accounts(id),
    key_hash bytea NOT NULL CHECK (octet_length(key_hash)=32),
    household_id uuid NOT NULL REFERENCES household.households(id),
    new_owner_user_id uuid NOT NULL REFERENCES identity.accounts(id),
    member_since timestamptz NOT NULL,
    owner_revision bigint NOT NULL CHECK (owner_revision>0),
    created_at timestamptz NOT NULL DEFAULT statement_timestamp(),
    PRIMARY KEY (account_id,key_hash),
    CHECK (account_id<>new_owner_user_id)
);
CREATE INDEX transfer_keys_age ON household.transfer_keys(account_id,created_at);
REVOKE ALL ON household.transfer_keys FROM PUBLIC;
