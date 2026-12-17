# SK-DEV-004H3 | Verify, resend and local test mailbox

Apply to feat/email-verification at 24597f7. This increment uses the existing
H1 and H2 migrations and the current lockfile. No migration or email provider
configuration is required. Use synthetic accounts only.

## HTTP contract

The existing debug, loopback and SK_DEV_AUTH=1 restrictions still apply.
Requests use POST and application/json. All routes below are relative to /api/v1.
The first two do not require a logged-in session.

| Path | JSON body | Success |
| --- | --- | --- |
| /auth/email/verify | {"token":"<verification token>"} | 204 with no body |
| /auth/email/resend | {"email":"local@sample.invalid"} | 202 with {"accepted":true} |
| /dev/email-verifications/pickup | {"email":"local@sample.invalid"} | 200 with {"token":"<verification token>"} |

Existing registration keeps its 202 {"status":"accepted"} response. Login is a
separate step. A malformed token string, expired token, replaced token or replay
returns 422. Concurrent verification permits one success. The existing JSON extractor
handles missing fields, body limits and malformed JSON.

Resend uses the same normalization as registration. It commits a fresh 30-minute
challenge and pending delivery marker for an eligible account, invalidating the old
token. Missing, disabled and verified accounts get the same acknowledgement without
issuing a token. Timing equivalence is not guaranteed. Per-process sliding limits
are 5 requests per 15 minutes per IP and per normalized email for resend, and
60 per minute per IP separately for verification and pickup. Limits reset on restart.
Rate-limited responses include Retry-After.

## Local delivery only

The pickup route is absent unless SK_DEV_MAILBOX_KEY is a URL-safe, unpadded
base64 encoding of 32 bytes. Generate fresh random bytes for each manual test run.
Send this operator credential as a Bearer token only to the local pickup route.
It grants access to every pending synthetic mailbox on that instance. Never bundle
it into a client, commit it or log it. Keep it separate from the private H2 delivery key.
Only addresses ending in .invalid are eligible. Missing or wrong credentials return
401. A successful pickup clears the marker. Missing or already retrieved messages
return 404. After a lost response or server restart, resend to obtain a new message.
Pickup does not verify the account. Submit the token to /auth/email/verify.

No real email is sent. This simulator does not establish ownership of a real address.
Production sending, persistent key management and shared throttling remain separate work.

## Verification

Run the existing disposable integration script. The email_journey test injects its
own test key and uses a separate temporary database. No manual key setup is needed.
It covers disabled pickup, operator authentication, registration, unverified login,
one-time pickup, replacement, concurrent verification, replay, login, profile access,
household creation and throttling. It never prints credentials.
