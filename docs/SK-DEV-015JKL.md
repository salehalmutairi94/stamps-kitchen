# Compare equal numbers of completed days

POST /api/v1/households/{id}/monthly-spending adds matched_period. The existing monthly totals, previous_month, weekly balances and budget status still use the full recorded periods.

Both windows begin on day one. The day_count is the smallest of the two month lengths and the number of complete days in the requested month at statement start in Asia/Kuwait. On December 22, the comparison covers December 1–21 and November 1–21. A completed March following a leap February compares 29 days on each side.

The value is null on the first day of the current month, for future months and for January of year 1. For a valid window without visible activity, counts and amounts are zero.

- start_date and end_date are inclusive Kuwait dates. previous_start_date and previous_end_date identify the preceding window.
- entry_count and previous_entry_count include purchases and adjustments visible to this caller.
- net_fils and previous_net_fils include delivery and signed adjustments. change_fils is the requested window minus the preceding window. Amounts are integer strings.
- Use the returned dates in the UI. A lower recorded total can reflect missing entries or refunds. It does not establish savings.

No new inputs, routes, migrations or writes. The additional aggregation reuses the visible two-month ledger.
