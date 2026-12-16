-- The foundation owns the identity schema. Only change the new objects.
-- GUEST is a temporary principal. Household membership comes in a later migration.
CREATE TABLE identity.accounts (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    kind text NOT NULL CHECK (kind IN ('GUEST','REGISTERED')),
    locale text NOT NULL CHECK (locale IN ('ar-KW','en')),
    email text,
    email_key text GENERATED ALWAYS AS (lower(btrim(email))) STORED UNIQUE,
    display_name text,
    terms_version text,
    accepted_at timestamptz,
    verified_at timestamptz,
    disabled_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (verified_at IS NULL OR verified_at >= created_at),
    CHECK (disabled_at IS NULL OR disabled_at >= created_at),
    CHECK (
        (kind = 'GUEST' AND email IS NULL AND verified_at IS NULL AND
         display_name IS NULL AND terms_version IS NULL AND accepted_at IS NULL)
        OR
        (kind = 'REGISTERED' AND email IS NOT NULL AND email = btrim(email)
         AND email ~ '^[^[:space:]@]+@[^[:space:]@]+$'
         AND display_name IS NOT NULL AND display_name ~ '[^[:space:]]'
         AND terms_version IS NOT NULL AND terms_version ~ '[^[:space:]]'
         AND accepted_at IS NOT NULL AND accepted_at >= created_at)
    ),
    UNIQUE (id,kind)
);

-- Only the future password verifier should read this table.
CREATE TABLE identity.passwords (
    account_id uuid PRIMARY KEY,
    kind text GENERATED ALWAYS AS ('REGISTERED'::text) STORED,
    password_phc text NOT NULL CHECK (password_phc LIKE '$argon2id$v=19$%'),
    changed_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (account_id,kind) REFERENCES identity.accounts(id,kind)
);

-- One session family per login. Changing principal type cannot silently upgrade a session.
CREATE TABLE identity.sessions (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    account_id uuid NOT NULL,
    kind text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    last_used_at timestamptz,
    revoked_at timestamptz,
    FOREIGN KEY (account_id,kind) REFERENCES identity.accounts(id,kind),
    UNIQUE (id,kind),
    CHECK (isfinite(expires_at) AND expires_at > created_at),
    CHECK (last_used_at IS NULL OR last_used_at BETWEEN created_at AND expires_at),
    CHECK (revoked_at IS NULL OR revoked_at >= created_at)
);
CREATE INDEX account_sessions ON identity.sessions(account_id,created_at DESC);
CREATE INDEX session_expiry ON identity.sessions(expires_at);

-- Store 32-byte digests only. Retain consumed refresh rows for replay detection.
CREATE TABLE identity.tokens (
    digest bytea PRIMARY KEY CHECK (octet_length(digest) = 32),
    session_id uuid NOT NULL,
    kind text NOT NULL,
    purpose text NOT NULL CHECK (purpose IN ('ACCESS','REFRESH')),
    issued_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    FOREIGN KEY (session_id,kind) REFERENCES identity.sessions(id,kind),
    CHECK (kind = 'REGISTERED' OR purpose = 'ACCESS'),
    CHECK (isfinite(expires_at) AND expires_at > issued_at),
    CHECK (consumed_at IS NULL OR
           (purpose = 'REFRESH' AND consumed_at >= issued_at AND consumed_at < expires_at))
);
CREATE INDEX session_tokens ON identity.tokens(session_id);
CREATE UNIQUE INDEX one_current_refresh ON identity.tokens(session_id)
    WHERE purpose = 'REFRESH' AND consumed_at IS NULL;

-- Internal access-token lookup only. Never expose digest or treat it as a client credential.
CREATE VIEW identity.v_valid_access AS
SELECT t.digest, s.id AS session_id, a.id AS account_id, a.kind, a.locale,
       a.verified_at, least(s.expires_at,t.expires_at) AS expires_at
FROM identity.tokens t
JOIN identity.sessions s ON s.id=t.session_id
JOIN identity.accounts a ON a.id=s.account_id
WHERE t.purpose='ACCESS' AND s.revoked_at IS NULL AND a.disabled_at IS NULL
  AND s.created_at <= statement_timestamp() AND t.issued_at <= statement_timestamp()
  AND s.expires_at > statement_timestamp() AND t.expires_at > statement_timestamp()
  AND (a.kind='GUEST' OR a.verified_at <= statement_timestamp());
REVOKE ALL ON TABLE identity.accounts, identity.passwords, identity.sessions,
    identity.tokens, identity.v_valid_access FROM PUBLIC;
