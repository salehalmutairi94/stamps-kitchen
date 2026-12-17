# SK-DEV-005 · Household diners

Baseline f7b497f. Migration 20261217103000 adds household.diners and
household.diner_keys. A diner is a person included in a plan, with no
credentials, account link or permissions. A household member is an account
with a role. Creating a diner never changes login membership.

## Local API

Use the existing development bearer guard and /api/v1/households/{id}/diners.
The implementation interprets the v1.1 household planner policy as OWNER
and EDITOR. VIEWER, COOK and SHOPPER get 403. Nonmembers get 404.
Both list and writes recheck the session and membership after acquiring locks.

| Method | Input | Success |
| --- | --- | --- |
| GET | limit 1–100, default 20, and optional cursor | 200 with items and next_cursor |
| POST | DinerInput and Idempotency-Key of 16–128 characters | 201 with Location and ETag |
| PUT /{diner_id} | Complete DinerInput and current If-Match | 200 with a fresh ETag |
| DELETE /{diner_id} | Current If-Match | 204 |

Example request body

```json
{"age_group":"CHILD","nickname":"نورة"}
```

age_group is ADULT, CHILD, INFANT or UNSPECIFIED. The optional nickname
is trimmed and limited to 80 characters. Arabic and English use the same
Unicode field. A nickname need not be unique. Do not send dates of birth.
portion_factor is an optional positive decimal string with at most six
fractional digits and a value below 1000000. This technical limit is not
a dietary recommendation. Leave it absent when unknown. No age group
implies a serving size. Missing fields are omitted in responses. Explicit
null, JSON numbers for portion_factor and unknown fields are rejected.
PUT clears optional fields that are omitted. This release does not plan
meals, infer nutritional needs, or enforce allergies or restrictions.

Use the literal etag value from the item including its quotes in If-Match.
Missing validators return 428 and stale validators return 412. Cursors
are bound to the household and actor. They are pagination hints only.
A 24-hour retry key is scoped to the actor and household. Matching retries
return the original diner while unchanged. Different input, a later edit
or deletion returns 409 within the window. Expired fingerprints are pruned
on the next successful create in the same household. Delete removes the
profile. Request hashes and IDs remain until pruning. Before launch, add
periodic cleanup for idle households and review retention policy.

## Validation and rollout

Run validate.sh outside the repository with Docker running. It validates
the checkout, formats sk-api and checks the workspace. CI uses a disposable
database for diner_journey. Check that the named test ran once. Scenarios
include duplicate concurrent creates, Unicode, exact factors, pagination,
role restrictions, cross-household writes, stale updates and deletion replay.
The down migration refuses to discard profiles or retry records. Test and
back up development before applying migration 14. No local database changes
are made by the installer itself. Use validate.sh --resume after code fixes.
