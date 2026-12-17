# SK-DEV-004K · Identity review at 4ff921a

**Decision.** Continue local feature development after the K checks pass.
Keep public authentication disabled. No schema or runtime behavior changes
are introduced here. The review used the A–J source bundles and reported
integration results. It does not certify a deployed system.

## Findings and regression coverage

| Area | Existing behavior | Additional K acceptance check |
| --- | --- | --- |
| Session isolation | J revokes a second session before changing the password. | Keep both sessions active. Check both access credentials, the second refresh credential and the old password after change. |
| Session response | J checks for a missing digest on one row. | Both rows must have exactly four allowed fields and only one current session. |
| Deactivation | J checks disabled_at and session rows. | Wrong password leaves the pending reset and access intact. Correct confirmation removes the reset. Later login and refresh fail. |
| Enumeration | Recovery returns an acknowledgement for missing accounts. | The same address gets the same acknowledgement after deactivation without creating a job. Timing remains unmeasured. |
| Development boundary | Auth routes depend on debug mode, host and opt-in. | Check representative routes on IPv4, IPv6 and wildcard non-loopback bindings with the opt-in set in a separate test process. |

The disposable email_journey runs the new checks after J. It uses separate
routers for independent rate-limit windows. Existing tests cover verification,
recovery, refresh rotation, household ownership and cross-account isolation.
The new tests do not contact an external provider. To reproduce, run the
bundle's validate.sh. Use --resume only after installation. A passing run
requires the Rust suite and disposable PostgreSQL 18 integration suite.
Review the diff for three new files and three edits. No migration 14.

## Work remaining before public release

| Priority | Evidence and decision | Release acceptance |
| --- | --- | --- |
| Blocker | H4 and I use synthetic local pickup. Development auth is disabled for release. | Build a separate production configuration. Test that operator pickup is absent. Verify real delivery, retries, idempotency and key rotation with a test provider. |
| Blocker | Limits live in process memory. Recovery shares verification resend capacity. | Exercise quotas across two replicas and restarts. Measure timing for missing, disabled and eligible accounts and isolate unrelated quotas. |
| Blocker | J retains disabled users and reserves their email. Owners cannot deactivate before transfer. | Approve retention, deletion and restoration rules, including sole-owner households. Test the support procedure and prevent automatic restoration of old sessions. |
| Before launch | Fresh login and recovery depend on transport, client storage and operational controls outside these tests. | Verify TLS, secure device storage, secret redaction, change notifications, audit access and database restore on staging. |
| Before launch | Local tests use one database and no mail provider. | Test delivery failures, concurrent password change versus reset, ownership transfer versus disable, and rollback after interrupted writes. |

Reference material for the release review

- [OWASP Authentication Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html)
- [OWASP Forgot Password Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Forgot_Password_Cheat_Sheet.html)
