# Food waste over equal periods

POST /api/v1/households/{id}/monthly-food-waste keeps the existing request, access checks and full monthly units array including today's activity. The new matched_period compares days starting on the first of each month. The shorter month and the number of completed Kuwait days limit the comparison. December 22 compares December 1–21 with November 1–21.

Display day_count and both inclusive date ranges. matched_period is null on the first day of the current month, for future months and for January of year 1. A valid comparison with no recorded activity has an empty units array.

Each comparison row covers one movement unit present on either side. Quantities are exact decimal strings. discarded is wasted plus spoiled. discarded_change subtracts previous_discarded from discarded. For example, 5 g recorded against 8.000001 g gives "-3.000001". Never sum across units.

entry_count and previous_entry_count include consumption, waste and spoilage. A zero count means no qualifying entries were recorded on that side. Show missing records explicitly before interpreting a negative change as improvement. No adjustments, returns or supplies count. No financial value is inferred.

The disposable CI script runs tests/food_waste.sh through PostgreSQL using temporary tables and rollback. No migration is required.
