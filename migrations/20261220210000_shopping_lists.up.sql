ALTER TABLE household.accepted_alternatives ADD CONSTRAINT shopping_acceptance_scope UNIQUE(household_id,author_id,job_id);
CREATE TABLE household.shopping_lists(
 id uuid PRIMARY KEY DEFAULT uuidv7(),
 household_id uuid NOT NULL,
 author_id uuid NOT NULL,
 plan_id uuid,
 revision integer,
 job_id uuid,
 document jsonb NOT NULL,
 checked integer[] NOT NULL DEFAULT '{}',
 version bigint NOT NULL DEFAULT 1 CHECK(version>0),
 created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
 CHECK ((plan_id IS NOT NULL AND revision IS NOT NULL AND job_id IS NULL)
     OR (plan_id IS NULL AND revision IS NULL AND job_id IS NOT NULL)),
 FOREIGN KEY(household_id,author_id,plan_id,revision)
 REFERENCES household.plan_revisions(household_id,author_id,plan_id,revision),
 FOREIGN KEY(household_id,author_id,job_id)
 REFERENCES household.accepted_alternatives(household_id,author_id,job_id),
 UNIQUE NULLS NOT DISTINCT(household_id,author_id,plan_id,revision,job_id),
 CHECK ((jsonb_typeof(document->'stores')='array' AND jsonb_array_length(document->'stores')>0
 AND (document->>'item_count')::int BETWEEN 1 AND 64
 AND (document->>'total_fils')::bigint BETWEEN 0 AND (document->>'budget_fils')::bigint) IS TRUE),
 CHECK (cardinality(checked)<=64 AND array_position(checked,NULL) IS NULL
 AND 0<ALL(checked) AND (document->>'item_count')::int>=ALL(checked))
);
CREATE INDEX shopping_history ON household.shopping_lists(household_id,author_id,id DESC);
REVOKE ALL ON household.shopping_lists FROM PUBLIC;
