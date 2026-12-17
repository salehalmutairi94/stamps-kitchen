# SK-DEV-004G3 | Household HTTP API

Applies to feat/households at c4b02da. The installer modifies files only. Run cargo check -p sk-api to update Cargo.lock. Use tests/ci_integration.sh with the disposable PostgreSQL 18 instance. Back up the development database before running sqlx migrate run. Migration 20261216133000 adds household.creation_keys. Its down script refuses to remove live retry records. The CI rollback check runs inside a transaction on an empty disposable database.

## Development contract

The same development guard as /api/v1/me applies. Use a debug build bound to loopback with SK_DEV_AUTH=1 and a verified registered account. The existing 8192-byte JSON limit applies. The household routes share separate sliding windows of 60 requests per minute per IP and per account in the current process. These routes are disabled in release builds.

| Method | Path | Request and result |
|---|---|---|
| POST | /api/v1/households | Send one Idempotency-Key and a JSON name. Returns 201 with Location and ETag. |
| GET | /api/v1/households | Optional limit from 1 to 100, default 20. Pass next_cursor as cursor. |
| GET | /api/v1/households/{id} | A current member receives the summary and ETag. Missing and inaccessible households return 404. |
| PATCH | /api/v1/households/{id} | Owner sends one strong If-Match value from GET and a JSON name. Missing validator returns 428, stale returns 412. Wildcards and lists are unsupported. |

Example request body

```json
{"name":"بيتنا"}
```

Household summaries include only id, name, currency, timezone and the caller's role. The caller comes from the access token. Cursors encode the account and last UUID using unpadded URL-safe Base64. They are unsigned pagination positions. Every page independently filters active membership in PostgreSQL.

## Retry policy

Use a fresh random UUID per intended creation and reuse it for retries. The development key format accepts 16–128 visible ASCII characters excluding commas. A transaction lock serializes creation per account under READ COMMITTED. The database stores a SHA-256 key digest, creator, original trimmed name, household ID and creation time. The household, membership and retry row commit together.

For 24 hours, an identical trimmed name returns the original creation representation and initial tag, including after rename. Fetch the current household before editing. A different name returns 409. Replay checks current ownership. Expired records are deleted on that account's next successful creation or replay. Inactive accounts can retain expired rows until a separate cleanup job is implemented. The original response reconstruction assumes the G1 fixed currency, timezone and initial revision.

## Verification

The ignored household_http test creates a unique database, applies the three relevant migrations and exercises the Axum router using real registered sessions. It covers simultaneous creation, failure rollback, key expiry and separation, pagination, cross-account isolation, shopper access, name validation, stale updates, body limits, logout and rollback refusal. The integration script also tests the three down migrations in reverse order. Keep test URLs restricted to disposable databases.
