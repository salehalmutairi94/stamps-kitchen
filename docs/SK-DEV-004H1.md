# SK-DEV-004H1 | Email verification storage

Start feat/email-verification at 261b270. Apply only after checking the installer.
Use the disposable integration script before backing up and migrating development.
This increment is SQL only. It leaves registration, login and HTTP responses unchanged.

The repository must generate a fresh random, purpose-separated token for every
issuance and pass only its 32-byte digest to the database. Never recycle a digest.
Call identity.issue_email_verification(account_id, canonical_email_key, digest)
in the same transaction as durable delivery scheduling. A true result means the
challenge was stored. Keep the result internal to avoid revealing account existence.
The eventual public resend route must apply throttling before issuing a replacement.
Do not expose the table or functions to clients. Functions use invoker privileges.

Each account has at most one outstanding challenge. The development lifetime is
30 minutes. Replacement invalidates the previous digest. Expired rows are inert
until replacement or cleanup. Changes to normalized email, account kind, disabled
status or verification timestamp invalidate the outstanding challenge. Future email
changes must explicitly clear verified_at when changing an already verified address.

identity.consume_email_verification(digest) checks the current digest and expiry
after obtaining an account lock under READ COMMITTED. Success deletes the row and
marks the account verified in one transaction. It does not create a session.
The down migration rejects unexpired challenges and preserves verified_at.

The rollback-only integrity test uses synthetic fixtures. HTTP verification, resend,
delivery, rate limiting and token generation remain follow-up work.
