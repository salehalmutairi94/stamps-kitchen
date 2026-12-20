# SK-DEV-010GHI | Calendars, attendance and household defaults

The existing POST /api/v1/households/{id}/meal-plan-previews route now accepts 1–30 days. A start_date in YYYY-MM-DD is required beyond seven days and for custom occasions. These are household calendar dates with no time-zone conversion. The original undated short request remains available.

## Automatic calendar

    {
      "start_date":"2028-02-28",
      "days":30,
      "meal_types":["DINNER","SNACK"],
      "snack_occasions_per_day":2,
      "repeat_every_days":1,
      "language":"ar-KW",
      "diner_ids":["<diner UUID>"],
      "allergy_declaration":"NONE_DECLARED",
      "budget_fils":75000,
      "strategy":"CHEAPEST_BASKET"
    }

Every selected meal occurs daily. SNACK occurs one to three times. All specified diners attend each occurrence. Serving factors, restrictions and equipment are applied before pricing. Ingredient quantities accumulate across every occurrence, including repetitions. The quote remains a single basket at current prices. It does not predict future availability, shelf life or separate deliveries.

## Custom calendar

Add an occasions array to replace the entire automatic schedule. For example, select two diners at the top level and supply these entries for two snack slots on one date. Choose SNACK as the only meal type in this example.

    [
      {"date":"2028-02-28","meal_type":"SNACK","slot_index":1,"diner_ids":["<A>"]},
      {"date":"2028-02-28","meal_type":"SNACK","slot_index":2,"diner_ids":["<A>","<B>"]}
    ]

Every selected diner and meal type must occur at least once. No unlisted occasion is added. No date outside the requested period, duplicate slot, skipped snack index, duplicate attendee, empty party or foreign diner is allowed. The snack count acts as an upper bound here. Household-wide rules always apply. The declaration is checked against the full party before each distinct attending group is evaluated against applicable saved rules. The returned meals are sorted by date, requested meal order and slot. Save the complete request and response through the 010DEF saved-plans endpoint. Historical snapshots retain their original shape.

## Search and repetition

With repeat_every_days set to N, matching slots N days apart share a recipe method when meal type, snack index and attending group match. This is optional and never enabled automatically. Prices, ingredients, preferences and repetition limits count each actual occurrence. A 30-day input does not guarantee a solution. Dated previews allow 256 combinations before repetition filtering. Existing pricing and workload limits remain, plus a bound of 96 party/method evaluations. SEARCH_LIMIT is inconclusive. Try an explicit shorter repeating cycle or fewer requested days. No meals are silently removed.

## Defaults

GET /api/v1/households/{id}/planning-defaults returns an ETag. PUT replaces the defaults using If-Match. The initial values are seven days, breakfast, lunch, dinner, CHEAPEST_BASKET and AUTOMATIC. The optional budget is stored in integer fils.

    {"days":14,"meals":["LUNCH","DINNER","SNACK"],"budget_fils":50000,"shopping_strategy":"CHEAPEST_BASKET","equipment_mode":"AUTOMATIC"}

These are shared form presets for owners and editors. The client maps meals to meal_types and shopping_strategy to strategy when building the explicit preview request. Changing a preset never changes active household equipment or an existing plan. Use the equipment endpoint to change actual devices. The planning route group allows up to 512 KiB for longer saved previews.

## Validation and rollback

Run validate.sh from the extracted package against clean main. It verifies the previous migration, checks the planner baseline, creates feat/planning-calendar and runs disposable checks. Use --resume after a local fix. The development database requires a separate backup and migration after validation. The down migration drops the defaults table and its values. Revisions containing new calendar fields require a compatible API for regeneration.
