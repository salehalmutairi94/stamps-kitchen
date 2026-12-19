# SK-DEV-010ABC | Household meal plan previews

The synchronous development route POST /api/v1/households/{id}/meal-plan-previews is available to registered household owners and editors. It evaluates the same selected diners for every requested occasion on days 1 through 7. This phase has no new migration or saved plan. The async plan job and acceptance contracts remain separate work.

## Example input

    {
      "days":2,
      "meal_types":["LUNCH","DINNER"],
      "language":"ar-KW",
      "diner_ids":["<household diner UUID>"],
      "allergy_declaration":"NONE_DECLARED",
      "strategy":"CHEAPEST_BASKET",
      "budget_fils":5000,
      "extras":[{"product_id":"<tissue product UUID>","packages":1}]
    }

Use actual UUIDs. Include 1–20 distinct diners. Repeat 1–4 distinct occasions per day in the supplied order from BREAKFAST, LUNCH, DINNER and SNACK. Choose en or ar-KW. Use DECLARED when recorded allergies apply. UNKNOWN requests review. CHEAPEST_BASKET, SINGLE_STORE and SELECTED_STORES reuse the branch settings and delivery rules from 009DEF. Up to 16 different explicit product purchases are mandatory. Extras are purchases only and undergo no dietary screening. The preview does not certify retail product allergens or nutritional adequacy.

## Decision rules

Resolve authorization and read the latest visible sealed recipes in a repeatable-read transaction. Require equipment compatibility and exact scaled portions. Reject blocked, unresolved and AVOID results. The evaluator also checks allergy declarations, missing portion factors and infant review. LIKE scoring and variety are deferred. Repeated recipes are allowed.

Enumerate complete menus and aggregate compatible quantities into base units before applying pack rounding. Exclude menus with unsupported units, missing prices or unsatisfied order rules. Product purchases remain separate from meal demand. Use one price lookup across all eligible requirements. Compare by total fils including delivery, then stable enumeration order. Each demand uses a single listing. No meal or pack reduction is applied. Prices and stock must be checked again before saving.

WITHIN_BUDGET and OVER_BUDGET include daily meals with exact recipe version and method IDs, serving totals, required equipment, requirements and the basket receipt. The result is the cheapest priced menu within the supported search. Inspect menus_priced, menus_checked, diet_filtered and evaluation_skipped for coverage. NO_PRICED_PLAN can indicate missing commercial data or unsupported conversions. NO_ELIGIBLE_METHOD identifies uncovered meal types. Neither establishes that the household budget is insufficient.

SEARCH_LIMIT withholds partial results. Initial limits are 24 method/occasion pairs, 64 complete menus, 8192 expanded ingredient lines, 32 requirements per menu, 256 distinct price lookups, 1024 offer rows and 250000 estimated basket branches overall. The existing basket solver retains its own 100000 step limit.

## Validation

Run validate.sh after extracting the package. It checks main and the previous migration, prepares feat/meal-planning, runs Rust checks and exercises the protected route on the isolated synthetic market before the basket tests change delivery terms. Use --resume after local edits. No development prices are seeded. Synthetic test recipes exist only in the disposable clone.
