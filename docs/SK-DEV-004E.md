# SK-DEV-004E | Registered session lifecycle

This development increment targets feat/account-sessions at 040f7c7. It keeps the loopback, debug and SK_DEV_AUTH=1 checks from 004D. No database migration, lockfile or configuration change is necessary. Guest sessions, production hardening, verification delivery and the provisional registration contract remain separate.

## HTTP behavior

| POST under /api/v1/auth | Required input | Success |
| --- | --- | --- |
| /refresh | JSON containing only refresh_token | 200 with a new access token, refresh token, Bearer token type and expires_in in seconds |
| /logout | Authorization header with one Bearer access token | 204 with an empty body |
| /logout-all | Same header | 204 with an empty body |

The caller cannot choose an account ID or expiration. Invalid, expired or revoked credentials return 401. Invalid JSON or fields use the existing problem format. Rate limits return 429 and Retry-After. Refresh uses a per-IP sliding window of 60 requests per minute. Both logout routes share limits of 60 per minute per peer and per authenticated account. These counters are process-local and reset on restart.

## Transaction and client rules

- Lock the account and then the session. Re-read the refresh record after the lock wait under PostgreSQL READ COMMITTED. Consume the old refresh token, delete prior access digests and insert the new pair in a single transaction. Preserve the original session expiration. Access lifetime is at most 900 seconds, rounded down near expiry. A session with less than one second remaining cannot renew.
- A consumed refresh credential causes committed revocation of that one session before the error response. Retain consumed digests until the session can no longer be used. A future cleanup job must respect this. See [RFC 9700, section 4.14](https://www.rfc-editor.org/rfc/rfc9700.html#section-4.14).
- The mobile client should run only one refresh per session at a time. Share the result across waiting requests and replace both tokens together in secure storage. A duplicate request, including an automatic retry after a lost response, can invalidate the new pair. Require login again after an ambiguous refresh with no recoverable result. Never log credentials.
- Logout checks the access token again under lock. Logout-all revokes the registered account's existing sessions. It does not block future logins. Both routes reject an already invalidated access token.
- The integration scenario isolates synthetic accounts in a random disposable database. It verifies two overlapping refreshes by observing both blocked transactions before releasing a test-only row lock. It checks replay revocation, expiration, cross-account isolation, two-device logout-all and rollback after a forced insert error. No email is sent.

## Verification on macOS

Extract outside the repository, then run from the project root. Stop on the first failure. Leave SK_DEV_AUTH unset for automated verification.

```bash
python3 ~/Downloads/SK-DEV-004E/install.py
python3 ~/Downloads/SK-DEV-004E/install.py --apply
git status --short -uall
git diff --check
bash -n tests/ci_integration.sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
SK_RUN_CI_INTEGRATION=1 SK_CI_IMAGE="$(docker inspect --format '{{.Image}}' sk-postgres)" bash tests/ci_integration.sh
```

The integration script needs free ports 5434 and 8080 on the Mac. Confirm session_lifecycle actually ran and passed. Never direct the ignored test at a development or shared database. The existing integration runner supplies the disposable URL. The development database stays on port 5433.
