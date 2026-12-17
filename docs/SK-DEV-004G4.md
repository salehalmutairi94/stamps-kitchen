# SK-DEV-004G4 | Household membership and role authorization

Base commit 6c65048 on feat/households. This increment uses the seven existing migrations and the G3 development-only registered guard. It adds no dependency, schema or production route. Invitation acceptance and ownership transfer are separate increments.

## Routes

All paths start with /api/v1/households/{household_id}/members. Clients send their registered access token. Household rate limits and the 8192-byte JSON limit remain in effect.

| Request | Caller | Result |
|---|---|---|
| GET | Owner or editor | 200 with items and next_cursor |
| PATCH /{user_id} | Owner | 200 with the updated member and ETag |
| DELETE /{user_id} | Owner | 204 with an empty body |

Each list item contains user_id, display_name, role and etag. The management list includes existing memberships even if the associated account has been disabled or lost verification. Owners can remove these rows. Role assignment requires an eligible account. The response omits email, login state, credentials and diner data.

GET defaults to 20 rows and permits 1 through 100. Cursors encode the caller, household and last user UUID. They are unsigned positions. The server checks current authority independently on each page. Pagination is ordered by user UUID and reflects a fresh snapshot on each request.

Send the exact etag value from the member item as If-Match on PATCH or DELETE, including its surrounding double quotes. A PATCH body has exactly one field, for example {"role":"COOK"}. Allowed values are EDITOR, SHOPPER, COOK and VIEWER. Reassigning the same role preserves the current revision. Owners cannot demote or remove themselves through these routes.

Missing credentials return 401. A non-member receives 404. A member lacking the required role receives 403. Missing If-Match returns 428 and stale tags return 412. Multiple validators and wildcards are unsupported. Owner protection and unavailable role targets return 409. Invalid role assignments return 422. A successful removal affects one household membership and leaves the login account and other households intact.

## Transactions and testing

The repository checks the session, locks the household, checks the caller membership again, then locks the target for a change. It rechecks the session after waiting. The member tag includes household and user identity, join timestamp, revision, role and display name. Competing role changes using one validator cannot both change the same version.

Use cargo test --workspace --locked for unit tests. Run the existing disposable integration script to execute member_http. The test creates real accounts through the development router and seeds memberships directly in its own database while invitation delivery remains pending. It verifies permission boundaries, concurrent updates, rejoining, disabled accounts, pagination and cross-household isolation. Never supply the development database as the integration test URL.
