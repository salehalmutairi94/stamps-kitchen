# Scheduled provider batches · SK-DEV-013GHI

## G · Schedule approved data

Use a trusted database operator. This worker processes previously supplied payloads. No retailer credentials or network adapters are included. Each new observation needs an actual source timestamp and a distinct reference. Keep secrets and personal data out of job payloads.

    SELECT grocery.schedule_feed($1::uuid,$2::text,$3::jsonb,$4::timestamptz);

Bind provider ID, batch key, the array defined in SK-DEV-013DEF and the absolute due time with offset. Store the returned job UUID. Repeat the same four values for an idempotent retry. Changed content or time under a used key conflicts. Source permission must cover the due time. A paused provider cannot accept work. Pending work waits during a pause. A source mismatch, expiry or withdrawal observed at execution cancels that job.

After applying the migration, run a single development tick with bash scripts/feed_worker.sh --once or poll with bash scripts/feed_worker.sh --loop from the repository root. Stop with Ctrl+C. The worker uses Docker Compose and the local stamps_kitchen database. Installation starts no background service. A supervised production worker can execute SELECT grocery.tick_feed() in a separate short transaction per job. A null result means no claim. A UUID identifies the processed job, including unsuccessful attempts.

## H · Failures and recovery

Workers skip locked jobs in due-time order. Claim, import, audit and completion share one transaction. Unexpected failures and disconnects roll back the claim. Lock timeouts during ingestion and detected deadlocks retry after 30, 60, 120 and 240 seconds. Attempt five ends in FAILED. The development loop backs off on connection or command errors up to 60 seconds. Persistent unexpected errors need operator investigation.

Malformed observations go directly to the existing quarantine. Correct the data with a fresh key. Manual review of a feed run follows 013DEF and leaves its original job outcome historical. The operator should check run_id for later decisions. Do not use automatic retry for rejected data.

## I · Monitoring

    SELECT * FROM grocery.feed_monitor ORDER BY code;
    SELECT id,provider_id,state,tries,reason,run_id,due_at
    FROM grocery.feed_jobs ORDER BY updated_at DESC LIMIT 50;
    SELECT * FROM grocery.feed_job_attempts WHERE job_id=$1 ORDER BY attempt;

Job counts are per provider. Price counts span current observations for the entire permitted source, including any providers sharing it. Aging starts at 24 hours and stale at 72 hours. A partially stale source has both stale and newer prices. Missing data and expired permission have separate statuses. Stock freshness is independent of price freshness.

The disposable suite checks future work, conflicting keys, pause and resume, retry timing, exhaustion, quarantine, recovery, superseded observations, stale prices and withdrawal. A separate temporary database in the disposable container exercises simultaneous workers. The rollback migration refuses to discard job history.
