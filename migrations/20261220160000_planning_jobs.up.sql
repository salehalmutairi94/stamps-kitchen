CREATE TABLE household.planning_jobs(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 household_id uuid NOT NULL REFERENCES household.households,
 author_id uuid NOT NULL REFERENCES identity.accounts,
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 request jsonb NOT NULL CHECK(jsonb_typeof(request)='object'),
 state text NOT NULL DEFAULT 'QUEUED' CHECK(state IN ('QUEUED','RUNNING','SUCCEEDED','FAILED','CANCELED')),
 stage text NOT NULL DEFAULT 'WAITING',
 attempts integer NOT NULL DEFAULT 0 CHECK(attempts BETWEEN 0 AND 3),
 available_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 lease_id uuid,
 lease_until timestamptz,
 result jsonb,
 error_code text,
 outcome text,
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 UNIQUE(household_id,author_id,key_hash),
 CHECK((state='RUNNING')=(lease_id IS NOT NULL) AND (lease_id IS NULL)=(lease_until IS NULL)),
 CHECK((state='SUCCEEDED')=(result IS NOT NULL)),
 CHECK((state='FAILED')=(error_code IS NOT NULL))
);
CREATE INDEX planning_jobs_household ON household.planning_jobs(household_id,created_at DESC);
CREATE INDEX planning_jobs_ready ON household.planning_jobs(available_at,id) WHERE state='QUEUED';
CREATE INDEX planning_jobs_expired ON household.planning_jobs(lease_until) WHERE state='RUNNING';
REVOKE ALL ON household.planning_jobs FROM PUBLIC;
