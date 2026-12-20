# SK-DEV-010JKL | Background meal planning and regeneration

Run validate.sh on clean main. It verifies the calendar migration and planner baseline, creates feat/planning-jobs, applies the patch and runs isolated checks. Use --resume after a local fix. Back up and migrate development separately before starting the new API. The down migration discards all jobs and results and leaves saved revisions intact.

## Development API

All routes are under /api/v1/households/{id} for a registered owner or editor. Jobs are private to the submitting account within the household.

1. POST planning-jobs with the current meal-plan-previews JSON and an Idempotency-Key of 16 to 128 characters. Expect HTTP 202. Reusing a key with equivalent JSONB returns the existing job. A conflicting request returns 409. The household limits are two active jobs and three new submissions per rolling minute. A replay consumes no new slot.
2. GET jobs/{job_id} returns state, stage, timestamps and any terminal outcome, error or result URL. Progress describes stages, without an estimated percentage. Poll every few seconds. SUCCEEDED indicates that computation finished. Check the result status to determine affordability. SEARCH_LIMIT is inconclusive.
3. GET planning-jobs/{job_id}/result retrieves a completed preview. A non-successful job has no retrievable result and returns 409. Always inspect the preview before saving. The receipt is historical and does not reserve stock.
4. POST jobs/{job_id}/cancel with an Idempotency-Key. Repeating the operation on that job is safe. The database invalidates a live worker's lease immediately. A calculation already executing may continue to its deadline, but its result cannot replace the canceled state. Completed jobs keep their results.
5. Submit the original request and matching result to saved-plans with a new ID and revision 1, or append the next revision to an existing plan. The existing save path re-evaluates the request. Background work never appends a revision automatically.

## Regenerate from a private saved plan

Add this optional property to a complete preview or planning job request. Use the same dates and meal slots as the referenced saved revision.

    "changes": {
      "plan_id": "<saved plan UUID>",
      "revision": 1,
      "lock": [1],
      "replace": [2]
    }

Positions start at one in the saved meals array. The example preserves the exact recipe version and method for the first meal and excludes the previous recipe for the second. Other positions may change. To change just one meal, lock all the others. To regenerate everything, submit a fresh request without changes. Locked methods still require current visibility, equipment and dietary eligibility. Quantities are recalculated for current attendees. Explicit repeating cycles link matching slots. Conflicting constraints on linked slots return CHANGE_UNAVAILABLE. The same search limits, complete-coverage rules and optional purchase disclosures apply.

## Worker and limits

Each API process starts one polling worker. PostgreSQL claims one ready row at a time using SKIP LOCKED and a new lease UUID. The worker rechecks account activity and household role in a repeatable-read snapshot. It stores no bearer credential. A 60-second evaluation deadline sits inside a 90-second lease. Transient failures retry after 5 and 10 seconds. Abandoned claims can be reclaimed after lease expiry, up to three attempts total. Invalid inputs and revoked access fail without retries. Database writes require the current unexpired lease.

This development slice uses the current preview payload. The complete planning-job contract, separate revision-job endpoint, retention and deletion policy, operational alerts, guest jobs, partial coverage acceptance and wider solver work remain open. The queue stores household inputs and results until a retention policy is implemented. Do not use production personal data for the disposable suite.
