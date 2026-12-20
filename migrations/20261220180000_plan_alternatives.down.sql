DROP TRIGGER stamp_alternative ON household.planning_jobs;
DROP FUNCTION household.stamp_alternative();
DROP TABLE household.accepted_alternatives;
ALTER TABLE household.planning_jobs DROP CONSTRAINT planning_job_scope;
