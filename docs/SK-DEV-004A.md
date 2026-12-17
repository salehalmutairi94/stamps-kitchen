# Stamps Kitchen • SK-DEV-004A

## 1. Start from the merged project

The recorded baseline is main at 1ed7e3c. The earlier 003E work already contains the SR Legacy pilot and SQLx repository. No repeat import into your working database is needed. The nutrition integrity script expects an empty pre-import database. Run it only through the isolated suite below.

Extract this package outside the repository. From a clean checkout at the recorded merge, create a feature branch. The first installer command reads the four migration files, checks the service and disabled route, checks the CI script and asks Git to validate a patch in memory. Stop on any mismatch. Review the foundation schema names printed by the installer. This revision uses the identity schema created in the foundation migration.

```bash
cd ~/Developer/stamps-kitchen
git status --short --branch
git log -1 --oneline
git switch feat/account-sessions
python3 ~/Downloads/SK-DEV-004A-v2/install.py
```

## 2. Review the changes

```bash
python3 ~/Downloads/SK-DEV-004A-v2/install.py --apply
git status --short
git diff -- tests/ci_integration.sh
cat migrations/20261216060000_account_sessions.up.sql
cat migrations/20261216060000_account_sessions.down.sql
```

Only five new files and one existing CI script change. No installed migration is edited. No account endpoint is enabled. Nothing is staged. The installer never runs database commands.

## 3. Understand the data model

| Object in identity | Responsibility |
| --- | --- |
| accounts | Guest or registered identity, locale, terms and verification. Email uniqueness uses PostgreSQL lower and trim. No provider-specific rewriting. |
| passwords | One Argon2id PHC string per registered account. SQL checks only the prefix. Rust must parse and verify the full string. |
| sessions | Each login has its own absolute expiry and revocation time. Revoke all sessions when disabling an account so reactivation cannot restore old credentials. |
| tokens | Only 32-byte digests. One unconsumed refresh token per registered session. Guests get access only. |
| v_valid_access | Internal access lookup checks account, session, purpose and both expirations. It excludes unverified registered accounts. A guest still needs explicit permission for every operation. |

The case-insensitive email policy, opaque credentials and verification rule are proposals. The SQL view does not enforce household permissions. The future service must use a restricted runtime role, bind a digest computed server-side, and never accept the digest itself from a client. No production grants or secrets are included.

## 4. Run on disposable PostgreSQL 18

Start Docker Desktop. Leave the primary database on 5433 alone. The existing script needs ports 5434 and 8080 free. If a validation container or development server occupies one, stop only that known process and restart it after testing. Keep the existing environment file unchanged.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
SK_RUN_CI_INTEGRATION=1 SK_CI_IMAGE="$(docker inspect --format '{{.Image}}' sk-postgres)" bash tests/ci_integration.sh
```

The suite creates its own database, applies migrations, runs account fixtures inside a transaction and rolls them back. When 004A is latest it executes the down SQL inside a second transaction, checks that the five objects are gone and identity still exists, rolls back and repeats the account tests. The original catalogue and nutrition tests follow. After the pilot import, a read-only comparison checks all 170 expected entries against the database in both directions. It includes preparation, eligible source, version, reference ID, revision, 100 g edible basis, canonical unit, nutrient, amount and coverage. This snapshot is tied to the 003E pilot. Update it deliberately when expanding the pilot. It checks consistency with the reviewed file, not accuracy against a newly downloaded USDA release.

Success requires every command to exit zero, including the existing reliability and HTTP tests. Keep POST /api/v1/nutrition/calculate returning 503. Do not use sqlx migrate revert on the primary database. No need to migrate the development database for this review.

## 5. Review before committing

```bash
git add migrations/20261216060000_account_sessions.{up,down}.sql tests/account_integrity.sql tests/pilot_snapshot.sql tests/ci_integration.sh docs/SK-DEV-004A.md
git diff --cached --check
git diff --cached --stat
```

## 6. Next Rust work

Implement password hashing off the async worker pool, bounded concurrency, rate limits, secure token generation and SQLx session handling. Refresh must serialize on the session, check account and expiry, consume once and rotate in one transaction. On replay, commit family revocation before returning an error. Test competing refreshes. Add one-time verification and recovery separately. Do not log secrets.

Add households and role authorization before issuing guest sessions. OpenAPI v1.1 requires a household ID. Convert a guest by creating a separate registered principal, transferring membership and revoking guest credentials atomically. Preserve the household. Gate permanent access on verification. Later add members, allergies, preferences and equipment. Adapt the existing nutrition service only after session enforcement. Its internal nutrient codes and source details differ from the public contract.

Security references

- https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html
- https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html
- https://fdc.nal.usda.gov/data-documentation/
