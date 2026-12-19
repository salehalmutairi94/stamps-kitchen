# SK-DEV-008GH · Recipe API and bilingual starter catalogue

Base fa6c14e. Run bash ~/Downloads/SK-DEV-008GH/validate.sh from a clean checkout.
The installer adds a path dependency on sk-nutrition-service. The first offline
Cargo check refreshes Cargo.lock. Subsequent checks are locked. Validation runs
migration 18 and the starter import only in disposable PostgreSQL. After a local
fix, rerun the same script with --resume. Inspect git status including Cargo.lock.

## Development scope

All routes here require the existing registered session on the loopback API.
Public scope means editorial cards visible to registered readers. Anonymous
browsing, private cards, publication, moderation, deletion, draft editing and
sharing are deferred. This is a subset of the API specification. Recipe writes
support FAMILY only and require household_id and an owner or editor role.
Other households cannot read the family recipe. The same role controls
evaluation. Steps, ingredients and equipment are specific to each method.
The database enforces structural checks when the request seals a new version.
A seal records structure only. It does not certify suitability or allergen safety.

## Requests

Use the /api/v1 prefix and an Authorization bearer token.

| Method and path | Behavior |
| --- | --- |
| GET /recipes | Defaults to PUBLIC. Supports scope FAMILY or OWN, q, equipment_id, meal_type_id, limit 1–100 and cursor |
| POST /recipes | Create a family card and first sealed version. Returns 201 and ETag |
| GET /recipes/{r} | Current sealed summary and ETag |
| GET /recipes/{r}/versions | Immutable snapshots in UUID order, paginated by limit and cursor |
| POST /recipes/{r}/versions | Supply the full updated body and If-Match from the latest card |
| GET /recipes/{r}/versions/{v} | Sealed content with ordered ingredients and steps |
| GET /recipes/{r}/versions/{v}/methods/{m} | One method under the specified card and version |
| POST /households/{h}/recipe-evaluations | Household-specific portions, equipment, dietary checks and nutrition |

Use RecipeInput from the v1.1 contract for both writes. The existing auth body
limit still applies. Supply 1–8 methods, each with 1–256 positive quantities,
1–200 sequential steps, and explicit equipment lists. Decimal quantities and
base servings are strings with up to six fractional places. Use IDs from
meal-types, cuisines, ingredients, units and equipment. The integration test
contains a complete request. The compact read projections follow Recipe,
RecipeVersion and Method. Keep the original input for edits including category
IDs and description. A new version always requires a full write.

Supply Idempotency-Key of 16–128 bytes for both writes. Keys are actor-wide
and retained until a future retention policy is implemented. Replay uses the
original request including If-Match. A changed request with the same key
returns 409. Missing or stale preconditions on new appends return 428 or 412.
Fetch the current card before starting the next edit.

Evaluation is a development extension. Send recipe_id, version_id, method_id,
diner_ids, allergy_declaration and nutrient_codes. Use the current declaration
for all selected diners. Only EVALUATED includes quantities and nutrients.
All other statuses stop automatic selection. AVOID remains a soft signal.
Inspect coverage per nutrient and preserve nulls. The engine uses a repeatable
read snapshot, standard serving equivalents, and current eligible profiles.
Never infer complete nutrition or clinical safety from a successful evaluation.

## Starter data

data/recipes/starter.sql is a separate transactional development import.
It creates six stable editorial cards for three dishes, each in English and
Kuwaiti Arabic. Portions use edible weights for two standard servings.
The apple and banana bowl exercises missing profile coverage. Grated carrot
with cumin and blended banana with carrot exercise manual and powered tools.
These are development examples awaiting editorial review. Keep them out of
production. The script checks existing fixed IDs on repeat and never overwrites.
CI imports twice in stamps_kitchen_008gh and tests the real registered router.
The normal development database remains unchanged during validation.

After validation and a development backup, apply migration 20261219180000
before importing any starters. The down migration refuses to discard replay
history. Reverting the API migration leaves recipe cards intact.
