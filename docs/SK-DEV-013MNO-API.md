# Grocery market API · Integration guide

Use a registered owner or editor session under /api/v1/households/{id}. Handle 404 for an inaccessible household and 403 for insufficient household permissions. All money is in integer fils. Render 1,020 fils as 1.020 KWD.

## Customer workflow

| Method and path | Request and response |
|---|---|
| GET /preferred-stores | Read store_ids and retain the ETag. |
| PUT /preferred-stores | Send store_ids with If-Match. Refresh on 412. Missing preconditions return 428. |
| POST /market-coverage | Send 1–12 store_ids and a combined 1–32 ingredient_ids or product_ids. The result groups lines by store and includes as_of and quote_required. |
| POST /basket-quotes | Send strategy, budget_fils and lines with either product_id and packages or ingredient_id, decimal quantity string and unit_id. Inspect status, items, stores and total_fils. |
| POST /price-reports | Send the quoted snapshot_id and reported_fils. Retain report_id. Identical retries reuse it. A changed amount for that same author, home and snapshot returns 409. |
| GET /price-reports | Return up to 50 newest reports by the current author in this home. Internal evidence and reviewer names stay private. |

### Example after selecting one branch

    {"store_ids":["<branch UUID>"],"product_ids":["<pack UUID>"]}

    {"strategy":"SELECTED_STORES","budget_fils":1000,"lines":[{"product_id":"<pack UUID>","packages":1}]}

    {"snapshot_id":"<items[0].snapshot_id>","reported_fils":875}

Coverage counts lines before order minimums, quantity, delivery and budget checks. COVERED still requires a quote. NO_ELIGIBLE_DATA may reflect missing or withdrawn evidence. STALE_PRICE marks observations at least 72 hours old. STOCK_UNKNOWN means no confirmed usable stock and at least one uncertain reading. OUT_OF_STOCK reflects explicit negative stock readings. MISSING_TERMS means an otherwise eligible offer lacks current delivery terms.

Report status starts at PENDING. REJECTED leaves the price unchanged. SUPERSEDED closes a report that no longer targets the current price. APPROVED records a verified price with unknown stock. Obtain a fresh quote after changes. Never use a historical report or a customer-entered amount to calculate a payable total.

## Operator workflow

- 013ABC documents branch coverage and evidence rules.
- 013DEF documents provider enablement, submit_feed, quarantine, manual retries and withdrawal. Disabling pauses imports. Withdrawal also removes eligible evidence.
- 013GHI documents schedule_feed, tick_feed, feed_monitor and bounded retry. A completed tick identifies a processed job. Inspect its state for the outcome.
- 013JKL documents review_mapping and resolve_price_report. Require independent verification and use dedicated operator credentials. No customer route grants approval authority.

Keep raw provider payloads, audit notes and reviewer credentials outside customer clients. Report history is capped at 50 results and has no pagination in this version. Price coverage does not establish delivery to a particular address.
