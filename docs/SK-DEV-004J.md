# SK-DEV-004J · Account security

This patch targets merge 0da55fa and uses the 13 existing migrations.
All four routes run under the existing registered profile guard in the
local development API. Every request requires a bearer access token.

| Route | JSON input | Behavior |
| --- | --- | --- |
| GET /api/v1/me/sessions | None | Current session first, up to 100 active sessions and a truncated flag. Times are Unix seconds. |
| POST /api/v1/me/sessions/revoke | session_id | 204 even for missing or foreign IDs. Only the caller's session can be revoked. |
| POST /api/v1/me/password | current_password, new_password | 204 and sign in again on all devices. |
| POST /api/v1/me/deactivate | current_password, confirm_deactivation set to true | 204 and sign out everywhere. Owners receive 409 TRANSFER_OWNERSHIP_FIRST. |

Password changes reject reuse and follow the existing reset length and
content rules. Current password checks share the login account limit.
Hashing occurs outside the transaction. Each operation locks the account
and rechecks the access credential. Sensitive changes also recheck the
verified password record. Existing triggers invalidate pending reset tokens.

Deactivation retains the account, email and household records. It does not
delete data or provide self-service reactivation. No live account needs to
be deactivated to validate this package. The existing disposable email_journey
executes the new session isolation, reauthentication, ownership, pending
reset invalidation and deactivation checks.

Run validate.sh from the extracted package outside the repository. It
checks the merge, creates the feature branch, applies changes and tests
against disposable PostgreSQL. After a local fix use validate.sh --resume.
Review the eight changed paths before committing. No migration is required.
