# SK-DEV-008I · Recipe visibility and review

Base 074420d. Run bash ~/Downloads/SK-DEV-008I/validate.sh from a clean
checkout. It installs on feat/recipe-lifecycle and runs the new migration
and API journey on disposable PostgreSQL. Use --resume after a local fix.
No new crate or seed import is required. Back up development separately
before applying migration 20261219193000. Its rollback refuses to discard
review events, visibility history or private community content.

## Access

The development API still requires a registered session. Use the existing
POST /api/v1/recipes body with household_id and visibility PRIVATE or FAMILY.
Private cards belong to the creator in that household. The creator needs
a current owner or editor membership. Leaving the household loses access.
The OWN catalogue filter includes visible cards by the caller.
The default PUBLIC catalogue contains editorial cards and approved submissions.
A public community card exposes only the approved sealed version, including
method reads, history, and household evaluation. Public access here means
other registered users. Anonymous discovery is deferred.

## Changing access

Fetch GET /api/v1/recipes/{recipe_id} and retain its quoted ETag. Access
and review transitions rotate the tag even if the version ID stays the same.
Use the current card tag on new writes. Stale writes return 412.

PATCH /api/v1/recipes/{recipe_id}/visibility accepts If-Match and a JSON object
with visibility PRIVATE or FAMILY. Only the creator may change it. Taking
a family card out of shared use requires that creator to be household owner.
When sharing a private recipe, older revisions stay hidden from other members.
Setting visibility cancels an active review or withdraws an approved card.
To cancel a pending submission without sharing it, set visibility PRIVATE.
Direct requests for PUBLIC are rejected. A pending or published card cannot
receive new versions. Withdraw the card before editing.

## Publication

POST /api/v1/recipes/{recipe_id}/publish takes If-Match, a new Idempotency-Key
of 16–128 bytes and a JSON object with version_id. The creator must be the
current household owner and the author of the latest sealed version. The
response is a Recipe with lifecycle_status PENDING_REVIEW. The existing
visibility remains in force. An identical retry while pending returns the
current pending result. After a decision or withdrawal, reuse returns 409.
Fetch a fresh ETag and use a fresh key for resubmission.

## Development review

There is no HTTP moderation endpoint. The admin API contract requires MFA,
scoped permissions and auditing. Normal registered sessions cannot take
moderation actions via the app. In the development database the owner can
inspect the exact version using this query.

    SELECT r.id, r.recipe_id, r.version_id, r.submitted_at,
           food.recipe_document(r.version_id)
    FROM food.recipe_reviews r
    WHERE r.state='PENDING'
    ORDER BY r.submitted_at;

After manual review, the database owner can use the parameterized SQL
function food.review_recipe(ticket_uuid, action_text, reason_text).
Actions are APPROVE, REJECT and REVOKE. A reason is required. Decisions
record the database identity and time. Revocation retains the original
approval and returns the card to private access. The development account
may also own the database, so this is not a production separation of duties.
Before production, isolate the runtime role and implement the scoped admin
workflow. Structural checks do not establish nutritional or medical safety.

## Tests

The additional HTTP journey runs after the 008GH journey in the isolated
stamps_kitchen_008gh clone. It checks editor isolation, version sharing,
stale conditions, direct public bypass attempts, pending replay, rejection,
approval, history filtering, revocation and withdrawal. The migration
rollback check runs before any sample reviews are created.
