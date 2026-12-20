-- Private to the author within the household. Readers must also hold a current planner role.
CREATE TABLE household.plan_revisions(
 household_id uuid NOT NULL REFERENCES household.households(id),
 author_id uuid NOT NULL REFERENCES identity.accounts(id),
 plan_id uuid NOT NULL,
 revision integer NOT NULL CHECK(revision BETWEEN 1 AND 1000000),
 previous_revision integer GENERATED ALWAYS AS (nullif(revision-1,0)) STORED,
 request jsonb NOT NULL CHECK(jsonb_typeof(request)='object'),
 snapshot jsonb NOT NULL CHECK(jsonb_typeof(snapshot)='object' AND
    (snapshot->>'status'='WITHIN_BUDGET' AND snapshot#>>'{basket,status}'='OK'
     AND jsonb_typeof(snapshot->'meals')='array' AND jsonb_array_length(snapshot->'meals')>0) IS TRUE),
 saved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 PRIMARY KEY(household_id,author_id,plan_id,revision),
 FOREIGN KEY(household_id,author_id,plan_id,previous_revision)
 REFERENCES household.plan_revisions(household_id,author_id,plan_id,revision)
);
CREATE FUNCTION household.reject_plan_mutation() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 RAISE EXCEPTION 'Append a new meal plan revision' USING ERRCODE='23514';
END $$;
CREATE TRIGGER plan_history BEFORE UPDATE OR DELETE ON household.plan_revisions
 FOR EACH ROW EXECUTE FUNCTION household.reject_plan_mutation();
REVOKE ALL ON household.plan_revisions FROM PUBLIC;
REVOKE ALL ON FUNCTION household.reject_plan_mutation() FROM PUBLIC;
