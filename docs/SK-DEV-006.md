# SK-DEV-006 · Dietary preferences and restrictions

Targets 8d7a64b and migration 15. Local development only. This module
stores planning inputs and evaluates a single technical ingredient.
It cannot certify a recipe, packaged product or meal as allergy-safe.

## HTTP contract

All paths below start with /api/v1. Public GET /allergens and GET
/dietary-rules return items with id, code and name, plus next_cursor.
Use the returned UUID from the current database. Optional limit is 1–100
(default 20), cursor resumes a page, q searches both labels and codes.
Send Accept-Language ar-KW for Arabic. English is the fallback.

GET /households/{id}/restrictions returns the complete set and an ETag.
PUT to the same URL replaces both arrays atomically. Copy the ETag into
If-Match including quotes. Send both arrays even when empty. A missing
diner_id applies the entry to the household. Explicit null is invalid.
The example IDs illustrate the shape only. Use actual ingredient,
lookup and diner UUIDs in requests.

```json
{
  "preferences": [
    {"kind":"LIKE","ingredient_id":"00000000-0000-4000-8000-000000000001"}
  ],
  "restrictions": [
    {"kind":"ALLERGEN","target_id":"00000000-0000-4000-8000-000000000002",
     "diner_id":"00000000-0000-4000-8000-000000000003"},
    {"kind":"CUSTOM","custom_text":"قيد عائلي يحتاج مراجعة"}
  ]
}
```

| Kind | Required reference | Meaning |
| --- | --- | --- |
| LIKE or AVOID | ingredient_id | One preference per ingredient and scope |
| INGREDIENT | target_id | Exclude the specified active ingredient |
| ALLERGEN | target_id | Allergen lookup UUID |
| DIETARY_RULE | target_id | Rule lookup UUID |
| CUSTOM | custom_text | 1–200 characters, requires resolution |

Owners and editors can read and replace the set. Other roles get 403,
nonmembers 404. A stale ETag gives 412, missing If-Match 428, invalid
references or duplicate entries 422. Existing request size limits apply.
A diner with attached entries cannot be deleted (409 DINER_IN_USE).
Review the entries before removing or reassigning them. Never drop a
restriction automatically to resolve a conflict.

## Deterministic policy and remaining work

Call household.ingredient_policy(household_id, diner_id, ingredient_id).
A null diner evaluates the whole household. A specific diner includes
household-wide rules. Precedence is EXCLUDE, UNRESOLVED, AVOID, LIKE,
NEUTRAL. Invalid scope or inactive ingredient gives UNRESOLVED. Direct
exclusions and reviewed exclusions override likes. Unmapped rule targets
and custom text block automatic selection. AVOID is a preference.

The bilingual starter vocabulary is illustrative and incomplete.
food.ingredient_rule_reviews starts empty. Its synthetic tests run only
in the isolated database. The planner must block EXCLUDE and UNRESOLVED,
preserve mandatory restrictions under budget pressure, check all diners,
and handle product evidence, cross-contact, freshness, unknown allergy
declarations and recipe substitutions before eligibility decisions.
No budget solver, provider, AI inference or production review workflow
is connected by this patch. An empty set is not an allergy declaration.

## Validation

Run validate.sh with Docker running. Look for diet_journey ... ok in the
disposable suite. It covers Arabic lookup, role and diner isolation,
atomic rollback, stale edits, override precedence, unreviewed evidence
and deletion conflicts. Use validate.sh --resume after a local fix.
Back up development before migrating. Rollback refuses active profile
versions, reviews or changes to the lookup row count.
