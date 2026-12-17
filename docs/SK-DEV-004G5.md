# SK-DEV-004G5 | Household invitations

This development increment targets feat/households at cece491. Run the installer from the repository root. The installer edits source files only. Run cargo check -p sk-auth once to update Cargo.lock. The direct hmac dependency uses version 0.12.1. Run locked checks and tests/ci_integration.sh before backing up development and applying migration 20261217011000.

## Contract

Use the existing development guard with a loopback debug build, SK_DEV_AUTH=1, and a verified registered session. The G3 body limit, request IDs, no-store responses and household rate limits apply. Issue and accept each require one Idempotency-Key of 16 to 128 visible ASCII characters excluding commas. Use a fresh random UUID per intent, retaining it for retries.

| Method and path | Caller | Body | Success |
|---|---|---|---|
| POST /api/v1/households/{household_id}/invitations | Current owner | {"email":"join@example.invalid","role":"COOK"} | 201 with id, expires_at and Location |
| POST /api/v1/dev/household-invitations/{id}/token | Verified matching recipient | Empty | 200 with token |
| POST /api/v1/household-invitations/accept | Verified matching recipient | {"token":"<invitation token>"} | 200 with the household summary |

The owner shares the invitation ID with the intended tester. Pickup is a local development substitute for email. No message is sent. Never paste actual credentials into logs, chat or Git. The owner response contains no token. The local adapter derives an invitation token from a random per-router HMAC key and the invitation UUID. PostgreSQL stores a SHA-256 digest only. The ski1_ format is distinct from access and refresh credentials.

Restarting the API loses the local pickup key. A recipient who already retrieved the token may still accept it during its lifetime. If pickup is unavailable, the owner can reissue using a new key. This revokes the earlier pending invitation. Production delivery, key management and scheduled cleanup remain future work.

## Rules and decisions

- Default invitation validity is 24 hours. The API accepts EDITOR, SHOPPER, COOK and VIEWER. The server determines the issuer and recipient IDs. It rejects invitations to existing members. Email normalization follows registration.
- An issuance retry with the same key and normalized payload returns the original ID and expiry. A changed payload returns 409. Retrying a superseded issuance never reopens it. A fresh key for the same household and email replaces any open invitation.
- Accept locks the household before the invitation. The G1 trigger creates the membership. A failed retry-record insert rolls the whole transaction back. Only one distinct acceptance succeeds. A matching successful retry returns the current household representation while the same membership exists. Removal invalidates the retry. Wrong recipient, expired, revoked or consumed tokens give 404 for a new acceptance. Malformed tokens give 422.
- The new household.invitation_keys table scopes retry keys by account and operation. Successful operations remove expired retry records for that account after 24 hours. Inactive accounts may retain older records. The down migration refuses to remove unexpired keys.
- The integration test uses three real test logins, simultaneous issue and accept requests, a short-lived fixture, a forced late failure and a disposable database. The CI script checks all four dependent down scripts in reverse order within a rolled-back transaction. Never direct the integration test URL to the development database.
