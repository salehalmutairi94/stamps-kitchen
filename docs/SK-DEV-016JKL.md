# Share of recorded food discarded

POST /api/v1/households/{id}/monthly-food-waste adds discarded_share_bps to each full-month and matched-period unit row. It measures the discarded quantity divided by the sum of consumed and discarded quantities. Discarded includes waste and spoilage. Purchases, inventory balances, returns and corrections are outside this measure.

Each 100 basis points equals one percentage point. Display 1250 as 12.50%. The server totals quantities within a unit before rounding to the nearest basis point, with ties rounded upward. A missing denominator gives null. Show “No recorded activity” for null. Consumption alone gives 0 and discards alone give 10000. Incomplete logging can distort the result.

Matched rows add consumed and previous_consumed as exact decimal strings. previous_discarded_share_bps uses the same calculation. share_change_bps subtracts the two displayed rates (current minus previous) and is null when either side lacks activity. Keep units separate and show the comparison dates.

Example: 2 g discarded and 8 g consumed gives 20%. Later, 3 g discarded and 27 g consumed gives 10%. The share fell by 10 percentage points while the discarded quantity increased by 1 g. Show both figures together.

No new inputs, permissions, migrations or writes. Existing rankings still use quantities. The disposable food waste CI step covers these fields.
