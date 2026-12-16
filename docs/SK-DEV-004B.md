# SK-DEV-004B | Authentication primitives

Start on feat/account-sessions at 4f0333c. Extract outside the checkout. Python 3.11+ reads TOML. This change adds a workspace member and leaves the API, SQL, CI and existing members alone.

```bash
cd ~/Developer/stamps-kitchen
python3 ~/Downloads/SK-DEV-004B/install.py
python3 ~/Downloads/SK-DEV-004B/install.py --apply
cargo check -p sk-auth
git diff -- Cargo.toml Cargo.lock
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
git status --short -uall
```

Stop on error. Cargo resolves new dependencies during the first check. Review and commit the resulting root Cargo.lock together with the crate. Preserve existing locked versions where possible. No database operation is required. Run the existing disposable integration suite before merging.

## Contract for the next service

- Pass owned UTF-8 strings to Password::new. Preserve exact bytes. The 1–1024 byte input bound controls resources only. Add user-facing length and compromised-password policy at registration. Bound HTTP bodies before allocation.
- Await hash_password under Tokio. Bind PasswordRecord::for_storage() to identity.passwords.password_phc. The v1 profile uses Argon2id v19, 19 MiB, two passes, one lane, a random 16-byte salt and a 32-byte result. Benchmark in release mode on the deployment host. Support prior records explicitly before changing this profile.
- Load via PasswordRecord::from_storage and await verify_password. Only Ok(true) authenticates. Reject unsupported parameters before hashing. Treat missing accounts and mismatches uniformly with comparable work. Apply service rate limits before hashing. Two global slots limit concurrent jobs to about 38 MiB of Argon2 working memory plus overhead per process. Busy means backpressure. No unbounded retries.
- Issue Token::issue(Purpose::Access) or Purpose::Refresh. Deliver expose_for_delivery() only over a protected channel. Bind digest().for_storage() as 32 bytes to identity.tokens.digest and purpose().database_value() as purpose. SHA-256 covers the entire case-sensitive wire string, including ska1_ or skr1_ and 43 unpadded base64url characters encoding 32 random bytes.
- Token::parse checks format only. Compute the digest server-side. Never accept a digest from a client. Check live account and session state, expiry, token purpose and permissions in the repository. Rotate refresh credentials transactionally and revoke on replay. Guests cannot refresh. Keep nutrition calculations disabled until authorization is implemented.
- Debug formatting is redacted. Zeroizing protects owned buffers on drop. It cannot erase copies in request buffers, drivers or logs. Never log secrets, hashes, Authorization headers or request bodies.

## Reference material

- [OWASP password storage](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)
- [OWASP session management](https://cheatsheetseries.owasp.org/cheatsheets/Session_Management_Cheat_Sheet.html)
- [RustCrypto Argon2](https://docs.rs/argon2/0.5.3/argon2/)
