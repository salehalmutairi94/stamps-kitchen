# Shopping lists from meal plans

Run validate.sh on clean main after 010PQR. Use --resume after a local correction. The installer applies nine files and the validator uses the existing disposable suite. Back up the development database before applying migration 20261220210000 separately. The down migration deletes lists and progress but leaves planning records intact.

## A • Import

Use /api/v1/households/{id}/shopping-lists with the registered author’s owner or editor session. Lists inherit private planning scope. Household-wide collaboration requires a separate sharing decision.

POST one of these bodies and expect 200 with an ETag.

    {"plan_id":"<saved plan UUID>","revision":1}
    {"job_id":"<accepted job UUID>"}

The server loads a complete saved revision or an accepted alternative. A preview or unaccepted job cannot create a list. First import reruns planning in a serializable transaction. A changed result returns 409 REFRESH_PLAN. Review the new proposal and save a fresh revision or accept a new alternative. A concurrent creation conflict can be retried with the same source. The database enforces one list per author, household and source. A repeat POST retrieves the historical checklist and preserves progress. It does not refresh prices.

## B • Read the estimate

GET the collection for up to 50 summaries in descending UUID order. When has_more is true, pass the last id as ?before=<uuid>. GET /{list_id} for the full list and ETag.

Use the requirements array for consolidated recipe demand and extras. Each receipt item refers to its one-based requirement line. A mixed-size purchase can have two positions for the same line. Use position for check-off and packages for the retail quantity. package_count is the number of units inside one package. package_quantity is a decimal string. Never multiply the quoted cost_fils again.

Render stores, then categories, then items. Arabic and English names are available at each level. RECIPE rows are essential. EXTRA rows are essential unless explicitly designated optional. Department HOUSEHOLD identifies supplies. Display coverage, uncovered_meal_occasions and optional_reductions for accepted alternatives. Show each store's delivery_fils once. total_fils includes delivery. remaining_fils is the original budget less the estimate. Format 2360 fils as KWD 2.360.

## C • Check off items

PUT /{list_id} with the last ETag in If-Match and the full desired set of checked positions.

    {"checked":[1,3]}

An empty array clears progress. Missing preconditions return 428, stale versions return 412 and repeated or invalid positions return 422. On 412 reload the list and reconcile edits. Position order is canonical. Unchanged progress preserves the version.

Check-off records preparation for shopping. It never charges the household, adjusts inventory or certifies current eligibility. Historical lists can become stale. Recheck restrictions, stock and pricing before purchases. Shared editing, substitutions, live repricing, partial purchases and actual spending remain separate work.

## Disposable regression

The two-dinner fixture combines 1500 g of lentils into two 1 kg packages and one four-pack of tissues. The expected total is 2360 fils including a delivery waiver, leaving 640 fils. The partial fixture covers one dinner at 880 fils including delivery and preserves the omitted date. Tests cover foreign access, injected client totals, duplicate imports, progress conflicts, pending consent and a changed ingredient restriction.
