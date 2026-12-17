# Stamps Kitchen · Local identity API quick reference

Paths below start at /api/v1. Send JSON bodies for input fields. Use
Authorization with the Bearer scheme for protected routes. The operator
credential is separate from a user's access token. Keep it off mobile
clients. This reference covers account identity and excludes household APIs.

| Method and path | Credential | Request fields | Success |
| --- | --- | --- | --- |
| POST /auth/register | None | email, password, display_name, locale, terms_version | 202 accepted |
| POST /auth/email/resend | None | email | 202 accepted |
| POST /auth/email/verify | None | token | 204, sign in separately |
| POST /auth/login | None | email, password | 200 token pair |
| POST /auth/refresh | Refresh token in body | refresh_token | 200 rotated pair |
| POST /auth/logout | Access | No fields | 204 |
| POST /auth/logout-all | Access | No fields | 204 |
| POST /auth/password/forgot | None | email | 202 accepted |
| POST /auth/password/reset | None | token, new_password | 204, sign in again |
| GET /me | Access | None | 200 profile |
| GET /me/sessions | Access | None | 200 sessions and truncated |
| POST /me/sessions/revoke | Access | session_id | 204 including absent or foreign IDs |
| POST /me/password | Access | current_password, new_password | 204, all sessions revoked |
| POST /me/deactivate | Access | current_password, confirm_deactivation set to true | 204, account retained |
| POST /dev/email-verifications/pickup | Operator | email | 200 single pickup |
| POST /dev/password-resets/pickup | Operator | email | 200 single pickup |

## Client behavior

- Registration accepts ar-KW or en and the development terms version dev-v1.
  A 202 response does not establish account existence or message delivery.
- Verification expires after 30 minutes and reset after 15 minutes. Request
  a replacement when a message expires. Only synthetic .invalid mailboxes
  are supported for local delivery.
- Token pairs include access_token, refresh_token, token_type and expires_in.
  Serialize refresh calls. Replace the pair together. Reuse of a consumed
  refresh credential can revoke the session. Clear local credentials on logout.
- Session entries expose session_id, current, created_at_unix and
  expires_at_unix. The current session comes first. At most 100 are shown.
- Treat 401 as authentication failure. A 404 on pickup means no message is
  available or the development route is disabled. On 409 with
  TRANSFER_OWNERSHIP_FIRST, transfer all owned households before retrying.
  Check fields or expired credentials on 422. Respect Retry-After on 429.
  Keep request IDs for support. Never attach passwords or tokens to logs.
