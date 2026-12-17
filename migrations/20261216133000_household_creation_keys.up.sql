-- Durable, caller-scoped replay records for POST /households only.
CREATE TABLE household.creation_keys (
    account_id uuid NOT NULL REFERENCES identity.accounts(id),
    key_hash bytea NOT NULL CHECK (octet_length(key_hash)=32),
    household_id uuid NOT NULL UNIQUE REFERENCES household.households(id),
    original_name text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT statement_timestamp(),
    PRIMARY KEY (account_id,key_hash)
);
CREATE INDEX creation_keys_age ON household.creation_keys(account_id,created_at);
REVOKE ALL ON household.creation_keys FROM PUBLIC;
