# Pantry imports and expiry | SK-DEV-012DEF

Run validate.sh after merging 012ABC. Use --resume for local fixes. Development requires a separate backup and migration. The down migration refuses to remove links while any purchases have been imported. Reconcile and preserve the history before rollback.

## D • Credit a completed purchase

All routes below use /api/v1/households/{id}. Only the current list author with owner or editor access may import. Completing a trip alone never credits pantry stock. Explain that the new lot, product type, quantity, location and expiry will be visible to household pantry editors even if the source shopping list is private. Obtain confirmation.

1. GET /shopping-lists/{list_id}/purchase-history. Use the purchase UUID and current net package balance. A checklist position, product UUID or trip event cannot substitute for the purchase UUID.
2. POST /pantry-imports with a new Idempotency-Key of 16–128 characters. Omit location_id or expires_on when unknown.

    {"list_id":"<list UUID>","purchase_id":"<purchase UUID>","confirm_household_stock":true,"location_id":"<location UUID>","expires_on":"2028-02-29"}

3. Expect 201 and Location. A retry with the same key and unchanged JSON returns the original receipt. GET Location for the current balance, expiry and ETag. The unique purchase constraint prevents double credits with different keys. Conflicts return 409. Incorrect dates or missing confirmation return 422. A missing or inaccessible list returns 404.

One purchase creates one lot for the full positive net quantity. For separately dated packs, record separate partial purchases before completing the trip. Imports use the receipt position, product identity and reviewed ingredient mapping. A 1 kg retail pack mapped to 1000 usable grams contributes 1000 g exactly once. A non-food four-pack contributes four units when its catalogue base is EA. Food extras without a recipe ingredient reference, withdrawn mappings, changed pack metadata, incompatible storage and unsupported conversions are rejected. No guessed yields or conversions are applied. Do not also enter the same stock manually.

## E • Manage a lot

GET /pantry-lots covers manual and imported entries. Page by limit (1–100, default 20) and cursor. Filter by location_id or status. Dates use the household calendar in Asia/Kuwait. Status values are EMPTY for zero quantity, UNDATED for no date, EXPIRED for past dates, TODAY, SOON for the next seven days and LATER. ALL is the default. The date and days_to_expiry support display and sorting. Date labels alone cannot determine food safety.

GET /pantry-lots/{lot_id} returns the current ETag. PUT the same URL with If-Match and both fields. Use null to clear a value.

    {"location_id":null,"expires_on":"2028-04-02"}

Only compatible locations in this household are accepted. A missing precondition returns 428 and an outdated one returns 412. Refresh before reconciling a stale edit. The version covers stored lot changes. Refresh clock-derived status at Kuwait midnight. This route cannot change quantity or product identity.

## F • Refund reconciliation

Refunds before import reduce the eligible net package count. After import, recording a package refund through the existing trip-events endpoint updates the linked stock in the same database transaction. The original per-pack conversion remains fixed. A price-only refund leaves stock and its version untouched. Returned stock never spills into another lot. If a return exceeds available stock, the lot stops at zero and unmatched_return_quantity records the unresolved difference for review. It does not add an artificial negative balance.

The disposable test covers a completed receipt with two 1 kg lentil packs and four tissue boxes. It exercises concurrent retries, private access, duplicate keys, incompatible storage, a stale edit, upcoming expiry, price-only and package refunds and replay. A single returned lentil pack leaves 1000 g. Manual consumption, waste, reconciliation of unresolved differences and planner deductions remain separate work.
