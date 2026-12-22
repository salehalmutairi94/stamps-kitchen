# Daily food waste

POST /api/v1/households/{id}/monthly-food-waste adds days and loss_days to each full-month units row. The request, access rules and matched_period comparison stay unchanged. No migration is needed.

- days contains up to 31 active dates in Kuwait calendar order. Each date uses the time the movement was recorded. Today can be incomplete. An absent date means no qualifying activity was recorded for that unit.
- loss_days counts dates with positive waste or spoilage. A consumption-only date appears in days with zero discarded quantity.
- Each date has entry_count, consumed, wasted, spoiled, discarded, cumulative_discarded and discarded_share_bps. Quantities are exact decimal strings in the parent unit. Discarded equals wasted plus spoiled.
- The last cumulative_discarded equals the monthly discarded quantity. Sum daily entry counts and quantities by unit. Never sum running totals or average daily percentages. Use the monthly share returned by the API.

For example, 3 g discarded and 9 g consumed gives 2500 basis points (25%). Recording 18 g consumed on the next day leaves cumulative discards at 3 g and makes the monthly share 10%. Keep grams and pieces on separate charts.

For a bilingual chart, use “Recorded food waste” or “هدر الطعام المسجّل” and show “No recorded activity” or “لا توجد حركة مسجّلة” for gaps. The report excludes returns, adjustments, and household supplies.
