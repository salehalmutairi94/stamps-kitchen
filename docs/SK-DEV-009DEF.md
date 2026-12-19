# SK-DEV-009DEF | Price imports, preferred stores and delivery quotes

Use validate.sh from the extracted folder. It checks main, creates feat/basket-pricing, applies a checked patch and runs the workspace checks and disposable integration suite. Use --resume after a local fix. No development migration, Git staging or push is performed. Back up before applying the new migration separately. The down migration discards terms, preferences, batch history and links while retaining price observations.

## Operator import

A trusted database operator registers grocery.providers against a permitted market source and explicitly enables it. Add each allowed branch to grocery.provider_stores. Call grocery.import_prices(provider_uuid, batch_key, jsonb_array) with bound parameters. Each record must contain exactly offer_id (UUID text), external_ref (unique per source), price_fils (integer KWD fils), observed_at (ISO timestamp with UTC offset) and stock_status (IN_STOCK, OUT_OF_STOCK or UNKNOWN). Price and stock are observed together. Use this channel for ordinary prices only. The underlying snapshots retain promotion support.

A batch holds 1–500 rows up to 1 MiB of JSONB text. Replaying the same key and JSONB for the same provider and source returns the original receipt. Array order matters. A changed payload, duplicate observation, unauthorized branch or malformed row aborts the whole batch. Disabling a provider blocks imports. Withdraw source permission to suppress existing observations. Access is database-only, with no external feed, public upload or provider authentication endpoint. Tests use fictional prices in the disposable market clone.

## Household API

Owners and editors use GET and PUT /api/v1/households/{id}/preferred-stores with {"store_ids":[]}. Replace up to 50 distinct active branches using the GET ETag in If-Match. Empty selections yield no selected-store offers.

POST /api/v1/households/{id}/basket-quotes is a synchronous development extension for comparing delivery costs. Example with placeholder IDs:

    {"strategy":"CHEAPEST_BASKET","budget_fils":5000,"lines":[
      {"ingredient_id":"<ingredient UUID>","quantity":"500","unit_id":"<gram UUID>"},
      {"product_id":"<tissue product UUID>","packages":1}
    ]}

Use 1–32 lines. Aggregate repeated ingredient IDs and repeated product IDs before calling. Ingredient quantities are positive decimal strings with up to six fractional digits. Product lines order 1–10000 whole packs for any category. All lines are mandatory. Each line uses one listing with the minimum whole packs covering demand. No splitting a line, buying extras to meet thresholds, dietary approval, address eligibility check, stock reservation or order placement. The caller must apply household restrictions separately.

CHEAPEST_BASKET allows multiple stores. SINGLE_STORE requires one branch. SELECTED_STORES limits candidates to saved preferences. Every branch needs explicit terms in grocery.delivery_terms with a permitted source. Latest started terms supersede older ones even after expiry. Minimums and waiver thresholds use merchandise subtotals. Fees apply once per used store. The lowest complete cost wins, then fewer stores, then stable branch and offer IDs in input order.

OK and OVER_BUDGET include receipt lines, terms, store breakdown, total, remaining amount and shortfall in fils. UNAVAILABLE reports one-based lines without eligible options. NO_FEASIBLE_BASKET means the combination rules failed. SEARCH_LIMIT withholds partial results after 1024 candidate rows or 100000 search steps. AMOUNT_LIMIT covers totals beyond the safe JSON integer range. Requote before committing to a plan.

## Synthetic example

500 g lentils and one tissue pack cost 425 + 800 + 200 delivery across two stores, or 1525 with a delivery waiver at branch A. At 1424 fils the mixed basket is one fils over budget. No line is dropped.
