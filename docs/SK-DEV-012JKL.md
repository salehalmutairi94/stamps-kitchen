# SK-DEV-012JKL · Pantry-aware planning

Set "use_pantry" to true in the plan request to enable this feature. The default is false and preserves previous responses. No migration is needed.

The planner evaluates complete portions and dietary and equipment restrictions before deducting stock. Each menu starts with a fresh virtual balance. The earliest expiry is used first through the expiry day inclusive. Undated lots come last, then stock ID breaks ties. Undated schedules start today in Kuwait. Past meals, expired stock, unresolved return shortfalls, other ingredients and incompatible units receive no credit. Extras remain explicit purchases.

The pantry report gives gross_requirements, mode, reserved and allocations. Each allocation identifies the date, one-based position in the returned meals, ingredient, base unit, decimal amount, stock ID, revision and expiry. Requirements contain the remaining shopping demand. The planner prices whole packs after deduction. It compares PANTRY_FIRST with BUY_FULL when stock helps, including order minima and delivery fees. It prefers pantry use on a tie. Intermediate levels of stock use are outside this search. Existing limits apply plus 2,048 relevant lots and 100,000 allocation checks per menu comparison batch.

Planning and saving neither consume nor reserve stock. Separate plans can assume the same stock. New shopping lists recheck their source. Existing lists remain historical. When everything is covered the list endpoint returns HTTP 200 with status NO_PURCHASE_REQUIRED and creates no list. Shared shopping documents omit lot details.

Run validate.sh from the package to check Rust and the disposable integration suite. The synthetic two-dinner test expects 1,375 fils before stock, 525 after partial coverage and zero with sufficient eligible stock.
