# SK-DEV-004F | Registered session middleware

Target feat/account-sessions at 508d63b. This preview retains the debug, numeric loopback and SK_DEV_AUTH=1 requirements. It makes no changes to migrations, dependencies, email verification, registration responses, public catalogue endpoints or nutrition calculation access.

## Route contract

GET /api/v1/me returns only id, display_name, email, locale and email_verified for the active registered account. The response includes a weak ETag derived from the profile fields, X-Request-ID and Cache-Control no-store. No conditional GET or profile editing is implemented. Each read is limited to 60 requests per minute per peer and per account with counters separate from logout. Limiters are in memory on one process.

POST /api/v1/auth/logout and POST /api/v1/auth/logout-all use the same authentication layer. The repository rechecks the access credential under transaction locks before revoking sessions. Registration, login and refresh remain outside that layer. Refresh still validates its own refresh credential. Household membership and role checks are future authorization work.

The middleware validates a single bearer access credential, reads the live session view, releases its pool checkout and passes typed request state downstream. It removes the Authorization header. Never log the original headers, tokens, profile or request extensions. The profile query binds the live credential and both identifiers again. Client-supplied IDs never choose the profile. Missing or invalid credentials return 401 with WWW-Authenticate Bearer, exhausted budgets return 429, and database unavailability returns 503. A 403 policy is reserved for future resource authorization.

## Verification

Extract outside the checkout. Use Python 3.11 or newer from the clean repository root. Check each command and stop on failure.

```bash
python3 ~/Downloads/SK-DEV-004F/install.py
python3 ~/Downloads/SK-DEV-004F/install.py --apply
git status --short -uall
git diff --check
git --no-pager diff -- apps/api/src/main.rs tests/ci_integration.sh
bash -n tests/ci_integration.sh
cargo fmt --all -- --check
cargo check --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
SK_RUN_CI_INTEGRATION=1 SK_CI_IMAGE="$(docker inspect --format '{{.Image}}' sk-postgres)" bash tests/ci_integration.sh
```

Keep the development flag unset for automated tests. The ignored protected_profile scenario uses the integration runner's disposable PostgreSQL server and a randomly named test database with synthetic accounts. It simulates verification, checks account isolation, changes the profile, rotates tokens, revokes a session and tests expired, disabled and unverified access. Never direct this test at a development or shared database. Keep ports 5434 and 8080 available for local integration. Confirm protected_profile appears as passed, not filtered out.
