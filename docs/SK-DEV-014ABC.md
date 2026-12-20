# Nutrition coverage and provenance · SK-DEV-014ABC

## A · Locate missing data

Run the read-only report from the repository root against a populated development database.

    docker compose exec -T postgres psql -X -U sk_dev -d stamps_kitchen -v ON_ERROR_STOP=1 < tests/nutrition_gaps.sql

Each active ingredient with incomplete data appears once with the preparation state, profile status and missing nutrient codes. Counts refer to active definitions with active canonical units. The frozen five-ingredient pilot has 170 recorded pairs, including 158 complete and 12 unknown. Additional catalogue ingredients without an eligible profile appear separately. The report makes no database changes.

## B · Check reference values

Registered household owners and editors can POST to /api/v1/households/{id}/nutrition-coverage. IDs come from the ingredient catalogue. Use one to 32 distinct active ingredient IDs and one to 40 distinct active nutrient codes. The request limit is 16 KiB.

    {"ingredient_ids":["<ingredient UUID>"],"nutrient_codes":["ENERGY_KCAL","PROTEIN","VITAMIN_K"]}

The response preserves both input orders. requested_pairs counts the requested combinations. complete_pairs counts only values supported by the eligible profile in their canonical unit. Each item identifies the ingredient and preparation state. Eligible profile metadata includes profile ID, revision, source code, version, source record reference and basis_grams. A decimal string represents a known amount per 100 edible grams. Use the returned unit. Do not substitute cooked and raw quantities or apply serving sizes here.

## C · Handle uncertainty

| Reason | Display rule |
|---|---|
| COMPLETE | Show the amount, including a measured zero. |
| UNKNOWN | A record exists without a complete usable amount. Show unavailable. |
| MISSING_VALUE | No canonical value matches. Show unavailable. |
| NO_ELIGIBLE_PROFILE | No currently eligible record. Hide source details. |
| AMBIGUOUS_PROFILE | More than one profile qualifies. Request review. |
| UNSUPPORTED_BASIS | The reference basis is unsupported. Request review. |

Unavailable amounts are JSON null. Never convert null to zero. The response does not determine allergen safety. Recheck eligibility before relying on old results. Invalid selections return 422. The regular household guard controls access.

The disposable regression exercises the reviewed pilot, unknown nutrients, zero, a missing profile, invalid inputs, household isolation and temporary source withdrawal. No migration, external fetch or new nutritional values are included. Before importing additional profiles, verify source permission, stable record IDs, preparation states, edible basis, units and coverage.
