# SK-DEV-004H2 | Registration and email verification tokens

Apply on feat/email-verification at e0a0a9b. The installer edits files only.
Run locked workspace checks and the disposable integration script. Back up the
development database before applying 20261217034500_email_delivery. Keep H1 unchanged.

## Registration

In the local development router, a new registration commits the unverified account,
password record, 30-minute H1 challenge and local delivery marker together.
Failure to write the marker rolls back all four. A duplicate email leaves the
original account and challenge untouched. Both valid submissions keep the existing
202 accepted response. Successful registration creates no session and returns no token.
The older register helper remains available for repository fixtures. Use
email::register_pending for this HTTP flow.

## Development delivery

The router generates a private key from the OS random source. Key creation failure
makes registration unavailable. Each new challenge uses a fresh UUIDv4 nonce.
HMAC-SHA256 binds a purpose label, the account UUID and the nonce. The ske1_ token
uses unpadded URL-safe base64. Only the nonce and SHA-256 digest are stored.
Treat tokens as secrets and keep them out of logs, URLs and API responses.

A non-null delivery_nonce marks pending local delivery. Digest replacement clears
the old marker. Consumption and invalidation delete the whole challenge row.
The down migration refuses to discard live pending deliveries. H2 does not backfill
existing accounts, send mail, expose a pickup endpoint or add public verify/resend routes.
The database marker survives a restart but the development key does not. After a restart
a previously undelivered token needs a fresh resend once H3 is available. A token already
delivered can still be verified by digest. Production delivery requires persistent
key management and a durable sender. This increment is for synthetic accounts only.

## Tests

The disposable auth_http_flow now forces a late failure, checks duplicate registration,
verifies pending delivery and rollback protection, tests key replacement, rejects a
wrong key and replay, and logs in after actual token consumption. The router key is
available directly to the test only. Other isolated API fixtures load H1 and H2.
The CI rollback exercise runs H2 before H1 and checks that the added column is gone.
