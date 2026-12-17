# SK-DEV-004G6 · Household ownership transfer

The guarded development router accepts POST /api/v1/households/{id}/ownership-transfer.
Use a registered access token, an Idempotency-Key of 16–128 visible ASCII bytes
excluding commas and a JSON body containing only new_owner_user_id (UUID string).
The current owner must select a different verified, enabled registered member.
The development policy keeps the former owner as VIEWER. There is no role override.
A 200 response describes the household from the caller's perspective with a fresh ETag.

The transaction locks caller credentials, serializes the caller's transfer requests,
checks target eligibility, locks the household and memberships and rechecks authorization.
Demotion precedes promotion to respect the partial unique index. The deferred foreign
key validates the new pointer at commit. The existing trigger revokes open invitations.
The request digest and role changes commit together. No raw key is stored.

For 24 hours, identical retries return the current caller view if the original
membership lifetime and promoted owner revision still match. A changed target or
household conflicts. A superseded transfer returns 409 and cannot repeat the write.
A removed caller loses visibility. Expired keys are cleaned on that caller's next
successful transfer. After expiry a request is evaluated anew against current ownership.
The down migration refuses to discard live keys.

Use the existing disposable PostgreSQL 18 integration script for the ignored HTTP test.
It checks authorization, rollback, invitation revocation, cross-household isolation,
competing writes, concurrent retries and a later transfer back. Keep the development
guard enabled only for local testing. No dependency changes are required.
