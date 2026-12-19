# SK-DEV-009GHI | Optional purchase previews

This read-only extension uses the 009DEF price, stock and delivery rules. No schema change or persistent acceptance. Run validate.sh on a clean main checkout. The script creates feat/basket-previews and tests with the disposable market clone before its existing tests alter the terms. Use --resume for a retry after editing.

## Request

POST /api/v1/households/{id}/basket-previews with the registered owner or editor session. Substitute the actual UUIDs in the example.

    {
      "strategy":"CHEAPEST_BASKET",
      "budget_fils":1425,
      "lines":[
        {"product_id":"<tissue UUID>","packages":2},
        {"ingredient_id":"<lentil UUID>","quantity":"500","unit_id":"<gram UUID>"}
      ],
      "optional_product_ids":["<tissue UUID>"]
    }

Every ingredient and every unlisted product stays essential. Pass [] for no optional items. Require at least one essential line. Reject repeated, unknown or ingredient-only IDs in the optional list. The request uses concrete products for extras. Meal-plan item-type selection, dietary evaluation, receipt persistence and acceptance are separate work.

## Decision rules

Compare the complete request first. Use one set of eligible offers for all variants. Only if necessary, vary optional products by whole packs down to zero. Recompute minimum orders and delivery charges on every combination. Rank affordable results by fewest packs removed, then fewest changed lines, then lowest total fils, with stable request order breaking ties. Preserve the original one-based line numbers in the receipt.

COMPLETE returns the affordable full quote. PREVIEW_ONLY includes the original quote and an alternative with requires_acceptance and the requested and proposed quantities. Never commit or display a preview as accepted. Reprice before accepting any future purchase. ESSENTIAL_UNAVAILABLE identifies missing coverage in the full quote. NO_AFFORDABLE_ALTERNATIVE means no allowed reduction worked under the current pricing rules. Inspect full.status for the original reason. SEARCH_LIMIT withholds incomplete comparisons. The existing quote endpoint is unchanged.

The preview examines at most 256 quantity combinations, including the original, with a conservative 250000 branch work limit for alternatives and the original 009DEF per-quote limits. A complete affordable result can return before enumeration. Optional products use unit pack pricing. Totals beyond the supported range cannot be offered.

## Synthetic regression

At 2125 fils two tissue packs meet branch B's delivery waiver and lentils cost 525 including delivery from A. At 1425 fils one tissue pack fits after recalculating delivery. At 525 only lentils fit. At 524 no allowed reduction works. These are fictional CI observations.
