# Monthly food waste

Registered household owners and editors can POST {"year":2026,"month":12} to /api/v1/households/{id}/monthly-food-waste. The response covers shared food stock for that household. It includes activity on depleted lots. The year range is 1–9999 and the month range is 1–12. The 4096-byte request accepts only these fields.

Each units row reports consumed, wasted, spoiled and discarded (wasted plus spoiled) as exact decimal strings in the named movement unit. entry_count counts only those three movement types. Keep unit rows separate. Supplies, adjustments, returns and additions are excluded. Dates use the time of recording in Kuwait.

affected_ingredients counts all variants with positive loss. top_losses contains at most five such variants per unit ordered by discarded quantity descending and then ingredient UUID. Resolve ingredient_id against the bilingual catalogue. The totals cover all variants. Consumption alone yields an empty ranking. No qualifying events yields an empty units array.

This read-only report reflects recorded movements. It does not infer loss from expiry dates, estimate monetary value, or identify the person who recorded a movement. No schema change is needed.
