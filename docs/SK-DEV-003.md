# SK-DEV-003 — Measurements and nutrition

Implementation guide for Stamps Kitchen at `eacf510` on 16 December 2026.
Local verification passed. Hosted CI and merge remain pending. This guide records
observed behavior and leaves the approved product scope and API specification unchanged.

## What clients can use

| Method and path | Behavior at this revision |
| --- | --- |
| GET `/api/v1/nutrients` | Lists active nutrient definitions with active canonical units. No ingredient amounts are returned. |
| POST `/api/v1/units/convert` | Converts an ingredient quantity using a standard physical conversion or an eligible directed rule. JSON body limit is 4,096 bytes. |
| POST `/api/v1/nutrition/calculate` | Always returns HTTP 503 with `SERVICE_UNAVAILABLE`. The handler skips token inspection, body parsing, database access and calculation. |

The two active handlers set a five-second timeout on database work.
See [the HTTP handlers](../apps/api/src/measurements.rs) and
[the conversion request type](../crates/sk-conversions/src/lib.rs) for the wire definitions.
See [HTTP smoke tests](../tests/measurements_smoke.py) for executable requests.

### Nutrient pagination

With the local API running, try a small first page.

```sh
curl -i 'http://127.0.0.1:8080/api/v1/nutrients?limit=2&q=vitamin'
```

Read `items` and `next_cursor` inside the success payload. Each item contains
`id`, `code` and a localized `name`. Results are ordered by code. Pass the returned
cursor as `cursor` with the same trimmed query and language. Stop at a null cursor.
Start a fresh page when the query or language changes.

- `limit` defaults to 20 and accepts 1 through 100.
- `q` matches a literal case-insensitive substring of the code or either language's name.
  After trimming, the maximum is 256 UTF-8 bytes. Control characters are rejected.
- Cursors are unsigned, URL-safe positions, limited to 2,048 bytes. They grant no access.
  Invalid cursors and unknown query fields return 422.

| HTTP status | Problem code | Client action |
| --- | --- | --- |
| 400 | INVALID_INPUT | Check JSON syntax. |
| 404 | RESOURCE_NOT_FOUND | Refresh ingredient and unit identifiers. |
| 413 | PAYLOAD_TOO_LARGE | Reduce the conversion body size. |
| 415 | UNSUPPORTED_MEDIA_TYPE | Send application/json. |
| 422 | INVALID_INPUT | Check fields, quantity, bounds and pagination. |
| 422 | INCOMPATIBLE_UNIT | Choose a physical unit appropriate for the measurement. |
| 422 | CONVERSION_UNAVAILABLE | Request a supported pair or obtain a reviewed ingredient rule. |
| 503 | SERVICE_UNAVAILABLE | For lookup and conversion, check service health. Keep calculation disabled in clients until authentication and the adapter ship. |

## How a calculation works

1. [sk-measurements](../crates/sk-measurements/src/lib.rs) handles bounded decimal
   quantities. The storage design uses numeric(18,6). Preserve exact arithmetic
   through intermediate steps and round half up at the output boundary.
   Zero quantity is valid. Factors must be positive. Reject overflow.
2. [sk-conversions](../crates/sk-conversions/src/lib.rs) resolves physical units.
   For example, 0.25 kg converts to 250 g. Energy units cannot describe ingredient
   quantities. Crossing dimensions requires the selected rule for that ingredient
   variant and exact source and destination units, even for zero. Never infer an
   inverse, chain rules, equate millilitres with grams or substitute cooked for raw.
   The estimate flag describes the source. Decimal rounding does not set it.
3. [sk-nutrition-service](../crates/sk-nutrition-service/src/lib.rs) resolves
   eligible profile revisions and values through SQLx. Keep a consistent view
   during concurrent revisions. The database can represent more bases than the
   service supports. Reject unsupported bases instead of guessing a conversion.
4. [sk-nutrition](../crates/sk-nutrition/src/lib.rs) scales amounts by edible
   quantity relative to the profile basis and accumulates before rounding.
   For example, 50 g edible banana at 89 kcal per 100 g contributes 44.5 kcal.
   Two equal servings receive 22.25 kcal each from that ingredient.

A recorded zero contributes a known zero. A missing row or UNKNOWN amount
contributes no known value. Preserve a known subtotal as PARTIAL when coverage
is incomplete. If all contributions are unknown, return UNKNOWN. A stored
PARTIAL value cannot make a total COMPLETE. Coverage describes data availability.

## Storage and pilot provenance

[SK-DBD-002](SK-DBD-002.md) describes the schema increment before data import.
The nutrition foundation migration seeds definitions. The separate
[pilot procedure](../data/nutrition/usda-sr-legacy-2018-04/pilot/README.md)
documents acquisition, local checksums, selection and the explicit apply option.

The eligible views filter selected versions by active ingredients and units,
verified terms, storage and reuse permissions, and retention. Revoking reuse
hides affected records. Expiry alone does not delete stored rows. Check nutrient
definitions and their canonical units separately. Keep source review and
per-value evidence with each import.

The April 2018 USDA SR Legacy pilot uses 100 g edible portions for raw banana,
raw carrot, cumin seed, raw whole chicken egg and dry lentils. These are generic
references. They do not establish the composition of local branded products.

| Reconciliation | Count |
| --- | ---: |
| Reviewed pairs across five ingredients and 35 candidate definitions | 175 |
| Excluded alternate sugar rows | 5 |
| Stored pairs across 34 canonical definitions | 170 |
| Known values, including 17 recorded zeros | 158 |
| Unknown values, including 7 missing and 5 withheld K1 mappings | 12 |

Keep the review CSV alongside the SQL. The database lacks the CSV's per-value
derivation details. Do not infer laboratory measurement from a zero or a
derivation ID. The pilot contains no directed cross-dimensional factors.
Of 26 technical ingredients, 21 remain outside the pilot.

## Reproduce local verification

Run from the repository root with Rust, rustfmt, Clippy, Docker, Python 3 and
SQLx CLI 0.8.6 available. These commands use the existing local PostgreSQL 18
container named `sk-postgres` to identify the image.

```sh
cargo fmt --all -- --check &&
cargo check --workspace --locked &&
cargo clippy --workspace --all-targets --locked -- -D warnings &&
cargo test --workspace --locked
```

```sh
(cd data/nutrition/usda-sr-legacy-2018-04/pilot && shasum -a 256 -c SHA256.txt)
```

For the isolated run, free local ports 5434 and 8080 first. If the earlier
validation container owns 5434, stop only `sk-postgres-003g` and restart it
afterward. Leave the primary database on 5433 running.

```sh
SK_RUN_CI_INTEGRATION=1 SK_CI_DB_PORT=5434 SK_CI_IMAGE="$(docker inspect --format '{{.Image}}' sk-postgres)" bash tests/ci_integration.sh
```

The [integration script](../tests/ci_integration.sh) uses a disposable database.
Keep these checks in order.

1. Apply the four migrations. Run catalogue and nutrition SQL integrity checks
   before import. The nutrition check expects empty source, profile, value and
   conversion tables.
2. Dry-run the pilot, apply it locally, then repeat in rollback mode. The repeat
   should insert zero rows. Expect 113 item types, 26 ingredients, nine units,
   34 nutrients, one source, five eligible profiles, 170 values and zero factors.
   Never apply this fixture to a shared or production database.
3. Run nutrition and conversion database tests. Run revision and source
   eligibility tests on the isolated clone.
4. Check API health, readiness, catalogue, pagination, localization, conversion
   failures and the disabled calculation endpoint. Confirm temporary resources
   are cleaned up.

The recorded run passed 40 regular Rust tests and three separately invoked
database tests. Those three appear as ignored in the default suite.
The final integration marker is `ALL 003G.2 INTEGRATION CHECKS PASSED`.

## Review before merge

The [workflow](../.github/workflows/ci.yml) runs on pull requests and pushes
to main and feat/** branches. The rust job checks formatting, Clippy and tests.
The integration job uses port 5433 on its own runner. Verify both jobs on the
commit proposed for merge. A local run cannot establish hosted runner results.

Before production use, track session authentication and the calculation adapter,
rate limits, OpenAPI conformance, remaining profile coverage, verified ingredient
factors, durable per-value provenance, retention deletion, audit history and
least-privilege database access. Keep earlier migrations intact. Consult the
storage design before any development rollback.
