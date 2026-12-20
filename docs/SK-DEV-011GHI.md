# Shopping API review and settlement | 011GHI

Run validate.sh after merging 011DEF. Use --resume after a local fix. Back up the development database before migrating separately. The down migration refuses to discard recorded trip events. Reconcile and preserve those records before planning a rollback.

## Permissions and state

The base path is /api/v1/households/{id}/shopping-lists/{list_id}. Lists start private. Current owners and editors may work on explicitly shared lists. Only the list author with a current planner role may change sharing, substitute an offer, adjust a receipt or complete a trip. Sharing may be revoked after completion.

| Route relative to a list | Open | Completed |
| --- | --- | --- |
| GET list detail | Current estimate and spending | Current net spending and frozen closing_summary |
| PUT list detail | Checkmarks with If-Match | Blocked |
| PUT /sharing | Author only | Author only |
| POST /substitutions | Author before first purchase, subject to 011DEF checks | Blocked |
| POST /purchases | Whole retail packages and actual amounts | Exact retries only |
| GET /purchase-history | Original and effective purchase amounts | Same |
| GET /trip-events | Adjustment and closure audit | Includes later refunds |
| POST /trip-events | CORRECTION, REFUND or COMPLETE | REFUND and exact retries |

History endpoints return items and has_more. Use ?before=<last UUID> for the next 50 rows in descending UUID order. Use list_version for event chronology. Actor identifiers and key hashes are omitted. Get the purchase UUID from purchase-history. Existing purchases start with their original values and all existing lists start OPEN.

## Request examples

POST /trip-events with the current list version and a fresh Idempotency-Key of 16–128 characters. Retry the same action with its original key and unchanged request. Successful retries return the latest authorized list detail. Keys are scoped to actor, list and endpoint. A conflicting replay, stale version, disallowed transition or invalid balance returns 409. Reload before deciding whether to resubmit. Negative amounts are invalid.

    {"kind":"CORRECTION","version":3,"purchase_id":"<uuid>","packages":1,"paid_fils":425,"delivery_fils":100}

A correction replaces the effective amounts for one receipt entry. Use zeroes to void a mistaken entry before closure. Other entries retain their amounts. The total quantity at a position cannot exceed planned packages. Only the original delivery entry can carry a nonzero delivery fee. Zeroing a fee leaves its original entry responsible for future fee corrections.

    {"kind":"REFUND","version":4,"purchase_id":"<uuid>","packages":0,"paid_fils":50,"delivery_fils":0}

Refund inputs are amounts to subtract from the current balance. Use zero packages for a price-only refund. A returned package and its monetary refund can be recorded separately. No component can fall below zero. A refund cannot reopen a trip. The ledger records reported transactions and never contacts a payment provider or changes inventory.

    {"kind":"COMPLETE","version":5,"accept_outstanding":false}

At least one purchase record is required. Show spending.outstanding with positions, essential flags and missing packages. Obtain explicit acknowledgment before sending true when purchases are incomplete. Checkmarks alone do not establish quantities. Completion stores the then-current spending summary and prevents additional purchases, corrections and checkmarks.

## Reading results

All amounts are integer fils. actual_fils sums net item and delivery amounts. balance_fils equals budget minus actual. variance_fils equals actual minus the current full estimate. A lower cost on an incomplete trip does not imply savings. closing_summary records the balances at completion. spending always reflects subsequent refunds. The private saved plan and original purchase rows remain unchanged.

The disposable regression starts with three packages and a 1375 fils estimate. A correction leaves one package costing 425 plus 100 delivery. Buying two more for 850 fills the list. Refunding the first package and delivery after closing leaves 850 actual, 650 remaining and a variance of -525. Tests also check shared access, cross-list isolation, excessive amounts, key conflicts, replay, stale closure and partial completion.

## Handoff to pantry

Use the effective package balance and stable purchase ID. Reconcile adjustments by event version. Avoid treating checkmarks or repeated API responses as new stock. No automatic stock credit, cost allocation, refund reversal, or reopening is included here. Review those policies before inventory integration.
