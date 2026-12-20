# Shopping trips | SK-DEV-011DEF

Run validate.sh after merging 011ABC. The installer checks the previous migration and shopping module before applying the patch. Use --resume after local corrections. Development requires a separate backup and migration. The down migration removes the purchase ledger and sharing flags. It preserves the latest shopping documents, including confirmed substitutions. Export and reconcile purchases before any rollback.

The routes below extend /api/v1/households/{id}/shopping-lists/{list_id}. All successful calls return HTTP 200. The original checklist API continues to work.

## D • Household collaboration

Existing and newly imported lists start private. Only the author can PUT /sharing with the latest If-Match ETag and the following body.

    {"shared":true}

Set shared to false to revoke access. Current household owners and editors can discover shared lists, read them, update checkmarks and record purchases. Other roles have no access. Review the household membership before sharing. Shared details include items, needs, coverage type, optional reductions, estimates, budget and aggregate spending. Other members receive no source identifiers or omitted diner attendance. Sharing does not grant access to the planning APIs for the author's private records. Previously read copies cannot be recalled.

Refresh on 412 before reconciling checklist or sharing changes. The integer version and ETag advance together when sharing, purchases, substitutions or checked positions change.

## E • Author-reviewed substitutions

POST /substitutions to preview an alternative offer for a recipe position. Use the current version and a catalogue offer UUID.

    {"version":3,"position":1,"offer_id":"<offer UUID>"}

The server reruns the original saved plan, verifies that its original result still matches, and checks the chosen mapping against the same ingredient and quantity. Every other offer is pinned. It recalculates package counts, available prices, selected-store constraints, minimums and delivery waivers. Review the complete proposed stores and total. For confirmation send the same fields plus expected containing the entire unmodified preview and label_reviewed set to true. A fresh calculation must agree. A changed quote or an infeasible basket returns 409. Refresh or regenerate. A successful change preserves original_fils, clears that position's checkmark and leaves the saved recipe and revision untouched.

Support covers full saved revisions, one offer per demand line, NONE_DECLARED and no purchases yet. Replan for declared allergies, accepted alternatives, mixed lines or a different ingredient. Extras cannot be swapped here. Ingredient mapping does not certify packaged food contents or cross-contact. Require the shopper to review the actual product label. No stock reservation is made.

## F • Actual spending

POST /purchases with a unique Idempotency-Key of 16–128 characters for each purchase event. Retry with the identical key and body. A replay returns current list state without duplicating the event. Use a new key for a new event.

    {"version":4,"position":1,"packages":1,"paid_fils":450,"delivery_fils":100}

paid_fils is the total paid for the packages in this event, excluding delivery. Omit delivery_fils or send null unless recording the branch's one delivery charge. Explicit zero records free delivery. Partial quantities are whole retail packages. An outdated version, conflicting key, repeated delivery charge or quantity beyond the planned count returns 409. Checkmarks never record a purchase. Recording actual overspend is allowed. This is a manual record of an already completed purchase. It performs no payment or inventory adjustment.

The spending object includes purchased quantities per position, actual_fils including recorded delivery, balance_fils equal to budget minus actual, and variance_fils equal to actual minus the current full estimate. A negative variance during a partial trip is not final savings. The historical remaining_fils field remains the estimated balance. There is no correction or refund operation in this release.

## Regression fixture

One 750 g requirement initially costs 880 fils at branch B. Two 500 g packs at A cost 850 plus 100 delivery. Two recorded purchases at 450 and 600 plus a single 100 fee total 1150. With a budget of 1100 the balance is -50 and the variance against the revised 950 estimate is +200. The isolated test also covers sharing, revocation, stale versions, edited previews, changed restrictions, duplicate charges, partial quantities and replay.
