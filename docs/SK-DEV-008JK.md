# SK-DEV-008JK · Adaptations, shares and collections

Start with a clean 008I merge. Run bash ~/Downloads/SK-DEV-008JK/validate.sh.
Use --resume only after application. The validator uses the existing disposable
CI database and its separate recipe clone. It never imports data to development.
Back up development before migration 20261219200000. The down migration refuses
to discard saved recipes, collections, adaptations or link records.

## API

All paths below use /api/v1 and the existing registered session middleware.
POST creation requests require Idempotency-Key (16–128 characters). Use a
fresh high-entropy key per operation. GET lists support limit 1–100 and cursor.
The default page size is 20. Use next_cursor from the previous response.

| Method | Path | Purpose |
| --- | --- | --- |
| POST | /recipes/{r}/adaptations | Copy one sealed version into a private card |
| POST | /recipes/{r}/shares | Create a read-only link |
| DELETE | /recipes/{r}/shares/{share} | Revoke an issued link |
| POST | /recipe-shares/resolve | Read a shared version with its token |
| GET | /me/saved-recipes | List accessible saved cards |
| PUT or DELETE | /me/saved-recipes/{r} | Save or remove a bookmark |
| POST or GET | /collections | Create or list collections |
| GET or DELETE | /collections/{b} | Read a collection or remove it with If-Match |
| GET | /collections/{b}/recipes | List currently visible entries |
| PUT or DELETE | /collections/{b}/recipes/{r} | Add or remove a reference |

The resolve, collection detail and item list reads extend the v1.1 contract.
An inaccessible resource is hidden. Repeated PUT and DELETE membership changes
have the same effect. Successful writes of references return 204.

## Adaptations

Send source_version_id, household_id and title. A household owner or editor
may copy a visible public version or their own visible content in that household.
A link alone cannot authorize copying. The database records the original version
and assigns a new card ID, version ID and method IDs. The copy goes through
the same sealing checks as creation. It is independent of subsequent edits to
the source. To edit, append a complete PRIVATE version using the card ETag.
Adaptations remain private in this batch. Original publication, moderation
decisions, share links and access rights are never inherited.

## Sharing

Only the creator of a community recipe may issue links. Family recipes also
require household ownership. Pending or reviewed cards need a visibility reset
before a new link can be issued. This explicit action grants any registered
holder of the link read access to one current sealed version. The version
contains the recipe text and identifiers. It never grants membership or edits.

Send {} for seven days or expires_at as an ISO timestamp with T and explicit
zone, up to 720 hours ahead. The response has id, url and expires_at. The URL
is a relative client reference /shared-recipe#TOKEN. A future client must
extract the fragment, clear it from history, and POST {"token":"TOKEN"} to
/recipe-shares/resolve using its own registered session. There is no standalone
web landing page here. Keep tokens out of logs, analytics and query strings.
A disabled issuer or loss of visibility prevents further reads. An access
change, replacement version, role change or explicit revocation invalidates
links. Previously downloaded content cannot be recalled.

Only a token digest is persisted. A separate HMAC key reconstructs the same
response for an idempotent retry. In local development the key defaults to
a random per-router value. A restart leaves valid links resolvable but an old
create retry returns 409. For stable retries configure SK_RECIPE_SHARE_KEY
with a private random 32-byte value encoded as unpadded base64url. Invalid
configuration disables issuance. Rotation does not revoke issued links.
The development setup requires production secret management before deployment.

## Collections

Use {"name":"وجبات الأسبوع","visibility":"PRIVATE"} or include household_id
with FAMILY. Family owners and editors can see family collections, while
only the collection creator changes contents. PUBLIC collections are deferred
until collection moderation exists. A family collection accepts visible
public cards or family recipes in the same household. Bookmarks and collections
contain references and never elevate permissions. Hidden entries are skipped
at read time and may return if access is restored. Obtain the current collection
ETag before deletion. A real membership change rotates it. A deleted collection
retains its key to prevent stale POST retries from recreating it.

## Regression checks

The ignored library_journey test runs explicitly after the lifecycle journey
in stamps_kitchen_008gh. It checks copy isolation and replay, expiry bounds,
link possession and revocation, personal bookmarks, cross-user isolation,
stale deletion, duplicate additions, private-to-family boundaries and loss
of access. Existing lifecycle, evaluation, nutrition and HTTP checks still run.
