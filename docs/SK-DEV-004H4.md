# SK-DEV-004H4 | Local verification delivery

## Starting point

The H3 checkpoint is 5e758b0 on feat/email-verification. CI run 23 passed. Keep the branch. H1 stores 30-minute single-use challenges. H2 commits an account, challenge and delivery nonce together. H3 exposes verification, resend and operator-only local pickup. H4 adds migration 12 and a local worker. This package targets the existing identity schema. No new Rust dependencies, paid provider or outbound messages.

## Install from a clean checkout

Keep the extracted folder outside the repository. Run the following with Docker Desktop running and ports 5434 and 8080 available for the disposable suite. Leave the development database on 5433 running.

```bash
cd ~/Developer/stamps-kitchen
git status --short --branch
git log -1 --oneline
sqlx migrate info
python3 ~/Downloads/SK-DEV-004H4/install.py
python3 ~/Downloads/SK-DEV-004H4/install.py --apply
cargo fmt -p sk-api -p sk-auth -p sk-identity
git status --short
git diff --check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
SK_RUN_CI_INTEGRATION=1 SK_CI_IMAGE="$(docker inspect --format '{{.Image}}' sk-postgres)" bash tests/ci_integration.sh
```

Stop on an error. The installer checks the exact H3 commit, branch and edit anchors. It writes files only. Formatting is necessary before running CI. Check the resulting diff and untracked files. The CI script exercises migration rollback in its own disposable database. The extended email_journey runs on a separate test database and supplies its own keys. It should report one passed test including the queue checks. Never point the ignored tests at development. No provider variables are needed for CI.

## How the queue works

Each outstanding verification is its own job. H2 clears the old nonce when replacing the digest. H4 resets state when the nonce changes. The worker locks one due challenge with FOR UPDATE SKIP LOCKED, checks the expected digest and publishes a token-free bilingual template to the local mailbox inside one database transaction. A crash before commit rolls back the claim. A second worker skips the locked job. No network request occurs inside the transaction.

| State | Meaning |
| --- | --- |
| INACTIVE | No pending nonce, including after successful pickup |
| QUEUED | Waiting for its first attempt or retry |
| READY | Local template available, protected pickup can reconstruct the token |
| FAILED | Key mismatch or five unsuccessful provider attempts. Use resend after recovery |
| EXPIRED | No longer eligible for pickup |

Temporary provider failures delay the next attempt by 5, 10, 20 and 40 seconds, capped at expiry. A database failure rolls back and the loop pauses five seconds. Retries are per challenge. The operator pickup response stays token-only to preserve H3. No raw token enters the template. State changes when picked up and disappears on verification or invalidation. This is current job tracking, not a historical audit log. Existing pending jobs from H3 used a random key and may require resend.

## Development configuration

The debug loopback guard and SK_DEV_AUTH=1 remain mandatory. Set SK_DEV_MAILBOX_KEY to enable the worker and protected pickup. Configure SK_DEV_EMAIL_PROVIDER as local (default) or unavailable (deliberate failure injection). Other values fail closed. Only synthetic .invalid addresses are handled. No real address is contacted.

SK_DEV_DELIVERY_KEY is an optional independent 32-byte base64url secret without padding. Keep it stable across local restarts to reconstruct pending credentials. Without it, startup generates a temporary key as in H3. All instances sharing one database must use the same delivery key. Never share the mailbox key with a customer. Use a secret manager before any production use. Do not print keys or commit them.

## After disposable validation only

Before running a local API with H4, back up the local development database and check that sqlx migrate info shows only the intended pending migration on the same local database. The following uses a container-local connection so no shell DATABASE_URL secret is printed.

```bash
cd ~/Developer/stamps-kitchen
umask 077
mkdir -p "$HOME/stamps-kitchen-backups"
backup="$HOME/stamps-kitchen-backups/pre-H4-$(date +%Y%m%d-%H%M%S).dump"
docker compose exec -T postgres pg_dump -U sk_dev -d stamps_kitchen -Fc > "$backup" && docker compose exec -T postgres pg_restore -l < "$backup" > /dev/null && test -s "$backup"
sqlx migrate info
```

Only after backup success and confirming the SQLx connection is the development database, run sqlx migrate run and sqlx migrate info. Expect twelve installed migrations. Start the API in a private local shell if manual testing is desired.

```bash
export SK_DEV_AUTH=1
export SK_DEV_EMAIL_PROVIDER=local
export SK_DEV_MAILBOX_KEY="$(python3 -c 'import secrets;print(secrets.token_urlsafe(32))')"
export SK_DEV_DELIVERY_KEY="$(python3 -c 'import secrets;print(secrets.token_urlsafe(32))')"
APP_HOST=127.0.0.1 APP_PORT=8080 cargo run --locked -p sk-api
```

Reuse that shell and restart only the last command for a stable-key restart. Follow the H3 pickup flow. A 404 before READY is expected. Check state without selecting addresses, tokens, nonces or digests.

```bash
docker compose exec -T postgres psql -X -U sk_dev -d stamps_kitchen -c "SELECT mail_state, mail_attempts, count(*) FROM identity.email_verifications GROUP BY 1,2 ORDER BY 1,2"
```

## Boundaries

The simulated provider prepares Arabic and English plain-text templates. It does not deliver outside PostgreSQL. The tests exercise the worker tick and HTTP journey, not a real mail server or process restart. Before using a real provider, add provider idempotency and a lease with post-send reconciliation, key rotation and protected storage, shared rate limiting, monitoring, and bounce handling. Do not extend the locked local transaction to perform network I/O.
