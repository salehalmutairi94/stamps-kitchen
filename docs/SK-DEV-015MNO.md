# Daily guide for the remaining monthly budget

POST /api/v1/households/{id}/monthly-spending returns daily_guide for the current Kuwait month and null for other months. The request and existing response fields stay unchanged.

The guide divides the positive part of balance_fils across the remaining calendar days, including today. Today's recorded purchases have already reduced the balance. This is a suggested amount for additional spending from now on. Recalculate after each receipt, adjustment, change in sharing or Kuwait midnight.

- as_of_date and end_date are inclusive Kuwait dates. days_left counts both endpoints.
- available_fils is the monthly balance floored at zero. An overrun remains visible in the signed top-level balance_fils.
- per_day_fils uses whole fils. remainder_fils stays unallocated. For 10,003 fils over ten days the guide suggests 1,000 fils per day and leaves 3 fils.
- All monetary fields are integer strings. Multiplying per_day_fils by days_left and adding remainder_fils exactly recovers available_fils.

Only visible recorded activity counts. A refund from a prior purchase can raise the balance above the original target. The guide cannot account for unrecorded purchases or pending commitments. It does not reserve funds or change meal plans. No migration is required.
