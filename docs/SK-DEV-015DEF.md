# Weekly spending and monthly balance

POST /api/v1/households/{id}/monthly-spending accepts the same request as 015ABC.
All previous fields, including the sparse days array, retain their meanings.

- weeks covers every calendar day of the requested Kuwait month once. Weeks run Sunday through Saturday, with inclusive start_date and end_date clipped to month boundaries. Four to six rows appear in chronological order, including inactive weeks.
- net_fils is that week's signed change. cumulative_net_fils includes all changes since the start of the month. balance_fils subtracts that cumulative total from the requested monthly budget. All amounts remain integer strings. The last row reconciles with the monthly net and balance.
- first_over_budget_date is the first Kuwait date whose end-of-day cumulative net strictly exceeds the target, or null. A later refund can restore a positive balance without erasing this date. Same-day reversals count toward the same closing total.
- Only recorded events visible to the caller count. Future weeks show zero activity and carry forward the latest balance. This is neither a forecast nor a separate weekly allowance.

No schema, permissions, or write changes. The existing disposable monthly test now also exercises weekly boundaries and access changes.
