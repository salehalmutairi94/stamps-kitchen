# Pantry module review · SK-DEV-012MNO

## M · From physical stock to a shopping list

The disposable pantry_lifecycle test uses two 750 g dinners and a budget of 900 fils. All prices are synthetic. The first preview is saved as revision 1.

| Action | Physical grams | Grams to buy | Total including delivery |
|---|---:|---:|---:|
| Open one lot | 1500 | 0 | 0 |
| Consume 500 g | 1000 | 500 | 525 |
| Waste 0.001 g | 999.999 | 500.001 | 880 |
| Correct to a verified 1500 g | 1500 | 0 | 0 |

Consumption invalidates revision 1 for a new list. The original snapshot remains readable by its author. Revision 2 creates one shopping list at 525 fils. That list retains its ID and original price after the waste event. Replaying consumption returns the earlier receipt and leaves the physical balance intact. The correction restores quantity with a new stock revision. Revision 1 stays stale. Revision 3 requires no purchase and creates no additional shopping list.

## N · API review

See SK-DEV-012MNO-API.md for client behavior across the four pantry increments. The package adds no production endpoints or schema changes.

## O · Verification and release

The installer registers the exact ignored test in disposable CI. Its read-only SQL checks all lots in the clone for opening records, event continuity, unit and household consistency, revisions and ledger balance. Metadata changes can skip revision numbers. The new lot must have exactly four events. Existing pantry, import, refund, movement and planner suites stay enabled.

Run validate.sh on clean main. A local pass requires formatting, workspace checks, Clippy with warnings denied, workspace tests and disposable integration. After a local fix use validate.sh --resume. Merge only after the branch and pull request checks pass. Verify the main workflow after merging.

The review covers recorded quantities and deterministic estimates. It cannot verify physical freshness, real prices or concurrent reservations. Separate saved plans may rely on the same stock. Unmatched returns require review. The planner compares pantry-first and full purchase, leaving intermediate stock-use levels outside its search.
