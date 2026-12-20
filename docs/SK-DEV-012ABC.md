# Pantry foundation | SK-DEV-012ABC

Run validate.sh on clean main after 011GHI. Resume after a local correction with --resume. The validator uses a disposable clone. Back up the development database before migrating separately. Rollback refuses to discard existing pantry records.

## A • Household boundaries

Use a registered owner or editor session under /api/v1/households/{id}. Other roles are denied in this phase. Stock is shared within that household. All writes require a new 16–128 character Idempotency-Key per action. Replays of the identical JSON and resource by the same actor in the same home return the original 201 response with Location. Changed input under that key returns 409. Two different keys represent separate additions, including when the ingredients match. Read access is checked again before replay.

## B • Locations

POST /pantry-locations with an Arabic or English label of up to 80 characters. Choose CUPBOARD, FRIDGE, FREEZER or SUPPLIES. Normalized names are unique within a household.

    {"kind":"FRIDGE","name":"ثلاجة المطبخ"}

Use the returned id as location_id. Food cannot be assigned to SUPPLIES. A supply cannot be assigned to a food location. Omitting location_id creates unassigned stock. Location names and types are organizational labels.

## C • Opening stock and balances

POST /pantry for an active technical ingredient. Obtain IDs from the ingredient and unit catalogues.

    {"ingredient_id":"<dry lentils UUID>","quantity":"1.250001","unit_id":"<KG UUID>","location_id":"<cupboard UUID>","expires_on":"2028-02-29"}

POST /pantry-supplies for a non-edible item type. Supplies never acquire an ingredient ID.

    {"item_type_id":"<tissues UUID>","quantity":"4","unit_id":"<EA UUID>","location_id":"<supplies UUID>"}

Use positive decimal strings with up to 12 integer and six fractional digits. Base quantities must be below one trillion. Conversion is exact within the same dimension and canonical base units only. Counts must convert to whole units. Invalid dates, mismatched dimensions, inactive catalogue entries, incompatible locations and precision loss return 422. One entry is one separately traceable opening quantity.

GET any collection above with limit from 1 to 100, default 20. Use next_cursor as cursor until null. For stock or balances, location_id filters results. Cursors are scoped to the route, user, household and filter. Follow the returned Location for a single record. Stock detail includes its ETag.

GET /pantry-balances for grouped totals by technical ingredient or supply, location and canonical unit. Labels are bilingual. on_hand includes all recorded stock. in_date excludes dates before today in Asia/Kuwait and includes undated entries. An unknown date is not proof of freshness. The result does not determine suitability for a particular meal. Individual available_quantity records physical quantity even after expiry.

The location_id property and the location, supply, detail and balance routes extend the v1.1 draft. The base food endpoint also accepts the draft request without a location. Purchase imports, lot lifecycle, consumption, waste, corrections and planner deductions are later stages. No shopping receipt is automatically credited here.

## Disposable regression

The test checks that 1.250001 kg yields exactly 1250.001 g. With 250 g of expired lentils the expected balances are 1500.001 g on hand and 1250.001 g in date. A separate household supply remains isolated. Concurrent requests with the same key must leave exactly one unassigned entry. Other checks include replay, cross-household location references, access changes, invalid dates, fractional counts and cursor reuse across collections.
