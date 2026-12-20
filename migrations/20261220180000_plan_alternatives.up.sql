ALTER TABLE household.planning_jobs ADD CONSTRAINT planning_job_scope UNIQUE(household_id,author_id,id);
CREATE TABLE household.accepted_alternatives(
 job_id uuid PRIMARY KEY,
 household_id uuid NOT NULL,
 author_id uuid NOT NULL,
 alternative_id uuid NOT NULL UNIQUE,
 key_hash bytea NOT NULL CHECK(octet_length(key_hash)=32),
 accepted_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 snapshot jsonb NOT NULL,
 UNIQUE(household_id,author_id,key_hash),
 FOREIGN KEY(household_id,author_id,job_id) REFERENCES household.planning_jobs(household_id,author_id,id),
 CHECK((snapshot->>'id'=alternative_id::text AND snapshot#>>'{basket,status}'='OK'
 AND snapshot->>'kind' IN ('PARTIAL','OPTIONAL_REDUCTIONS') AND
 (snapshot->>'covered_meal_count')::integer=jsonb_array_length(snapshot->'meals')
 AND jsonb_array_length(snapshot->'meals')>0 AND
 (snapshot->>'requested_meal_count')::integer=jsonb_array_length(snapshot->'meals')+
 jsonb_array_length(snapshot->'uncovered_meal_occasions')) IS TRUE)
);
REVOKE ALL ON household.accepted_alternatives FROM PUBLIC;
CREATE TRIGGER immutable_acceptance BEFORE UPDATE OR DELETE ON household.accepted_alternatives
 FOR EACH ROW EXECUTE FUNCTION household.reject_plan_mutation();

-- Only durable job results receive an acceptance identifier.
CREATE FUNCTION household.stamp_alternative() RETURNS trigger LANGUAGE plpgsql SET search_path=pg_catalog AS $$
BEGIN
 IF OLD.state='RUNNING' AND NEW.state='SUCCEEDED' AND jsonb_typeof(NEW.result->'alternative')='object' THEN
 NEW.result:=jsonb_set(NEW.result,'{alternative}',(NEW.result->'alternative')||
 jsonb_build_object('id',uuidv7(),'expires_at',clock_timestamp()+interval '15 minutes'));
 END IF;
 RETURN NEW;
END $$;
CREATE TRIGGER stamp_alternative BEFORE UPDATE OF result ON household.planning_jobs
 FOR EACH ROW EXECUTE FUNCTION household.stamp_alternative();
REVOKE ALL ON FUNCTION household.stamp_alternative() FROM PUBLIC;
