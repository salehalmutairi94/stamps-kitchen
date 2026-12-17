# SK-DEV-004I · Local password recovery

Start on a clean feat/password-recovery branch at 1076798. Run install.py
from the repository root without flags to check the patch, then with --apply.
Format sk-api and sk-auth. Run the workspace and disposable CI checks
before backing up development and applying migration 13. The installer
does not touch a database. The down migration refuses live challenges.

The debug auth router and H4 local provider configuration still apply.
Use synthetic .invalid addresses only. Use independent, stable mailbox and
delivery keys. Never print or commit credentials. No external email is sent.

| POST route | JSON fields | Result |
| --- | --- | --- |
| /api/v1/auth/password/forgot | email | 202 for valid addresses, including misses |
| /api/v1/dev/password-resets/pickup | email | 200 with token once ready, operator bearer required |
| /api/v1/auth/password/reset | token, new_password | 204 on success, 422 on invalid input |

Only verified, active synthetic accounts can receive a local challenge.
A new request replaces the previous one. The queue shares the H4 polling
loop and retry schedule. A reset uses a separate HMAC context and skp1_
wire format. The database stores a digest and a temporary delivery nonce.
Pickup clears the nonce. The 15-minute validity starts at request time.
The password is hashed before acquiring transaction locks. Consumption,
password replacement and revocation of all existing sessions commit together.
Clients must log in again. No household or membership changes occur.

The existing disposable email_journey now continues through recovery.
It covers missing accounts, operator checks, retries, replacement, expiry,
weak passwords, concurrent consumption, replay, old access and refresh
rejection, and old versus new login. A separate unit test checks token types.

Local development only. Request and verification limits share the H3
in-memory buckets. Response bodies match for eligible and missing accounts,
but database timing may differ. Before production, add asynchronous intake,
shared abuse controls, external delivery, reset notifications, retention
cleanup and timing checks. The tests exercise worker ticks directly.
