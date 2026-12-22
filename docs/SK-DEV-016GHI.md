# Which ingredients changed most?

POST /api/v1/households/{id}/monthly-food-waste keeps the existing request and full-month rankings. Each matched_period.units row adds three fields.

- changed_ingredients counts ingredient variants whose combined waste and spoilage changed across the matched days.
- top_changes lists up to five of those variants by absolute discarded_change, breaking ties by ascending ingredient UUID. Resolve ingredient_id with the bilingual catalogue. Multiple lots of the same variant in the same unit count together.
- other_discarded_change is the signed sum for all remaining variants. Add it to the signed changes in the list to recover the unit total. A zero remainder can include offsetting changes.

Each ranked row includes discarded and previous_discarded, signed wasted_change and spoiled_change, and their sum discarded_change. All quantities are exact decimal strings in the parent unit. A positive sign means more recorded loss. Entry counts include consumption and help identify periods without activity. No recorded entries cannot establish that waste really fell.

Keep units separate. A change from 1 g wasted to 8 g spoiled contributes +7 g. A different ingredient going from 7 g to zero contributes −7 g. Both can appear even when the unit total is unchanged. A switch between waste and spoilage with no change in combined quantity is excluded.

No migration or new permission is needed. The disposable SQL checks run through the existing food waste CI step.
