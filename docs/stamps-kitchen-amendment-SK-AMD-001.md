# SK-AMD-001 — Approved scope amendment
Date: 2026-12-14 | Applies to BRD, PRD, SRS, SAD, DBD, OPT, API and UX baselines.

## Confirmed product scope
- Hierarchical bilingual catalogue: Food, Snacks & Drinks, Household (cleaning, hygiene and supplies). Item types are distinct from branded SKUs and retailer offers. Customer-facing Arabic uses natural Kuwaiti terminology; technical nutrient/edible-weight metadata is internal.
- Snacks are both optional scheduled meal occasions and separately requested packaged purchases. Food preferences are not automatically mandatory purchases. Additional groceries carry explicit quantities and essential/optional priority; default essential is proposed for explicit shopping requests.
- All selected purchases share a single integer-fils KWD budget. Non-food items never enter recipe or nutrition calculations. Avoid double counting edible products allocated to scheduled meals and additional grocery demand.
- First attempt complete plan; compare lower-cost eligible offers, validated simpler recipes and reuse of ingredients. If still unsuccessful, return clearly identified alternatives with optional product reductions and/or uncovered meal occasions. Explicit acceptance is required for any reduction of requested coverage or quantity. Essential purchases, restrictions, portions for covered meals and appliance constraints are not relaxed. If no valid affordable alternative exists, return accurate infeasibility/data/timeout status. Partial coverage is not a complete feeding plan.
- Keep Rust/Axum/Tokio, PostgreSQL 18, SQLx, Flutter, SvelteKit, 28 logical modules, minimal AI recipe generation, 1.990 KD subscription after 3 free public-launch months, growth-gated ads, 300–400 KD monthly funding. Existing security and safety rules remain in force.

## Physical database design changes (DDL pending)
| Entity/change | Columns and rules |
|---|---|
| grocery.product_categories | id UUID PK, parent_id UUID nullable self FK, code TEXT unique, department TEXT controlled enum, name_en/name_ar TEXT, active BOOL; prohibit cycles and department mismatches. Index parent_id, active. |
| grocery.item_types | id UUID PK, category_id UUID FK, code TEXT unique, name_en/name_ar TEXT, base_unit_id UUID FK food.units, is_edible BOOL, active BOOL; index category_id, active; normalized aliases via separate junction/alias records. |
| grocery.products | item_type_id UUID FK; retain branded package and retailer mapping; require classification before offer eligible. Index item_type_id. |
| grocery.item_type_aliases | item_type_id UUID FK, locale TEXT, alias TEXT, normalized_alias TEXT; composite unique scope; searchable index. |
| planning.plan_grocery_requirements | id UUID PK, revision_id UUID FK, item_type_id UUID FK, quantity NUMERIC(18,6) positive, unit_id UUID FK, priority TEXT ESSENTIAL/OPTIONAL; index revision_id. |
| planning.plan_meal_types / planned_meals | SNACK catalogue entry; slot_index SMALLINT positive; uniqueness (plan_day_id, meal_type_id, slot_index); request records retain snack count. |
| planning.plan_alternatives | id UUID PK, original revision/request reference, optimization_run_id UUID FK, candidate basket/result reference, status, expires_at, accepted_at nullable; immutable preview, scoped to household; accept with revalidation. |
| planning.uncovered_meal_occasions | revision/alternative FK, date DATE, meal_type_id UUID FK, slot_index SMALLINT; unique occasion per owner; absence distinct from planned meal. |
| planning.optional_grocery_reductions | revision/alternative FK, requirement_id UUID FK, requested/proposed quantity NUMERIC(18,6), unit_id UUID FK; proposed <= requested; never essential. |
| planning.basket allocation extension | Additional grocery demand allocations linked to requirement_id, normalized unit/quantity; share product capacity with ingredient allocations to prevent double counting. |

Use composite ownership FKs, RLS and transaction validation as in SK-DBD-001. Exact lifecycle, FK and retention DDL must be tested before production.

## Optimization change
For each requested occasion t, sum(x[k,t]) = 1 for complete plans; for proposed partial plans sum(x[k,t]) + uncovered[t] = 1, uncovered binary. Preserve serving demand for selected methods. Each essential extra grocery requirement must be fulfilled; optional quantity may be reduced only in disclosed alternatives. Combined package cost + fees - discounts <= original budget. Use normalized unit capacity constraints across all allocations. Search full coverage first; for partial previews prioritize coverage and explicit essential quantities, subject to validated objective policy. No claim of full optimality for partial plans. Accept in transaction only after checking prices, ownership, availability, restrictions and disclosed reductions; changed terms require new consent.

## API and UX changes
See stamps-kitchen-openapi-v1.1.yaml (contract revision, not an implementation). Category and item-type browsing, admin catalogue CRUD subset, snack count, extra grocery requirements, alternative preview and acceptance, coverage metadata. Preserve existing /api/v1 development prefix. New response requirements are prelaunch contract changes, not guaranteed backward compatible. Prototype V1.1 remains synthetic and limited. Actual grocery coverage and source licensing, safety review, solver benchmarks, privacy and billing verification remain unresolved.

## Acceptance additions
- Hierarchical catalogue search in Arabic and English; category changes preserve selection; non-food excluded from nutrition/recipes.
- Snack occasion counts and grocery quantities included; no shared package double counting.
- Full plan attempted before reduction; partial preview names uncovered occasions; optional reductions show quantity changes. No finalization before explicit approval; no changed terms without renewed consent.
- Essential demand over budget cannot be bypassed. Unknown data or timeout never reported as proven infeasibility.
- Display بيض rather than internal edible-weight metadata; keep needed raw/cooked distinctions for calculations.
