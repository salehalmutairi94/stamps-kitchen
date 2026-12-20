# Pantry API · Client reference

All paths are relative to /api/v1/households/{id}. Use the current registered session. Pantry management is shared by owners and editors. Keep saved plans scoped to their author. Never infer access from a cached receipt.

| Operation | Route | Client behavior |
|---|---|---|
| GET, POST | /pantry-locations | Use CUPBOARD, FRIDGE, FREEZER for food or SUPPLIES for non-food. |
| GET, POST | /pantry | Open one food lot with ingredient_id, unit_id and quantity. |
| GET, POST | /pantry-supplies | Use item_type_id for a non-food entry. |
| GET | /pantry-balances | Show on_hand separately from in_date. |
| POST | /pantry-imports | Use list_id, purchase_id and confirm_household_stock set to true after confirmation. |
| GET | /pantry-lots | Filter by location_id or status. |
| GET, PUT | /pantry-lots/{lot_id} | Send If-Match and both location_id and expires_on. Null clears a value. |
| GET, POST | /pantry/{entry_id}/movements | Read the food ledger or record a movement. |
| GET, POST | /pantry-supplies/{entry_id}/movements | Read the supplies ledger or record a movement. |
| POST | /meal-plan-previews | Add use_pantry set to true to deduct eligible food before package pricing. |
| POST | /saved-plans | Submit plan_id, revision, request and the exact expected preview. |
| GET | /saved-plans/{plan_id}/{revision} | Display a historical snapshot. |
| POST | /shopping-lists | Send plan_id and revision for a saved plan or job_id for an accepted alternative. |

## Recording stock

Use a distinct 16–128 character Idempotency-Key for each opening, location creation, import or movement. Retry the same action with identical inputs. Read current stock after a replay because the receipt describes the original action. Follow next_cursor on paginated pantry collections. Keep cursors scoped to the same user, household, resource and filters.

Send exact decimal strings with up to six fractional places. Counts must resolve to whole pieces. ADD increases the balance. CONSUME, WASTE and SPOILAGE deduct a positive amount. CORRECT sets an absolute quantity including zero and requires the current If-Match or expected_etag. Refresh on 412, supply a missing precondition on 428 and correct invalid quantities or units on 422. Resolve conflicts on 409 before retrying.

Use the purchase ID from purchase-history once per imported purchase. Explain household visibility before import. A package refund reduces the linked lot. Price-only refunds leave quantity unchanged. Flag unmatched_return_quantity for reconciliation.

## Planning and checkout

The default use_pantry value is false. When enabled, display pantry.gross_requirements as recipe demand, pantry.allocations as proposed usage and requirements as shopping demand including extras. Keep all money in integer fils. Preserve the selected pantry mode, including BUY_FULL when a store threshold makes that choice preferable. An alternative has its own pantry report and requires acceptance.

Expiry uses the Kuwait calendar through the meal day inclusive. Undated lots come last. Lot status values are EMPTY, UNDATED, EXPIRED, TODAY, SOON and LATER. Refresh dates at Kuwait midnight. A date alone cannot establish freshness.

On PLAN_CHANGED or REFRESH_PLAN, obtain a new preview and show changes before saving. Existing lists retain historical terms. HTTP 200 with NO_PURCHASE_REQUIRED has no list ID. Skip trip creation. A preview, save or list never reserves or consumes stock. Record actual usage separately. Keep stock IDs and allocation details out of shared list views.
