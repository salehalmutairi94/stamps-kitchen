-- Diners have no login credentials or permissions.
CREATE TABLE household.diners (
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 household_id uuid NOT NULL REFERENCES household.households(id),
 nickname text CHECK (char_length(nickname) BETWEEN 1 AND 80 AND nickname=btrim(nickname)
 AND nickname ~ '[^[:space:]]' AND nickname !~ '[[:cntrl:]]'),
 age_group text NOT NULL CHECK(age_group IN ('ADULT','CHILD','INFANT','UNSPECIFIED')),
 portion_factor numeric CHECK(portion_factor>0 AND portion_factor<1000000 AND scale(portion_factor)<=6),
 revision bigint NOT NULL DEFAULT 1 CHECK(revision>0),
 UNIQUE(household_id,id)
);
-- Keep request fingerprints separate so deletion cannot resurrect a diner on retry.
CREATE TABLE household.diner_keys (
 household_id uuid NOT NULL REFERENCES household.households(id),
 actor_id uuid NOT NULL REFERENCES identity.accounts(id),
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 input_hash bytea NOT NULL CHECK(octet_length(input_hash)=32),
 diner_id uuid NOT NULL,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(household_id,actor_id,key_hash)
);
CREATE INDEX diner_key_expiry ON household.diner_keys(created_at);
REVOKE ALL ON household.diners,household.diner_keys FROM PUBLIC;
