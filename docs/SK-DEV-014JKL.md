# Household cooking preview

POST /api/v1/households/{id}/cooking-preview uses the same registered household access check as nutrition coverage. Limit 4096 bytes. The handler reads a single database snapshot and writes no trials, recipes, pantry entries or plans.

## J · Discover trials

    {"action":"LIST","ingredient_id":"<active ingredient UUID>"}

The trials array lists available revisions for this ingredient ordered by method and descending revision. Display the method, revision and source information. An empty array means no eligible evidence. Show “No cooking data available” or “لا تتوفر بيانات للطهي”. Never substitute a similar ingredient. Trial availability is independent of household equipment and dietary compatibility.

## K · Preview a specific revision

    {"action":"ESTIMATE","ingredient_id":"<same ingredient UUID>","trial_id":"<selected trial UUID>","grams":"150.5","input_state":"COOKED"}

Use UNCOOKED for raw or dry edible input and COOKED for the desired cooked yield. Grams must be a decimal string from 0.000001 through 1000000, with up to six fractional digits. No signs, exponents or leading zeros. The server rejects missing, revoked and mismatched trials. A newer revision never silently replaces the requested one.

The response includes the trial and profile source references, raw_g, cooked_g, mass_delta_g and water_delta_g. Change is cooked minus uncooked. Unknown water change is null. Each nutrient has code, canonical unit, coverage, total for the batch and per_100g cooked. Decimal strings are rounded to six places and trailing zeros removed. Preserve zero. Display UNKNOWN as unavailable. Use ESTIMATED values for preview only. Do not calculate shopping amounts from rounded outputs.

## L · Verification

The ignored HTTP test runs only in the disposable integration database. It creates synthetic evidence and revokes it there. It checks household isolation, an empty list, explicit selection, unknowns, zero, invalid inputs and revocation. The validator runs formatting, Rust checks, tests and disposable CI. No migration or production evidence is included. Real trials require independent evidence review before use.
