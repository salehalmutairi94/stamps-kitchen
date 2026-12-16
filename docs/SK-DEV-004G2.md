# SK-DEV-004G2 | Registered household repository

This increment adds sk-households to the Rust workspace. It uses the existing G1 migration and exposes no HTTP routes. Keep the extracted bundle outside the checkout. Run install.py at the repository root on feat/households at f4e7aa6, then repeat with --apply. Use cargo check -p sk-households to generate the lockfile change.

## Repository contract

- Pass a mutable PostgreSQL connection and the opaque access token from the registered session guard. No operation accepts a caller ID. The repository resolves the token and rechecks eligibility after locking the account and session in that order. SQL errors map to Database.
- create inserts a household and OWNER membership in one transaction. KWD, Asia/Kuwait and revision 1 come from G1. Names retain internal spaces and Unicode, trim surrounding whitespace and reject control characters and blank input.
- get and list use the active membership view scoped to the authenticated account. Missing households and non-members produce NotFound on individual reads. Pagination uses ascending UUID order and an exclusive boundary, with limits from 1 to 100. The continuation is an internal value.
- rename locks the household, then checks membership and owner identity before comparing the revision. The G1 trigger increments the revision. A stale owner write returns StaleRevision. An active non-owner receives Forbidden.
- Each operation commits or rolls back explicitly. Inside a caller transaction SQLx uses a savepoint. The caller remains responsible for committing the outer transaction, including deferred constraint checks. Use the default READ COMMITTED isolation.
- G3 must handle HTTP validation, body limits, idempotency for creation, resource-specific validators and cursor encoding. Do not retry create after an ambiguous commit without an idempotency record. Membership changes, invitations, transfers and diner profiles are separate increments.

## Verification

Run formatting, locked Clippy and locked tests for the workspace. The ordinary test run skips household_repository. Run tests/ci_integration.sh with the existing disposable PostgreSQL 18 setup. Its new step creates a uniquely named database, installs the account and household migrations, and uses real login sessions. It exercises a failed membership write, Arabic names, pagination, cross-household isolation, non-owner roles, removal, concurrent renames, account eligibility and logout. It closes connections and drops its own database. The CI role needs database creation privileges. Never direct the test URL to development or production.
