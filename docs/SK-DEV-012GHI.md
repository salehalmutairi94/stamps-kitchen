# Inventory movements | SK-DEV-012GHI

Use validate.sh after merging 012DEF. Run with --resume following any local fix. The disposable market clone exercises the API. Back up development before separately applying 20261221020000. This migration locks the stock table during baseline capture. The down migration refuses to discard events beyond the initial baseline.

## Apply one movement

Current household owners and editors use POST on either path under /api/v1/households/{id}.

- /pantry/{entry_id}/movements for a food lot
- /pantry-supplies/{entry_id}/movements for household supplies

Send a unique 16–128 character Idempotency-Key. Use the same key, JSON, endpoint and If-Match value to retry the same action. A replay returns the original 200 receipt and ETag. Read the lot again for its latest balance. Reusing a key for a different action returns 409.

    {"kind":"CONSUME","quantity":"0.125001","unit_id":"<kg UUID>"}

| Kind | Meaning of quantity |
| --- | --- |
| ADD | Increase this lot by a positive amount. Use a separate opening entry for goods with another expiry or purchase source. |
| CONSUME | Deduct the amount used. |
| WASTE | Deduct discarded stock. |
| SPOILAGE | Deduct stock discarded due to spoilage. |
| CORRECT | Replace the physical balance with a verified count, including zero. Supply the current ETag. |

Use a decimal string with up to six fractional places. Quantities are normalized to the lot base unit with PostgreSQL numeric arithmetic. Conversions must preserve the dimension and fit exactly. Whole-piece counts cannot be fractional. Negative values, overdrafts, incompatible units and no-op corrections return 422. Expired lots reject ADD and CONSUME using the Kuwait date. Undated stock has unknown freshness.

For CORRECT send If-Match, or the equivalent expected_etag field. If both are present both must match. Missing preconditions return 428. A stale precondition returns 412. Reload and review the physical count before submitting a new correction. Relative movements also accept these preconditions.

## Audit a lot

GET the same route with limit from 1 to 100 and cursor from next_cursor. History is newest first by stock revision. Metadata changes may create revision gaps. Each page includes current stock and cumulative audit totals, with exact decimal strings in the base unit. by_me identifies the caller’s own entries without exposing other account IDs.

BASELINE captures stock already present at deployment. OPENING records a new manual or imported lot. The quantity history starts at deployment and excludes older activity already reflected in the baseline. RETURN records the physical deduction triggered by a shopping refund. Its unmatched amount is the portion exceeding stock still available. Price-only refunds do not move inventory. Corrections never erase earlier history or resolve earlier unmatched amounts automatically.

The audit view compares summed deltas with physical quantity. A deferred constraint verifies quantity changes at commit. Direct updates and deletes of movement records are rejected. For operational checks use the following query.

    SELECT household_id, stock_id, quantity, ledger_quantity
    FROM household.pantry_audit WHERE NOT balanced;

## Regression cases

The isolated suite checks simultaneous retries, role isolation, exact conversions, overdraw, waste, stale corrections, expiry, whole-piece supplies, history pagination and database mutation guards. The refund regression imports 2000 g, returns 1000 g, consumes 750 g and returns the remaining package. It expects 250 g deducted on the second return, 750 g unmatched and zero physical balance. Retrying that refund must leave the ledger unchanged.

Meal planning and shopping do not consume stock automatically in this package.
