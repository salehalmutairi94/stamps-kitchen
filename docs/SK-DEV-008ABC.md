# SK-DEV-008A–C · Recipe foundation

This package starts at 8e3e2b1. Migration 17 adds the storage and validation
used by the next recipe stages. There are no live recipes or new dependencies.

## A · Recipe identity and categories

A food.recipe_cards row holds creator, source and visibility. Family visibility
requires a household. An editorial draft may omit a creator. The card carries
no publication grant. Each food.recipe_versions row has a unique number per
recipe, one language (en or ar-KW), a title, description and revision.
food.recipe_tags associates a version with meal types and cuisines.

GET /api/v1/meal-types and GET /api/v1/cuisines provide bilingual LookupPage
responses. Use q for search, limit 1–100 (default 20), and next_cursor as
the cursor for the next page. Keep the same search term. Send Accept-Language
ar-KW for Arabic. Reuse IDs from the same database. Breakfast, lunch, dinner
and snack are included alongside ten starter cuisines.

## B · Ingredients and measurements

Each method owns ordered food.recipe_inputs lines. Keep the original exact
quantity, ingredient and unit. The database rejects zero, negative and
overprecision values. Before sealing, an active ingredient and unit must
share a physical dimension or have an eligible conversion from that exact
unit to the ingredient base unit. No substitution, inverse or guessed density
is inferred. Use sk_conversions::recipe::base_quantity inside an authorized
repeatable-read transaction to convert a sealed line. Preserve the returned
source and estimate flag. Propagate missing conversions and arithmetic errors.

## C · Alternative methods

food.recipe_methods contains a serving yield, local name, preparation and
cooking times, and the author's appliance claim. Each method owns tools and
steps. Required and optional sets cannot overlap. Number steps consecutively
from 1 through at most 200. A step that names a tool must require it.
A powered requirement invalidates a no-appliance claim. Text is not inspected
for unlisted devices. Content review remains necessary.

A draft may be incomplete. Child changes increment the parent revision.
For a future seal handler, authorize the editor and lock the version first.
Check If-Match and the idempotency key in the transaction. Update sealed_at
only for a draft at the expected revision. Database triggers check all
methods, require a meal type and prevent edits to sealed contents. Start a
new version for changes. Sealing does not approve nutrition, allergens,
publication, household access or suitability for infants.

food.method_equipment_compatible(household_id, method_id) rechecks active
inputs and declared equipment and evaluates only the mandatory tools for
that method. Run this for each variant. It is an internal eligibility check,
not an authorization decision. Apply dietary checks separately.

## Verification and rollout

Run validate.sh from the extracted package. Use --resume after a local fix.
The tests use the migrated disposable CI database and roll back fixtures.
They exercise the lookups, an Arabic snack with manual and powered variants,
sealing, invalid quantities, unsupported conversions, missing steps, immutable
content, optional tools, all three equipment modes and a 0.25 kg to 250 g
conversion. The English second draft and household are also rolled back.

Back up development before applying migration 17. The down migration refuses
existing recipes or a changed category count. It cannot detect label edits
with the same count. No client recipe writes, public recipe listings,
portion scaling, nutrition totals, dietary clearance or approved recipe
seeds are included in A–C.
