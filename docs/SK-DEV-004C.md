# SK-DEV-004C | Account and session repository

The sk-identity crate uses SQLx 0.8.6, UUID values and the existing identity schema. No migration, HTTP endpoint or default expiration policy changes. The installer checks commit 7545cd6, source fingerprints, the workspace and the integration script before applying a Git patch.

## Local verification

Extract outside the checkout. Run from the repository root on feat/account-sessions. Check each result before continuing.

```bash
python3 ~/Downloads/SK-DEV-004C/install.py
python3 ~/Downloads/SK-DEV-004C/install.py --apply
cargo check -p sk-identity
git --no-pager diff -- Cargo.toml Cargo.lock tests/ci_integration.sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
bash -n tests/ci_integration.sh
SK_RUN_CI_INTEGRATION=1 SK_CI_IMAGE="$(docker inspect --format '{{.Image}}' sk-postgres)" bash tests/ci_integration.sh
git status --short -uall
```

The existing CI runner supplies the disposable database URL. Keep ports 5434 and 8080 free locally. The new test is ignored by the regular workspace command and runs separately after migration in CI. It needs the disposable database owner because it installs temporary failure constraints inside rolled-back savepoints. Never point the test at a shared or development database. It requires empty accounts, checks rollback on second-write failures and verifies that fixtures disappear.

## Contract for SK-DEV-004D

1. Validate registration, explicit terms acceptance and password policy before creating a PasswordRecord. The registration transaction inserts an unverified registered account and a password. A duplicate address produces an internal DuplicateEmail result. Avoid exposing account existence to clients.
2. Apply rate limits first. Use candidate with a short connection checkout, then release the connection before Candidate::verify. Run comparable dummy hashing on missing accounts and use a generic external response. Never log request bodies, PHCs or tokens.
3. Consume Verified immediately. Reacquire a connection and pass trusted access and session lifetimes in seconds to open_session. The repository rechecks verification, disabled status and the stored hash under row locks. Password changes and disablement must lock the account first and revoke existing sessions in the same transaction. Return tokens only after the outermost transaction commits.
4. Parse access credentials with sk-auth. Resolve uses identity.v_valid_access for registered principals only. Authorize the requested household separately. For logout, derive account ownership from the authenticated principal. Revoke returns false for absent, foreign or previously revoked sessions.
5. The repository does not implement email verification delivery, password reset, guest creation, refresh rotation, replay handling or HTTP routes. Keep nutrition protected. Session rotation must check live state independently of access-token resolution. Authentication and verification policy remain service responsibilities.

The single database scenario exercises sequential state changes between verification and session creation. It does not simulate concurrent clients or establish throughput.
