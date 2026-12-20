# Planning API review | 010PQR

The development routes below share the prefix /api/v1/households/{id}. Resolve the registered account and current owner or editor access. Jobs and saved plan revisions belong to the submitting author. Household defaults are shared. Route names below follow the implementation.

| Method | Relative path | Client action |
| --- | --- | --- |
| GET, PUT | planning-defaults | Read or replace planning defaults |
| GET, PUT | preferred-stores | Maintain household branch selection |
| POST | basket-quotes | Quote explicit product quantities |
| POST | meal-plan-previews | Evaluate a complete request synchronously |
| POST | planning-jobs | Submit the same request with an Idempotency-Key, expect 202 |
| GET | jobs/{job_id} | Poll state and stage, inspect terminal outcome |
| POST | jobs/{job_id}/cancel | Cancel with an Idempotency-Key |
| GET | planning-jobs/{job_id}/result | Retrieve a successful computation |
| POST | planning-jobs/{job_id}/accept-alternative | Confirm a specific unexpired disclosure |
| GET, POST | saved-plans | List private history or append a revalidated revision |
| GET | saved-plans/{plan_id}/{revision} | Read an immutable historical revision |

## Client decisions

1. Submit 1–30 days, 1–20 distinct diners, en or ar-KW, meal types, declaration, integer budget_fils and strategy. Use a start_date beyond seven days or with custom occasions. Keep quantities exact. Up to 16 extras share the same budget. Keep non-food items out of nutrient totals.
2. Use CHEAPEST_BASKET, SINGLE_STORE or SELECTED_STORES. Treat SEARCH_LIMIT as unresolved and NO_PRICED_PLAN as missing feasible pricing. Neither establishes the minimum required budget. Resolve declaration, infant and portion review states before presenting meal options.
3. Use a fresh 16–128 character key per job submission. Reuse it for identical retries. A changed payload with the same key conflicts. Allow two active jobs and three new submissions per household per rolling minute. SUCCEEDED describes execution. Read the result to determine affordability.
4. Show full coverage and total first. For a priced shortfall, disclose every omitted occasion and removed optional purchase with the revised cost. At most three dated positions may be marked reducible. Keep at least one meal. Custom changes and reducible positions are mutually exclusive. One optional product can be designated.
5. Only a job can issue the durable alternative ID. Within 15 minutes, submit alternative_id and accept_disclosed_reductions set to true with a new idempotency key. On 409 refresh and obtain new consent. On 202 read accepted_plan from the result. Preserve partial coverage and uncovered dates.
6. Save complete revisions through saved-plans with the original input and matching result. Recheck permissions, dietary eligibility, inventory and prices at shopping time. A historical receipt cannot reserve stock.

## Open work before release

The current APIs expose author-scoped snapshots. Define shopping-list source references for complete revisions and accepted partial receipts, prevent duplicate line imports, and specify sharing and concurrent edits. Preserve separate package rows for mixed offers and count delivery once per branch. Test changed prices and unavailable stock before checkout.

Track guest planning, normalized shared history, pantry deductions, promotions, live Kuwait coverage, retention and production load tests separately. Current bounded search cannot guarantee a global optimum for unsupported pack combinations. No new endpoint or migration is introduced in this review.
