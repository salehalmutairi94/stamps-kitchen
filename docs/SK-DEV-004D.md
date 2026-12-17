# SK-DEV-004D | Local registration and login preview

This development build adds two Axum handlers. Activation requires a debug build, a numeric loopback bind address and SK_DEV_AUTH=1. Normal startup leaves them disabled. Keep the service local and use only synthetic accounts. No migration or email delivery is included.

## Proposed change to SK-API-001 v1.1

The draft specifies 201 Tokens for registration. This preview uses 202 with {"status":"accepted"} for both new and duplicate submissions. No session or household is created. Email delivery and verification endpoints are pending. The CI test verifies its own synthetic fixture inside a disposable database. There is no runtime verification bypass. Review the proposed contract before releasing or wiring up clients.

POST /api/v1/auth/register takes email, password, display_name, locale (ar-KW or en) and terms_version (dev-v1). Send terms_version only after explicit acceptance. The server trims the name, accepts a limited ASCII email subset and normalizes email case. Passwords retain their original UTF-8 bytes. Registration requires at least 15 characters and at most 1024 bytes. Add a compromised-password blocklist and review normalization before production.

POST /api/v1/auth/login takes email and password. A verified, active registered account receives 200 with token_type Bearer, access_token, refresh_token and expires_in 900. Session lifetime is seven days for development. Refresh rotation is pending. Unknown, disabled, unverified and incorrect credentials return the same 401 response apart from request IDs. This does not guarantee equal response times.

The local limiter allows 60 registration requests per minute per peer and five login attempts per 15 minutes independently per peer and normalized email, including successes. It uses bounded process memory and resets on restart. Do not deploy it as a distributed limiter. Review trusted proxy configuration, abuse controls, production terms, expiry policy, email verification, TLS and credential logging before release.

## Verification

From the clean feat/account-sessions checkout at a1f97d9, use Python 3.11+ and extract outside the checkout. Check each result before continuing.

```bash
python3 ~/Downloads/SK-DEV-004D/install.py
python3 ~/Downloads/SK-DEV-004D/install.py --apply
cargo check -p sk-api
git --no-pager diff -- apps/api/Cargo.toml apps/api/src/main.rs Cargo.lock tests/ci_integration.sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
bash -n tests/ci_integration.sh
SK_RUN_CI_INTEGRATION=1 SK_CI_IMAGE="$(docker inspect --format '{{.Image}}' sk-postgres)" bash tests/ci_integration.sh
git status --short -uall
```

The ignored auth_http_flow test uses the existing integration script. It creates a randomly named database on the disposable server, applies only the identity migration and drops that database on success. It requires database creation permissions. Never point SK_AUTH_TEST_URL at a development or shared server. Leave the normal pilot and .env settings unchanged. To run the preview locally use SK_DEV_AUTH=1 APP_HOST=127.0.0.1 cargo run -p sk-api --locked. Do not share tokens or passwords in logs.
