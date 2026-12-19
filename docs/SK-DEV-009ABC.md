# SK-DEV-009ABC · Kuwait market foundation

Start on clean main after the 008JK merge. Run the extracted validate.sh.
After a local correction run it with --resume. Migration 20261219233000
is the 21st migration. Validation uses disposable SQLx databases. Back up
development before applying the migration. Rollback refuses populated tables.

## A · Retailers and stores

Retailer codes identify bilingual operators including cooperative societies.
Branch codes are unique within a retailer. Stores are Kuwait-only with Arabic
and English area labels. Deactivation hides all dependent listings. There are
no real retailer records, live feeds, geographic claims or scrape jobs included.
The two sample operators and prices exist only in the isolated CI clone.

## B · Products and ingredient matching

A product belongs to one existing item type. A package consists of package_count
units each containing package_quantity in package_unit_id. The public v1.1
quantity is the total contents of one sale pack. Enter count units as whole
pieces. GTIN is text to preserve leading zeros. GTIN-8, UPC-A, EAN-13 and
GTIN-14 share a left-padded identity and require a valid check digit. A valid
check digit does not establish the product's authenticity.

Matching requires the same edible item type, active catalogue ancestors and
units, an explicit reviewed mapping and a permitted, unexpired source.
Usable quantity means the entire pack's verified usable amount. DIRECT must
match exactly. REVIEWED_YIELD may be lower. Cross-dimension matches require
an eligible, non-estimated directed conversion to the ingredient base unit.
The service never guesses density or automatically approves a brand or barcode.
An ingredient match is insufficient for allergy or dietary clearance. Household
products such as tissues can be priced but cannot become recipe ingredients.

## C · Prices and stock

KWD amounts are whole fils from 0 to 9007199254740991. The database rejects
fractions rather than rounding them. Snapshot identity and external references
are retained. Add a new row for each observation. The latest observed_at wins,
with snapshot UUID as the deterministic tie-breaker. Observation timestamps in the future
are rejected by checking against server time. If the newest source loses
permission, the current offer disappears. There is no silent fallback to an
older source. Previously permitted history is filtered at query time.

Only a single unconditional discount confirmed at observation time is supported.
Its window includes the start and excludes the end. The current view falls back
to the same snapshot's regular price on expiry. History preserves the observed
discount. Bundles, coupons, minimum spends and loyalty conditions are deferred.

Development defaults are RECENT under 24 hours, AGING from 24 to under 72,
and STALE from 72 hours. Stock older than or equal to 24 hours is UNKNOWN.
The public listing can show stale and out-of-stock items. The planner view
requires a non-stale price and currently reported IN_STOCK. Stock can change.
Tune the thresholds once feed agreements and update intervals are established.

## Public read API

Use GET with the /api/v1 prefix and Accept-Language ar-KW or en. Lists
return items and next_cursor. Send the same filters with the next cursor.
The default limit is 20, maximum 100. Detail responses have an ETag.

| Path | Additional filters or behavior |
| --- | --- |
| /retailers | q searches retailer name and code |
| /stores | q, area, retailer_id |
| /stores/{id} | Branch and area |
| /products | q, category_id including descendants, item_type_id, ingredient_id, store_id |
| /products/{id} | Sale pack summary |
| /offers | Same filters as products. Price and stock from current view |
| /offers/{id} | Current KWD price and source snapshot ID |
| /offers/{id}/history | Most recent observation first, limit and cursor only |

Search covers both languages, brand and barcode. Product filtering by store
indicates a listed offer, not guaranteed availability. In an empty development
database the collections are empty. No unauthenticated writes were added.

## Verification

The CI script creates stamps_kitchen_009abc from disposable migrated data.
tests/market_fixture.sql refuses any other database name. tests/market_checks.sql
runs rollback-only checks. The HTTP test exercises all eight public routes.

The internal grocery.compare_packs(ingredient_uuid, quantity, unit_uuid)
function lists single-offer purchase alternatives sorted by exact cost.
For 750 g the synthetic offers require two 500 g packs at 425 fils each
or one 1 kg pack at 780 fils. The latter is cheaper by 70 fils. A cheaper
out-of-stock listing is excluded. Tests include a one-millionth shortfall.
The function does not mix offers, compute shopping fees or solve a full basket.
