# SK-DEV-010DEF | Saved plans and variety

Run validate.sh on clean main after 010ABC. Preflight compares the previous planner with the bundled baseline through rustfmt. The installer updates the source and CI only. The new migration runs in disposable validation. Back up before applying it separately to development. Its down migration permanently removes saved revisions.

## Preview options

The existing meal-plan-previews endpoint accepts three optional fields. Omission preserves the original pricing order and 64-menu cap.

- prefer_variety set to true ranks affordable menus by lowest peak recipe count, most distinct recipes, most LIKE findings across diners and ingredients, then lowest cost. The lowest_cost_option is included if different. Over-budget results always use the cheapest priced menu.
- max_per_recipe from 1 to 28 caps each recipe across the entire schedule, regardless of method. REPETITION_LIMIT means no menu met the cap.
- optional_product_id names one existing explicit extra. After the full search fails to find an affordable menu, the planner may propose removing that whole product. The alternative shows its requested and proposed package counts. Meals, portions, other purchases and filters stay intact. The proposal is read-only. Acceptance with renewed consent is future work.

Any of these options activates a 256-menu bound before repetition filtering. The existing 24-method and aggregate work limits still apply. SEARCH_LIMIT leaves the decision unresolved. This remains a bounded search with a one-week horizon.

## Private saved history

The following are development routes under /api/v1/households/{id}. Only a current owner or editor may access their own snapshots. They are historical, may contain private recipe metadata and must never serve as a current stock, dietary or availability check.

1. Request a preview. Keep the exact request object and response.
2. POST saved-plans with plan_id (a fresh nonzero UUID), revision (1), request (the original object) and expected (the complete response). A new revision is re-evaluated under repeatable read. Only a matching WITHIN_BUDGET result can be appended. A changed quote, gap or conflicting retry returns 409. Refresh the preview before retrying changed terms. An exact retry of an existing revision returns its historical receipt.
3. GET saved-plans lists the latest 50 plan IDs and revision numbers for this author, with has_more. GET saved-plans/{plan_id}/{revision} returns a specific historical record.
4. To revise, repeat the preview and append with the same UUID and the next consecutive number. Earlier snapshots remain intact. A unique key protects concurrent inserts and a composite self-reference prevents revision gaps. Update and delete triggers reject ordinary mutations.

These routes do not implement shared family publication, asynchronous jobs, retention erasure, checkout, or the final normalized planning contract. Add database role isolation and retention procedures before production. Test coverage includes cross-household denial, replay, tampering, gaps, history, SQL immutability, repetition, variety and optional alternatives.
